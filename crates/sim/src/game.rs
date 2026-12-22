//! One clearing in play: the player, their clip and everything in it, advanced in fixed steps.

use std::sync::Arc;

use glam::Vec2;

use crate::aim;
use crate::arena::Arena;
use crate::behaviors::{enemies::Dummy, shells::Kinetic};
use crate::catch::CatchWindow;
use crate::collision::{reflect, segment_touches_circle};
use crate::content::{DecorKind, ShapeDefinition, Tag, WallKind};
use crate::entity::{Behavior, Body, Ink, Mark, Peer, Tags};
use crate::hooks::{Cast, Hooks};
use crate::modes::ChallengeSeal;
use crate::nav::NavField;
use crate::player::Player;
use crate::props::{self, Prop};
use crate::registry::Catalog;
use crate::shell::{
    FLIGHT_FAILSAFE_SECS, Flight, GLIDE_DRAG, MIRROR_SPEED_MULT, SUPERCHARGE_SPEED, Shell,
    ShellState, recall_speed,
};
use crate::tuning::{input as buffer, player, shell, world as rules};
use crate::world::{Flash, World};

/// Fixed simulation rate.
pub const STEP_HZ: f64 = 120.0;
/// Default combo decay window for timed modes (Endless defaults to `None`: resets only on hit).
pub const COMBO_WINDOW_SECS: f32 = 6.0;

/// Orders to a throw, unless the clip holds more.
const ORDERS: usize = 2;
/// How long after a shell strikes something an order is perfect, and how long before.
const ORDER_LATE_SECS: f32 = 0.15;
const ORDER_EARLY_SECS: f32 = 0.08;
/// After a badly timed press none is perfect for this long, so mashing cannot find the moment.
const ORDER_MISS_SECS: f32 = 0.45;
/// A shell this newly sent on takes no more orders.
const ORDER_LOCKOUT_SECS: f32 = 0.06;
/// How near a dash has to pass to a shell to snatch it, and how long after it was thrown.
const SNATCH_REACH: f32 = 1.3;
const SNATCH_AFTER_SECS: f32 = 0.25;
/// Speed taken from the skater by each shot.
const RECOIL_SPEED: f32 = 2.5;
/// A skater moving at least this fast, this squarely into a returning shell, catches it
/// perfectly without a tap.
const SKATE_PASS_SPEED: f32 = 0.85 * player::MAX_SPEED;
const SKATE_PASS_ALIGNMENT: f32 = 0.96;

/// Values the sandbox and pedestals can change.
#[derive(Debug, Clone, Copy)]
pub struct Tunables {
    pub flight_drag: f32,
    pub recall_end_speed: f32,
    /// Share of the angle to a target that aim assist closes; 0 turns it off.
    pub assist_strength: f32,
    /// Scales every shell speed.
    pub speed_scale: f32,
    /// Optional active-combat combo decay window. `None` keeps combo until the skater is hit.
    pub combo_decay_secs: Option<f32>,
    /// Challenge Seal (`Ricochet Only`): shells only damage foes after bouncing off a wall/mirror.
    pub ricochet_only: bool,
    /// Challenge Seal (`Conductive`): every shell delivers shock on impact.
    pub force_conductive: bool,
    /// On trial: one shell at a time, sent on by firing again while it is out.
    pub telepathy: bool,
    /// On trial: foes start nearer, and the view and the blows are built for a fight at close hand.
    pub up_close: bool,
    /// What every point scored is multiplied by, in percent. Challenge Seals raise it.
    pub score_percent: u32,
}

impl Default for Tunables {
    fn default() -> Self {
        Self {
            flight_drag: 0.9,
            recall_end_speed: shell::RECALL_END_SPEED,
            assist_strength: 0.5,
            speed_scale: 1.0,
            combo_decay_secs: None,
            ricochet_only: false,
            force_conductive: false,
            telepathy: false,
            up_close: false,
            score_percent: 100,
        }
    }
}

/// One step's worth of player intent. `fire`, `recall_released`, `dash` and `cycle` are edges.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub move_dir: Vec2,
    /// A new aim direction, if the device is pointing one.
    pub aim: Option<Vec2>,
    pub fire: bool,
    pub recall_held: bool,
    pub recall_released: bool,
    pub dash: bool,
    /// `+1` steps the primed shell right (`RB`/`E`), `-1` steps left (`LB`/`Q`).
    pub cycle: i8,
}

/// What kind of attack was let loose, for its sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attack {
    Darts,
    Chimes,
    Beam,
    Rush,
    Stones,
    Bank,
    Toss,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Fired {
        shell: usize,
        supercharged: bool,
    },
    Bounced {
        shell: usize,
        pos: Vec2,
        /// As if shells flew at their full speed, so a slowed one still lands as hard.
        speed: f32,
    },
    Settled {
        shell: usize,
    },
    Recovered {
        shell: usize,
    },
    RecallStarted {
        count: usize,
    },
    Caught {
        shell: usize,
    },
    /// A shell in flight was sent on, `perfect` if just as it struck something.
    Ordered {
        shell: usize,
        pos: Vec2,
        perfect: bool,
    },
    PerfectCatch {
        shell: usize,
    },
    ShellHit {
        shell: usize,
        uid: u32,
    },
    Struck {
        uid: u32,
        pos: Vec2,
    },
    Destroyed {
        uid: u32,
        foe: bool,
        pos: Vec2,
    },
    Deflected {
        pos: Vec2,
    },
    /// A reflected enemy shot killed a foe.
    ReflectedKill {
        pos: Vec2,
    },
    Smash {
        pos: Vec2,
    },
    Blast {
        pos: Vec2,
        radius: f32,
    },
    WallBroken {
        pos: Vec2,
    },
    TrapTriggered {
        pos: Vec2,
    },
    Fell {
        pos: Vec2,
    },
    ShotBroken {
        pos: Vec2,
    },
    /// A shot came off a mirror or reflector. `converted` when it was hostile until now.
    ShotTurned {
        pos: Vec2,
        converted: bool,
    },
    /// An attack stopped tracking: what its warning shows is what will happen.
    Committed {
        uid: u32,
        pos: Vec2,
    },
    /// An attack let loose.
    Attacked {
        uid: u32,
        pos: Vec2,
        attack: Attack,
    },
    Collected {
        pos: Vec2,
        trinket: bool,
    },
    PlayerHit {
        pos: Vec2,
    },
    PetalLost {
        remaining: u8,
    },
    PetalRegrown {
        count: u8,
    },
    RunLost,
    RoomCleared,
    Dashed,
    /// Clutter shattered, thrown the way `push` points.
    PropBroken {
        pos: Vec2,
        kind: DecorKind,
        push: Vec2,
    },
    /// Player dashed cleanly past an active hostile shot or laser.
    NearMiss {
        pos: Vec2,
    },
    /// Player manually switched the primed shell slot (`RB`/`LB`).
    ShellSelected {
        slot: usize,
    },
}

/// The path a recall would cut right now.
#[derive(Debug, Clone)]
pub struct PreviewLine {
    /// From the shell to the skater; straight unless a mod bends recalls.
    pub path: Vec<Vec2>,
    /// Whether something would be struck or set off on the way.
    pub hot: bool,
}

/// Contextual preview for the next idle shell along `shot_direction`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimPreview {
    /// Launch direction matching `Game::shot_direction()`.
    pub dir: Vec2,
    /// Present only when a straight first bounce is predictable and unobstructed.
    pub bank: Option<BankPreview>,
}

/// One-bounce preview segment using the next shell's collision radius, surfaces and flight rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BankPreview {
    pub origin: Vec2,
    pub bounce: Vec2,
    /// Exit point up to 3 m after the first bounce; `None` if zero-length.
    pub exit_end: Option<Vec2>,
    /// True when the exit leg strikes a stationary foe or breakable body before another surface.
    pub predicted_hit: bool,
}

/// A shell or mod that is equipped: which definition, and its running behaviour.
#[derive(Debug)]
pub struct Kit {
    pub id: Arc<str>,
    pub color: Option<[u8; 3]>,
    pub hooks: Box<dyn Hooks>,
}

impl Default for Kit {
    fn default() -> Self {
        Self {
            id: "kinetic_standard".into(),
            color: None,
            hooks: Box::new(Kinetic),
        }
    }
}

#[derive(Debug)]
pub struct Game {
    pub arena: Arena,
    pub nav: NavField,
    pub player: Player,
    pub shells: Vec<Shell>,
    /// What is loaded in each slot of `shells`.
    pub kits: Vec<Kit>,
    /// Currently primed clip slot cursor (`RB`/`LB` moves it).
    pub primed: usize,
    /// Last manually chosen opener slot; recalling resets the cursor here.
    pub opener: usize,
    pub mods: Vec<Kit>,
    pub world: World,
    pub tunables: Tunables,
    pub time: f32,
    /// Recall is held, so preview lines should show.
    pub recall_held: bool,
    /// Pauses combo decay (used during room transitions or calm states).
    pub combo_frozen: bool,
    spawn: Vec2,
    fire_buffer: f32,
    dash_buffer: f32,
    catch: CatchWindow,
    pub took_hit_this_room: bool,
    recall_kills: u8,
    recall_rewarded: bool,
    /// Respawning bodies (dummies, Twin Pendulums) that have already paid out once.
    scored_respawners: Vec<u32>,
    /// Orders the shell in flight will still take.
    pub orders: usize,
    /// The spot being pointed at, when the device points at one and not just a way.
    aim_point: Option<Vec2>,
    /// When and on whom the shell in flight last struck.
    struck: Option<(f32, Option<u32>)>,
    /// No order is perfect until this time.
    order_shut: f32,
    /// An order given just before a blow, waiting for it until this time.
    order_due: Option<f32>,
    pub score: u64,
    pub combo: u32,
    pub best_combo: u32,
    pub combo_timer: f32,
    pub last_score_gain: u64,
    pub last_score_age: f32,
}

impl Game {
    pub fn new(arena: Arena, spawn: Vec2) -> Self {
        let spawn = arena.recover(spawn, player::RADIUS);
        let mut game = Self {
            player: Player::new(spawn),
            arena,
            nav: NavField::default(),
            shells: Vec::new(),
            kits: Vec::new(),
            primed: 0,
            opener: 0,
            mods: Vec::new(),
            world: World::default(),
            tunables: Tunables::default(),
            time: 0.0,
            recall_held: false,
            combo_frozen: false,
            spawn,
            fire_buffer: 0.0,
            dash_buffer: 0.0,
            catch: CatchWindow::default(),
            took_hit_this_room: false,
            recall_kills: 0,
            recall_rewarded: false,
            scored_respawners: Vec::new(),
            orders: 0,
            aim_point: None,
            struck: None,
            order_shut: f32::NEG_INFINITY,
            order_due: None,
            score: 0,
            combo: 0,
            best_combo: 0,
            combo_timer: 0.0,
            last_score_gain: 0,
            last_score_age: 10.0,
        };
        game.set_clip_size(shell::START_CLIP);
        game
    }

    /// Starts just inside the shape's entrance.
    pub fn from_shape(shape: &ShapeDefinition) -> Self {
        let arena = Arena::from_shape(shape);
        let entrance = Vec2::from(shape.entrance);
        let inwards = (arena.center() - entrance).normalize_or_zero();
        let mut game = Self::new(arena, entrance + inwards * 2.5);
        game.world.props = shape.decor.iter().map(Prop::from).collect();
        game
    }

    pub fn spawn(&self) -> Vec2 {
        self.spawn
    }

    pub fn recall_kills(&self) -> u8 {
        self.recall_kills
    }

    /// Changes the clip, keeping it within the allowed slots.
    pub fn set_clip_size(&mut self, size: usize) {
        let size = size.clamp(1, shell::MAX_CLIP);
        let pos = self.player.pos;
        self.shells.resize_with(size, || Shell::idle_at(pos));
        self.kits.resize_with(size, Kit::default);
        let last = size - 1;
        self.primed = self.primed.min(last);
        self.opener = self.opener.min(last);
    }

    /// Swaps the shells loaded in slots `a` and `b` (used by the `Y` loadout UI).
    pub fn swap_shells(&mut self, a: usize, b: usize) -> bool {
        let len = self.shells.len();
        if a >= len || b >= len {
            return false;
        }
        if a != b {
            self.shells.swap(a, b);
            self.kits.swap(a, b);
            if self.primed == a {
                self.primed = b;
            } else if self.primed == b {
                self.primed = a;
            }
            if self.opener == a {
                self.opener = b;
            } else if self.opener == b {
                self.opener = a;
            }
        }
        true
    }

    /// Moves the primed cursor forward (`dir > 0`) or backward (`dir < 0`) across `Idle`
    /// shells, remembering the chosen slot as the recall opener.
    pub fn cycle_shell(&mut self, dir: i8, events: &mut Vec<Event>) {
        let len = self.shells.len();
        if dir == 0 || len <= 1 {
            return;
        }
        let step = if dir > 0 { 1 } else { len - 1 };
        let start = self.primed.min(len - 1);
        for offset in 1..len {
            let slot = (start + offset * step) % len;
            if self.shells[slot].state == ShellState::Idle {
                self.primed = slot;
                self.opener = slot;
                events.push(Event::ShellSelected { slot });
                return;
            }
        }
    }

    /// Puts a shell from the catalog into a slot.
    pub fn load_shell(&mut self, slot: usize, catalog: &Catalog, id: &str) -> bool {
        let (Some((stats, color)), Some(hooks)) =
            (catalog.shell_stats(id), catalog.shell_hooks(id))
        else {
            return false;
        };
        if slot >= self.shells.len() {
            return false;
        }
        self.shells[slot].stats = stats;
        self.kits[slot] = Kit {
            id: id.into(),
            color,
            hooks,
        };
        true
    }

    /// Fits a frame mod; fitting one twice does nothing.
    pub fn add_mod(&mut self, catalog: &Catalog, id: &str) -> bool {
        if self.has_mod(id) {
            return true;
        }
        let (Some(def), Some(hooks)) = (catalog.mod_def(id), catalog.mod_hooks(id)) else {
            return false;
        };
        let color = def.color.as_deref().and_then(crate::content::parse_hex);
        self.mods.push(Kit {
            id: id.into(),
            color,
            hooks,
        });
        true
    }

    /// Equips a single trinket mod, replacing any previously held mod.
    /// Leaves the current mod intact if `id` is unknown.
    pub fn set_mod(&mut self, catalog: &Catalog, id: &str) -> bool {
        let (Some(def), Some(hooks)) = (catalog.mod_def(id), catalog.mod_hooks(id)) else {
            return false;
        };
        let color = def.color.as_deref().and_then(crate::content::parse_hex);
        self.mods.clear();
        self.mods.push(Kit {
            id: id.into(),
            color,
            hooks,
        });
        true
    }

    pub fn has_mod(&self, id: &str) -> bool {
        self.mods.iter().any(|m| &*m.id == id)
    }

    pub fn remove_mod(&mut self, id: &str) {
        self.mods.retain(|m| &*m.id != id);
    }

    /// Spawns a hazard, enemy or warden at the open spot nearest `pos`.
    pub fn spawn_entity(
        &mut self,
        catalog: &Catalog,
        id: &str,
        pos: Vec2,
        facing: Vec2,
    ) -> Option<u32> {
        let (mut body, mind) = catalog.entity(id, pos)?;
        // A panel needs its whole length on the floor, and a drop a lane round it.
        let room = body.radius + body.half_length + mind.clearance();
        body.pos = self.arena.recover(pos, room);
        body.prev_pos = body.pos;
        body.facing = facing.normalize_or(Vec2::Y);
        Some(self.world.spawn(body, mind))
    }

    /// Adds a practice target at the open spot nearest `pos`.
    pub fn add_target(&mut self, pos: Vec2, sway: Vec2) -> u32 {
        const RADIUS: f32 = 0.8;
        const HEALTH: f32 = 2.0;
        let home = self.arena.recover(pos, RADIUS);
        let mut body = Body::new("practice_dummy", home, RADIUS);
        body.tags = Tags::of(&[Tag::Breakable]);
        body.health = HEALTH;
        body.max_health = HEALTH;
        body.respawn_secs = rules::DUMMY_RESPAWN_SECS;
        self.world.spawn(body, Box::new(Dummy { home, sway }))
    }

    /// Adds a body with no behaviour of its own, for pedestal stages.
    pub fn add_prop(&mut self, mut body: Body) -> u32 {
        #[derive(Debug)]
        struct Still;
        impl Behavior for Still {}
        body.pos = self.arena.recover(body.pos, body.radius);
        body.prev_pos = body.pos;
        self.world.spawn(body, Box::new(Still))
    }

    /// The practice dummy layout.
    pub fn spawn_dummies(&mut self) {
        let center = self.arena.center();
        for (offset, sway) in [
            (Vec2::new(0.0, -7.0), Vec2::ZERO),
            (Vec2::new(-10.5, -3.0), Vec2::ZERO),
            (Vec2::new(-9.0, 4.0), Vec2::ZERO),
            (Vec2::new(10.5, 2.0), Vec2::new(0.0, 2.5)),
            (Vec2::new(0.0, 1.0), Vec2::new(3.0, 0.0)),
        ] {
            self.add_target(center + offset, sway);
        }
    }

    /// Empties the clearing and stands the skater at `pos`, keeping the loadout.
    pub fn reset_play(&mut self, pos: Vec2) {
        self.world.clear();
        self.player = Player::new(pos);
        for shell in &mut self.shells {
            let stats = shell.stats;
            *shell = Shell::idle_at(pos);
            shell.stats = stats;
        }
        self.fire_buffer = 0.0;
        self.dash_buffer = 0.0;
        self.catch = CatchWindow::default();
        self.took_hit_this_room = false;
        self.recall_kills = 0;
        self.recall_rewarded = false;
        self.scored_respawners.clear();
        self.combo = 0;
        self.combo_timer = 0.0;
        self.last_score_gain = 0;
        self.last_score_age = 10.0;
        self.primed = self.opener.min(self.shells.len().saturating_sub(1));
    }

    /// The slot a shot fires now: `primed` if idle, otherwise the next idle shell circularly
    /// to its right.
    pub fn next_shell(&self) -> Option<usize> {
        let len = self.shells.len();
        if len == 0 {
            return None;
        }
        if self.tunables.telepathy && self.shells.iter().any(|s| s.state != ShellState::Idle) {
            return None;
        }
        let start = self.primed.min(len - 1);
        (0..len)
            .map(|offset| (start + offset) % len)
            .find(|&slot| self.shells[slot].state == ShellState::Idle)
    }

    /// The slot to show as next: what a shot would fire now. With nothing in hand it is the
    /// returning shell nearest the opener cursor.
    pub fn up_next(&self) -> Option<usize> {
        use ShellState::{Caught, Recalling};
        let len = self.shells.len();
        if len == 0 {
            return None;
        }
        self.next_shell().or_else(|| {
            let start = self.opener.min(len - 1);
            (0..len)
                .map(|offset| (start + offset) % len)
                .find(|&slot| matches!(self.shells[slot].state, Caught | Recalling))
        })
    }

    /// Where a shot would go now, including aim assist.
    pub fn shot_direction(&self) -> Vec2 {
        aim::assist(
            self.player.aim,
            self.player.pos,
            self.world
                .bodies()
                .filter(|b| !b.floor && b.tags.has(Tag::Breakable))
                .map(|b| b.pos),
            &self.arena,
            self.tunables.assist_strength,
        )
    }

    /// Preview for the next available shell using the same launch direction, collision radius,
    /// surfaces, and flight rules as firing. Stops at the first uncertain interaction and skips
    /// straight bank previews for curved shells.
    pub fn aim_preview(&self) -> Option<AimPreview> {
        const EXIT_PREVIEW_LEN: f32 = 3.0;
        const SURFACE_STEP: f32 = 0.4;
        const STILL_SPEED_SQ: f32 = 0.05;

        let slot = self.next_shell()?;
        let shell = &self.shells[slot];
        let dir = self.shot_direction().normalize_or_zero();
        if dir == Vec2::ZERO {
            return None;
        }
        let curved = self.kits[slot].hooks.curves_flight()
            || self.mods.iter().any(|m| m.hooks.curves_flight());
        if curved {
            return Some(AimPreview { dir, bank: None });
        }

        let speed_scale = self.tunables.speed_scale;
        let speed = shell::LAUNCH_SPEED
            * shell.stats.speed_scale
            * speed_scale
            * if shell.supercharged {
                SUPERCHARGE_SPEED
            } else {
                1.0
            };
        let settle = shell::SETTLE_SPEED * speed_scale;
        let drag = self.tunables.flight_drag;
        if speed <= settle {
            return Some(AimPreview { dir, bank: None });
        }
        let failsafe_dist = if drag > 0.0 {
            speed / drag * (1.0 - (-drag * FLIGHT_FAILSAFE_SECS).exp())
        } else {
            speed * FLIGHT_FAILSAFE_SECS
        };
        let max_dist = if drag > 0.0 {
            ((speed - settle) / drag).min(failsafe_dist)
        } else {
            failsafe_dist
        };
        if max_dist <= 0.0 {
            return Some(AimPreview { dir, bank: None });
        }

        let first_boost_t = |from: Vec2, delta: Vec2| -> Option<f32> {
            let len = delta.length();
            if len <= 1e-4 {
                return None;
            }
            let steps = (len / SURFACE_STEP).ceil() as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let p = from + delta * t;
                if self.arena.surface_at(p, shell::RADIUS).boost_vec != Vec2::ZERO {
                    return Some(t);
                }
            }
            None
        };

        let origin = self.player.pos;
        let delta = dir * max_dist;
        let wall_hit = self.arena.sweep_projectile(origin, delta, shell::RADIUS);
        let body_hit = self.world.first_hit(origin, delta, shell::RADIUS, &[]);
        let boost_t = first_boost_t(origin, delta);

        // Earliest event on leg 1. Stop without drawing a bank if anything uncertain comes first.
        let wall_t = wall_hit.map_or(f32::INFINITY, |(h, _)| h.t);
        let body_t = body_hit.map_or(f32::INFINITY, |(_, h)| h.t);
        let surface_t = boost_t.unwrap_or(f32::INFINITY);
        if surface_t <= wall_t && surface_t <= body_t {
            return Some(AimPreview { dir, bank: None });
        }

        let (bounce, normal, is_mirror, skip_uid, travelled) = if body_t < wall_t {
            let Some((uid, hit)) = body_hit else {
                return Some(AimPreview { dir, bank: None });
            };
            let Some(entity) = self.world.get(uid) else {
                return Some(AimPreview { dir, bank: None });
            };
            let static_reflector = entity.body.tags.has(Tag::Reflector)
                && !entity.body.foe
                && entity.body.vel.length_squared() < STILL_SPEED_SQ;
            if !static_reflector {
                return Some(AimPreview { dir, bank: None });
            }
            let contact = Arena::contact_point(origin, delta, hit);
            let bounce = self.arena.hold_to_floor(origin, contact, shell::RADIUS);
            (bounce, hit.normal, true, Some(uid), hit.t * max_dist)
        } else if let Some((hit, seg_hit)) = wall_hit {
            let is_mirror = seg_hit.is_some_and(|w| w.kind == WallKind::Mirror);
            if !is_mirror && shell.bounce_limit(&self.world) == 0 {
                return Some(AimPreview { dir, bank: None });
            }
            let contact = Arena::contact_point(origin, delta, hit);
            let bounce = self.arena.hold_to_floor(origin, contact, shell::RADIUS);
            (bounce, hit.normal, is_mirror, None, hit.t * max_dist)
        } else {
            return Some(AimPreview { dir, bank: None });
        };

        let exit_dir = reflect(dir, normal).normalize_or_zero();
        let speed_at_bounce = (speed - drag * travelled).max(0.0);
        let (exit_speed, exit_drag) = if is_mirror {
            (speed_at_bounce * MIRROR_SPEED_MULT, drag)
        } else {
            let next_drag = if 1 >= shell.bounce_limit(&self.world) {
                GLIDE_DRAG
            } else {
                drag
            };
            (speed_at_bounce, next_drag)
        };
        let exit_range = if exit_speed <= settle || exit_dir == Vec2::ZERO {
            0.0
        } else if exit_drag > 0.0 {
            ((exit_speed - settle) / exit_drag).min(EXIT_PREVIEW_LEN)
        } else {
            EXIT_PREVIEW_LEN
        };

        let mut exit_end = None;
        let mut predicted_hit = false;
        if exit_range > 0.05 {
            let exit_delta = exit_dir * exit_range;
            let skip = skip_uid.as_slice();
            let e_wall = self
                .arena
                .sweep_projectile(bounce, exit_delta, shell::RADIUS);
            let e_body = self
                .world
                .first_hit(bounce, exit_delta, shell::RADIUS, skip);
            let e_boost = first_boost_t(bounce, exit_delta);

            let ew_t = e_wall.map_or(f32::INFINITY, |(h, _)| h.t);
            let eb_t = e_body.map_or(f32::INFINITY, |(_, h)| h.t);
            let es_t = e_boost.unwrap_or(f32::INFINITY);

            let t = ew_t.min(eb_t).min(es_t).min(1.0);
            if es_t <= ew_t && es_t <= eb_t && es_t <= 1.0 {
                exit_end = (es_t > 0.05).then_some(bounce + exit_delta * t);
            } else if eb_t < ew_t && eb_t <= 1.0 {
                if let Some((uid, hit)) = e_body {
                    let contact = Arena::contact_point(bounce, exit_delta, hit);
                    exit_end = Some(self.arena.hold_to_floor(bounce, contact, shell::RADIUS));
                    if let Some(entity) = self.world.get(uid) {
                        let b = &entity.body;
                        predicted_hit = b.alive()
                            && (!b.foe || self.world.seals.tier(ChallengeSeal::RicochetOnly) <= 1)
                            && !b.floor
                            && (b.foe || b.tags.has(Tag::Breakable))
                            && b.vel.length_squared() < STILL_SPEED_SQ;
                    }
                }
            } else if let Some((hit, _)) = e_wall {
                let contact = Arena::contact_point(bounce, exit_delta, hit);
                exit_end = Some(self.arena.hold_to_floor(bounce, contact, shell::RADIUS));
            } else {
                exit_end = Some(bounce + exit_delta);
            }
        }

        Some(AimPreview {
            dir,
            bank: Some(BankPreview {
                origin,
                bounce,
                exit_end,
                predicted_hit,
            }),
        })
    }

    pub fn recall_preview(&self) -> impl Iterator<Item = PreviewLine> + '_ {
        let out = self.shells.iter().zip(&self.kits);
        out.filter(|(s, _)| s.can_recall()).map(|(s, kit)| {
            let path = self.recall_path(s.pos, kit);
            let hot = self.world.entities.iter().any(|e| {
                let body = &e.body;
                // Recall passes over panels as it does over walls.
                body.alive()
                    && body.ends().is_none()
                    && (!body.floor || e.mind.stirs_shells())
                    && path
                        .windows(2)
                        .any(|leg| body.touches_segment(leg[0], leg[1], shell::RADIUS))
            });
            PreviewLine { path, hot }
        })
    }

    /// Where a shell resting at `from` would travel if recalled now, supposing the skater
    /// kept this heading without moving on.
    fn recall_path(&self, from: Vec2, kit: &Kit) -> Vec<Vec2> {
        const DT: f32 = 1.0 / 60.0;
        const STEPS: u32 = 150;
        let to = self.player.pos;
        let drift = |at: Vec2| -> Vec2 {
            self.mods
                .iter()
                .chain([kit])
                .map(|k| k.hooks.recall_drift(at, to, self.player.vel))
                .sum()
        };
        if drift(from) == Vec2::ZERO {
            return vec![from, to];
        }
        let mut path = vec![from];
        let mut at = from;
        for step in 1..STEPS {
            let speed = recall_speed(step as f32 * DT, self.tunables.recall_end_speed)
                * self.tunables.speed_scale;
            if at.distance(to) - speed * DT <= player::RADIUS + shell::RADIUS {
                break;
            }
            at += ((to - at).normalize_or_zero() * speed + drift(at)) * DT;
            path.push(at);
        }
        path.push(to);
        path
    }

    /// How strongly the shell in `index` is pulling on its surroundings, 0 to 1.
    pub fn field_strength(&self, index: usize) -> f32 {
        self.kits[index].hooks.field_strength(&self.shells[index])
    }

    /// Everything to be drawn on the floor this frame.
    pub fn marks(&self) -> Vec<Mark> {
        let mut marks = Vec::new();
        self.world.marks(&mut marks);
        let peers = self.peers();
        if let Some(index) = self.commanded() {
            let shell = &self.shells[index];
            for left in 0..self.orders {
                marks.push(Mark::Ring {
                    center: shell.pos,
                    radius: 0.6 + 0.2 * left as f32,
                    ink: Ink::Shimmer,
                });
            }
            let reach = self
                .aim_point
                .map_or(5.0, |p| p.distance(shell.pos).clamp(1.0, 9.0));
            let dir = self.order_direction(index);
            marks.push(Mark::Line {
                a: shell.pos + dir * 0.9,
                b: shell.pos + dir * reach,
                ink: Ink::Shimmer,
            });
        }
        for (index, (shell, kit)) in self.shells.iter().zip(&self.kits).enumerate() {
            // With one shell out at a time, each is on its own.
            let peers = if self.tunables.telepathy {
                &peers[index..=index]
            } else {
                &peers[..]
            };
            kit.hooks.marks(shell, peers, self.player.pos, &mut marks);
        }
        for kit in &self.mods {
            for shell in &self.shells {
                kit.hooks.marks(shell, &peers, self.player.pos, &mut marks);
            }
        }
        marks
    }

    pub fn step(&mut self, input: &Input, dt: f32, events: &mut Vec<Event>) {
        let step_start = events.len();
        self.time += dt;
        self.last_score_age += dt;
        if self.tunables.combo_decay_secs.is_some()
            && !self.combo_frozen
            && !self.world.cleared
            && self.combo_timer > 0.0
        {
            self.combo_timer = (self.combo_timer - dt).max(0.0);
            if self.combo_timer == 0.0 {
                self.combo = 0;
            }
        }
        if input.cycle != 0 {
            self.cycle_shell(input.cycle, events);
        }
        self.catch.scale = self
            .mods
            .iter()
            .map(|m| m.hooks.catch_window_scale())
            .product::<f32>()
            * (1.0
                - 0.25
                    * f32::from(
                        self.world
                            .seals
                            .tier(ChallengeSeal::PerfectCatch)
                            .saturating_sub(1),
                    ));
        if input.fire {
            self.fire_buffer = buffer::BUFFER_SECS;
        }
        if input.dash {
            self.dash_buffer = buffer::BUFFER_SECS;
            // The catch tap counts even while the dash itself is cooling down.
            let returning = self
                .shells
                .iter()
                .any(|s| matches!(s.state, ShellState::Recalling | ShellState::Caught));
            if self.catch.tap(self.time, returning) {
                self.upgrade_late_catches(dt, events);
            }
        }
        if let Some(aim) = input.aim.and_then(Vec2::try_normalize) {
            self.player.aim = aim;
            // A stick is never pushed further than 1.
            self.aim_point = input
                .aim
                .filter(|a| a.length() > 1.01)
                .map(|a| self.player.pos + a);
        }
        self.recall_held = input.recall_held;
        // A recall that ends on this step still owns whatever it cut down on the way.
        let was_recalling = self.shells.iter().any(|s| s.state == ShellState::Recalling);

        if self.dash_buffer > 0.0 && self.player.try_dash(input.move_dir) {
            self.dash_buffer = 0.0;
            events.push(Event::Dashed);
        }
        self.player.cleared_haste = self.world.cleared;
        self.player.step(dt, input.move_dir, &self.arena);
        if self.tunables.telepathy && self.player.dash_left > 0.0 {
            self.snatch(events);
        }
        self.step_world(dt, events);

        // Recall is deliberately unbuffered: deferring it would let a double-tap swallow a
        // shot once the post-fire lockout expired.
        if input.recall_released {
            self.recall(events);
        }
        if self.fire_buffer > 0.0
            && let Some(index) = self.next_shell()
        {
            self.fire(index, events);
            self.orders = self.shells.len().max(ORDERS);
            self.struck = None;
            self.order_due = None;
        } else if self.tunables.telepathy {
            self.take_order(events);
        }
        let flight_start = events.len();
        self.step_shells(dt, events);
        if self.tunables.telepathy {
            self.note_blow(flight_start, events);
        }
        self.shells_break_props(dt, events);
        self.count_recall_kills(was_recalling, step_start, events);

        // A press made just before a shell lands waits out the catch flash.
        if !self.shells.iter().any(|s| s.state == ShellState::Caught) {
            self.fire_buffer = (self.fire_buffer - dt).max(0.0);
        }
        self.dash_buffer = (self.dash_buffer - dt).max(0.0);
        self.update_score(&events[step_start..]);
    }

    fn award_points(&mut self, base: u64, bump_combo: bool) {
        if bump_combo {
            self.combo = self.combo.saturating_add(1);
            self.best_combo = self.best_combo.max(self.combo);
            if let Some(window) = self.tunables.combo_decay_secs {
                self.combo_timer = window;
            }
        } else if self.combo > 0
            && let Some(window) = self.tunables.combo_decay_secs
        {
            self.combo_timer = self.combo_timer.max(window * 0.65);
        }
        self.gain(base);
    }

    /// Adds `base` times the combo and the challenge bonus to the score.
    fn gain(&mut self, base: u64) {
        let mult = u64::from(self.combo.max(1));
        let gained = base * mult * u64::from(self.tunables.score_percent) / 100;
        self.score = self.score.saturating_add(gained);
        self.last_score_gain = gained;
        self.last_score_age = 0.0;
    }

    fn update_score(&mut self, step_events: &[Event]) {
        let room_was_open = !self.world.cleared || step_events.contains(&Event::RoomCleared);
        let any_recalling = self.shells.iter().any(|s| s.state == ShellState::Recalling);
        for event in step_events {
            match *event {
                Event::Destroyed { uid, .. } => {
                    let body = self
                        .world
                        .entities
                        .iter()
                        .find(|e| e.body.uid == uid)
                        .map(|e| &e.body);
                    let is_foe = body.is_some_and(|b| b.foe);
                    if let Some(b) = body
                        && b.respawn_secs > 0.0
                    {
                        if self.scored_respawners.contains(&uid) {
                            continue;
                        }
                        self.scored_respawners.push(uid);
                    }
                    if is_foe {
                        let base = if any_recalling && self.recall_kills >= 2 {
                            150
                        } else {
                            100
                        };
                        self.award_points(base, true);
                    } else {
                        self.award_points(40, false);
                    }
                }
                Event::Smash { pos } if room_was_open => {
                    // Only score crushes that actually damaged a breakable body, not
                    // boulders repeatedly bumping into each other or into mirrors.
                    let hit_breakable = step_events.iter().any(|e| match *e {
                        Event::Struck { pos: at, .. } | Event::Destroyed { pos: at, .. } => {
                            at.distance_squared(pos) < 1e-4
                        }
                        _ => false,
                    });
                    if hit_breakable {
                        self.award_points(30, true);
                    }
                }
                Event::ShotBroken { .. } if room_was_open => self.award_points(25, true),
                Event::PerfectCatch { .. } if room_was_open => self.award_points(50, true),
                Event::NearMiss { .. } if room_was_open => self.award_points(40, true),
                Event::RoomCleared => {
                    self.gain(if self.took_hit_this_room { 300 } else { 500 });
                }
                Event::PlayerHit { .. } => {
                    self.combo = 0;
                    self.combo_timer = 0.0;
                }
                _ => {}
            }
        }
    }

    fn step_world(&mut self, dt: f32, events: &mut Vec<Event>) {
        let start = events.len();
        self.nav.update(&self.arena, self.player.pos);
        self.world.step(
            dt,
            self.time,
            &mut self.arena,
            Some(&self.nav),
            &mut self.player,
            &mut self.shells,
            events,
        );
        if events[start..]
            .iter()
            .any(|e| matches!(e, Event::PlayerHit { .. }))
        {
            self.took_hit_this_room = true;
        }
        if events[start..].contains(&Event::RoomCleared) {
            if !self.took_hit_this_room && self.player.regrow_petal() {
                events.push(Event::PetalRegrown {
                    count: self.player.petals,
                });
            }
            for kit in &mut self.mods {
                kit.hooks.on_room_clear(&mut self.player, &mut self.world);
            }
        }
    }

    /// Tallies the foes brought down while shells fly home; three in one recall regrow a petal.
    /// Shells strike after the world has moved, so this runs once both have had their turn.
    fn count_recall_kills(&mut self, was_recalling: bool, start: usize, events: &mut Vec<Event>) {
        let recalling = self.shells.iter().any(|s| s.state == ShellState::Recalling);
        if !recalling && !was_recalling {
            self.recall_kills = 0;
            self.recall_rewarded = false;
            return;
        }
        let kills = events[start..]
            .iter()
            .filter_map(|e| match *e {
                Event::Destroyed { uid, .. } => Some(uid),
                _ => None,
            })
            .filter(|uid| {
                !self.scored_respawners.contains(uid)
                    && self
                        .world
                        .entities
                        .iter()
                        .any(|e| e.body.uid == *uid && e.body.foe)
            })
            .count() as u8;
        self.recall_kills = self.recall_kills.saturating_add(kills);
        if self.recall_kills >= 3 && !self.recall_rewarded && self.player.regrow_petal() {
            self.recall_rewarded = true;
            events.push(Event::PetalRegrown {
                count: self.player.petals,
            });
        }
    }

    fn peers(&self) -> Vec<Peer> {
        self.shells
            .iter()
            .zip(&self.kits)
            .map(|(shell, kit)| Peer {
                wired: kit.hooks.strings_wire(),
                ..shell.peer()
            })
            .collect()
    }

    /// Runs one hook for a shell: every mod's first, then its own behaviour, so that sees
    /// what they changed (a superheat carries into prism shards).
    fn hook(
        &mut self,
        index: usize,
        events: &mut Vec<Event>,
        run: impl Fn(&mut dyn Hooks, &mut Cast),
    ) {
        const STACK_PEERS: usize = 8;
        let len = self.shells.len();
        if len <= STACK_PEERS {
            let mut buf = [Peer {
                state: ShellState::Idle,
                pos: Vec2::ZERO,
                prev_pos: Vec2::ZERO,
                age: 0.0,
                wired: false,
            }; STACK_PEERS];
            for (slot, (shell, kit)) in buf[..len]
                .iter_mut()
                .zip(self.shells.iter().zip(&self.kits))
            {
                *slot = Peer {
                    wired: kit.hooks.strings_wire(),
                    ..shell.peer()
                };
            }
            let mut cast = Cast {
                shell: &mut self.shells[index],
                index,
                peers: if self.tunables.telepathy {
                    &buf[index..=index]
                } else {
                    &buf[..len]
                },
                player: &mut self.player,
                world: &mut self.world,
                arena: &self.arena,
                events,
            };
            for kit in &mut self.mods {
                run(kit.hooks.as_mut(), &mut cast);
            }
            run(self.kits[index].hooks.as_mut(), &mut cast);
            return;
        }
        let peers = self.peers();
        let mut cast = Cast {
            shell: &mut self.shells[index],
            index,
            peers: &peers,
            player: &mut self.player,
            world: &mut self.world,
            arena: &self.arena,
            events,
        };
        for kit in &mut self.mods {
            run(kit.hooks.as_mut(), &mut cast);
        }
        run(self.kits[index].hooks.as_mut(), &mut cast);
    }

    /// Turns what a shell reported since `start` into hook calls.
    fn dispatch(&mut self, index: usize, start: usize, events: &mut Vec<Event>) {
        if start >= events.len() {
            return;
        }
        let has_for_shell = events[start..].iter().any(|e| match *e {
            Event::Bounced { shell, .. }
            | Event::ShellHit { shell, .. }
            | Event::Settled { shell } => shell == index,
            _ => false,
        });
        if !has_for_shell {
            return;
        }
        // Copied out because the hooks add events of their own.
        let reported = events[start..].to_vec();
        for event in reported {
            match event {
                Event::Bounced { shell, .. } if shell == index => {
                    self.hook(index, events, |h, cast| h.on_bounce(cast));
                }
                Event::ShellHit { shell, uid } if shell == index => {
                    self.hook(index, events, |h, cast| h.on_hit(cast, uid));
                }
                Event::Settled { shell } if shell == index => {
                    self.hook(index, events, |h, cast| h.on_settle(cast));
                }
                _ => {}
            }
        }
    }

    fn recall(&mut self, events: &mut Vec<Event>) {
        let mut count = 0;
        for index in 0..self.shells.len() {
            if self.shells[index].can_recall() {
                self.shells[index].recall();
                self.hook(index, events, |h, cast| h.on_recall_start(cast));
                count += 1;
            }
        }
        if count > 0 {
            self.primed = self.opener.min(self.shells.len().saturating_sub(1));
            events.push(Event::RecallStarted { count });
        }
    }

    fn fire(&mut self, index: usize, events: &mut Vec<Event>) {
        let dir = self.shot_direction();
        let start = events.len();
        let speed_scale = self.tunables.speed_scale;
        self.shells[index].launch(index, self.player.pos, dir, speed_scale, events);
        // Hooks hear of the shot before it can bounce, with the skater's motion as it was
        // when the trigger was pulled.
        self.hook(index, events, |h, cast| h.on_fire(cast));
        let mut flight = Flight {
            arena: &mut self.arena,
            world: &mut self.world,
            player_pos: self.player.pos,
            flight_drag: self.tunables.flight_drag,
            recall_end_speed: self.tunables.recall_end_speed,
            speed_scale,
            ricochet_only: self.tunables.ricochet_only,
            force_conductive: self.tunables.force_conductive,
            events,
        };
        self.shells[index].leave_muzzle(index, &mut flight);
        self.dispatch(index, start, events);
        self.player.vel -= dir * RECOIL_SPEED;
        self.fire_buffer = 0.0;
        let len = self.shells.len();
        if len > 0 {
            let next = (1..len)
                .map(|offset| (index + offset) % len)
                .find(|&slot| self.shells[slot].state == ShellState::Idle);
            self.primed = next.unwrap_or(self.opener.min(len - 1));
        }
    }

    /// The one shell out in the room, in the telepathic style.
    pub fn commanded(&self) -> Option<usize> {
        self.shells
            .iter()
            .position(Shell::is_out)
            .filter(|_| self.tunables.telepathy)
    }

    /// Which way an order would send the shell in `index`: at the spot pointed at, or the way
    /// the stick is held, with the usual aim assist from where the shell is.
    fn order_direction(&self, index: usize) -> Vec2 {
        let from = self.shells[index].pos;
        let dir = self
            .aim_point
            .map(|p| p - from)
            .filter(|to| to.length() > 0.4)
            .and_then(Vec2::try_normalize)
            .unwrap_or(self.player.aim);
        aim::assist(
            dir,
            from,
            self.world
                .bodies()
                .filter(|b| !b.floor && b.tags.has(Tag::Breakable))
                .map(|b| b.pos),
            &self.arena,
            self.tunables.assist_strength,
        )
    }

    fn take_order(&mut self, events: &mut Vec<Event>) {
        let Some(index) = self.commanded() else {
            self.order_due = None;
            return;
        };
        let landed = self
            .struck
            .is_some_and(|(at, _)| self.time - at <= ORDER_LATE_SECS);
        if let Some(until) = self.order_due {
            if landed {
                self.give_order(index, true, events);
            } else if self.time > until {
                self.give_order(index, false, events);
            }
            return;
        }
        if self.fire_buffer <= 0.0 || self.shells[index].age < ORDER_LOCKOUT_SECS {
            return;
        }
        self.fire_buffer = 0.0;
        if self.time < self.order_shut {
            self.give_order(index, false, events);
            return;
        }
        if !landed && self.about_to_strike(index) {
            self.order_due = Some(self.time + ORDER_EARLY_SECS);
        } else {
            self.give_order(index, landed, events);
        }
    }

    fn about_to_strike(&self, index: usize) -> bool {
        let shell = &self.shells[index];
        let ahead = shell.vel * ORDER_EARLY_SECS;
        matches!(shell.state, ShellState::Launched | ShellState::Flying)
            && (self
                .arena
                .sweep_projectile(shell.pos, ahead, shell::RADIUS)
                .is_some()
                || self
                    .world
                    .first_hit(shell.pos, ahead, shell::RADIUS, &[])
                    .is_some())
    }

    /// Sends the shell in flight on. The next one in the clip takes over from it, so that the
    /// order they are carried in is the order their powers come in.
    fn give_order(&mut self, index: usize, perfect: bool, events: &mut Vec<Event>) {
        self.order_due = None;
        if !perfect {
            self.order_shut = self.time + ORDER_MISS_SECS;
            if self.orders == 0 {
                return;
            }
            self.orders -= 1;
        }
        let off = self
            .struck
            .take()
            .filter(|_| perfect)
            .and_then(|(_, uid)| uid);
        let dir = self.order_direction(index);
        let last = &mut self.shells[index];
        let (at, overdrive) = (last.pos, last.overdrive);
        let will = last.will + u32::from(perfect);
        last.dismiss();
        let next = (index + 1) % self.shells.len();
        let speed = self.tunables.speed_scale;
        self.shells[next].order(at, dir, speed, overdrive, will, off);
        self.primed = next;
        events.push(Event::Ordered {
            shell: next,
            pos: at,
            perfect,
        });
        self.hook(next, events, |h, cast| h.on_fire(cast));
    }

    /// Remembers the last thing the shell in flight struck, and shows that now is the time.
    fn note_blow(&mut self, start: usize, events: &[Event]) {
        let Some(index) = self.commanded() else {
            return;
        };
        let shell = &self.shells[index];
        if shell.state == ShellState::Recalling {
            return;
        }
        for event in &events[start..] {
            let uid = match *event {
                Event::ShellHit { shell, uid } if shell == index => Some(uid),
                Event::Bounced { shell, .. } if shell == index => None,
                _ => continue,
            };
            self.struck = Some((self.time, uid));
            self.world.flashes.push(Flash::new(
                Mark::Ring {
                    center: shell.pos,
                    radius: 1.0,
                    ink: Ink::Shimmer,
                },
                ORDER_LATE_SECS,
            ));
        }
    }

    /// A dash through the shell takes it out of the air, as good as a Perfect Catch.
    fn snatch(&mut self, events: &mut Vec<Event>) {
        let Some(index) = self.commanded() else {
            return;
        };
        let (from, to) = (self.player.prev_pos, self.player.pos);
        let shell = &mut self.shells[index];
        if shell.age < SNATCH_AFTER_SECS
            || !segment_touches_circle(from, to, shell.pos, SNATCH_REACH)
        {
            return;
        }
        shell.snatch();
        self.primed = self.opener.min(self.shells.len() - 1);
        self.catch.reward();
        events.push(Event::Caught { shell: index });
        events.push(Event::PerfectCatch { shell: index });
        self.hook(index, events, |h, cast| h.on_catch(cast, true));
    }

    fn step_shells(&mut self, dt: f32, events: &mut Vec<Event>) {
        for index in 0..self.shells.len() {
            let before = self.shells[index].state;
            let catch_age = self.shells[index].state_secs;
            let start = events.len();
            let mut flight = Flight {
                arena: &mut self.arena,
                world: &mut self.world,
                player_pos: self.player.pos,
                flight_drag: self.tunables.flight_drag,
                recall_end_speed: self.tunables.recall_end_speed,
                speed_scale: self.tunables.speed_scale,
                ricochet_only: self.tunables.ricochet_only,
                force_conductive: self.tunables.force_conductive,
                events,
            };
            self.shells[index].step(index, dt, &mut flight);
            self.dispatch(index, start, events);
            if self.shells[index].state == ShellState::Recalling {
                self.hook(index, events, |h, cast| h.on_recall_tick(cast, dt));
            }
            if before == ShellState::Recalling && self.shells[index].state == ShellState::Caught {
                self.catch_shell(index, events);
            }
            let shell = &self.shells[index];
            if self.world.seals.has(ChallengeSeal::PerfectCatch)
                && before == ShellState::Caught
                && !shell.supercharged
            {
                let deadline = self.catch.late_secs().min(crate::shell::CAUGHT_SECS);
                if catch_age <= deadline
                    && (catch_age + dt > deadline || shell.state != ShellState::Caught)
                {
                    let before = self.player.petals;
                    self.player.hurt(shell.prev_pos, events);
                    self.took_hit_this_room |= self.player.petals < before;
                }
            }
            self.hook(index, events, |h, cast| h.on_tick(cast, dt));
        }
    }

    fn shells_break_props(&mut self, dt: f32, events: &mut Vec<Event>) {
        for s in &self.shells {
            let quick = match s.state {
                ShellState::Launched | ShellState::Flying | ShellState::Recalling => true,
                // The last stretch of a recall.
                ShellState::Caught => s.state_secs == 0.0,
                // Knocked along the floor by a blast.
                ShellState::Sitting => s.vel.length() > 3.0,
                ShellState::Idle => false,
            };
            if !quick {
                continue;
            }
            // On the tick it is fired, the way out from the skater counts too.
            let from = if s.state != ShellState::Caught && s.age <= dt * 1.5 {
                self.player.pos
            } else {
                s.prev_pos
            };
            props::shatter(&mut self.world.props, from, s.pos, shell::RADIUS, events);
        }
    }

    fn catch_shell(&mut self, index: usize, events: &mut Vec<Event>) {
        events.push(Event::Caught { shell: index });
        let shell = &mut self.shells[index];
        let speed = self.player.vel.length();
        let towards_shell = (shell.prev_pos - self.player.pos).normalize_or_zero();
        let skated_into_it = speed >= SKATE_PASS_SPEED
            && self.player.vel.dot(towards_shell) >= speed * SKATE_PASS_ALIGNMENT;
        let tapped = self.catch.covers(self.time);
        if tapped {
            self.catch.reward();
        }
        let perfect = tapped || skated_into_it;
        if perfect {
            shell.supercharged = true;
            events.push(Event::PerfectCatch { shell: index });
        }
        self.hook(index, events, |h, cast| h.on_catch(cast, perfect));
    }

    /// A tap that lands just after a shell arrives still counts.
    fn upgrade_late_catches(&mut self, dt: f32, events: &mut Vec<Event>) {
        for (index, shell) in self.shells.iter_mut().enumerate() {
            if shell.state == ShellState::Caught
                // Shells have not been advanced for this step yet.
                && shell.state_secs + dt <= self.catch.late_secs()
                && !shell.supercharged
            {
                shell.supercharged = true;
                self.catch.reward();
                events.push(Event::PerfectCatch { shell: index });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{FloorPatch, WallSeg};
    use crate::behaviors::shells::Arc as ArcHook;
    use crate::content::{GroundPatch, PatchKind, WallKind};
    use crate::entity::Body;
    use crate::registry::Reader;

    fn room_arena() -> Arena {
        Arena {
            boundary: vec![
                Vec2::new(-12.0, -8.0),
                Vec2::new(12.0, -8.0),
                Vec2::new(12.0, 8.0),
                Vec2::new(-12.0, 8.0),
            ],
            ..Arena::default()
        }
    }

    fn test_game(arena: Arena) -> Game {
        let mut game = Game::new(arena, Vec2::ZERO);
        game.tunables.assist_strength = 0.0;
        game
    }

    fn body_at(pos: Vec2, foe: bool, vel: Vec2) -> Body {
        let mut body = Body::new("test", pos, 0.6);
        body.vel = vel;
        body.foe = foe;
        if foe {
            body.tags = Tags::of(&[Tag::Breakable]);
        }
        body
    }

    fn dummy(pos: Vec2) -> Box<dyn Behavior> {
        Box::new(Dummy {
            home: pos,
            sway: Vec2::ZERO,
        })
    }

    #[test]
    fn aim_preview_hides_when_no_shell_ready_or_curved_shell_is_next() {
        let mut game = test_game(Arena::default());
        assert!(game.aim_preview().is_some());

        // Spend all shells -> None.
        for s in &mut game.shells {
            s.state = ShellState::Sitting;
        }
        assert_eq!(game.aim_preview(), None);

        // Ready a curved shell (Arc) -> no straight bank preview.
        game.shells[0].state = ShellState::Idle;
        game.primed = 0;
        let params = [("turn_per_speed".to_string(), 0.2_f32)]
            .into_iter()
            .collect();
        game.kits[0].hooks = ArcHook::make(&mut Reader::new(&params));
        let preview = game.aim_preview().unwrap();
        assert_eq!(preview.bank, None);
    }

    #[test]
    fn aim_preview_matches_actual_wall_bounce_and_exit_cap() {
        let mut game = test_game(room_arena());
        game.player.pos = Vec2::new(6.0, 0.0);
        game.player.aim = Vec2::new(1.0, 1.0).normalize();
        let preview = game.aim_preview().unwrap();
        let bank = preview.bank.expect("wall bank expected");
        let (min_b, max_b) = game.arena.bounds();
        // Hits right wall at x = max_b.x - shell::RADIUS.
        assert!((bank.bounce.x - (max_b.x - shell::RADIUS)).abs() < 0.05);
        assert!(bank.bounce.y > 0.0 && bank.bounce.y < max_b.y && bank.bounce.y > min_b.y);
        let exit = bank.exit_end.expect("exit leg expected");
        assert!(exit.x < bank.bounce.x, "reflects back left");
        assert!(exit.y > bank.bounce.y, "continues downward");
        assert!(
            bank.bounce.distance(exit) <= 3.01,
            "exit preview capped at 3 m"
        );
        assert!(!bank.predicted_hit);
    }

    #[test]
    fn aim_preview_stops_at_uncertain_moving_targets_and_boost_strips() {
        // Stationary foe on exit leg sets predicted_hit; moving foe stops exit without promising hit.
        let mut stationary = test_game(room_arena());
        let (_, max_b) = stationary.arena.bounds();
        stationary.player.pos = Vec2::new(max_b.x - 4.0, 0.0);
        stationary.player.aim = Vec2::new(1.0, 0.4).normalize();
        let preview = stationary.aim_preview().unwrap();
        let bank = preview.bank.unwrap();
        let target_pos = bank.bounce + (bank.exit_end.unwrap() - bank.bounce).normalize() * 1.8;
        stationary
            .world
            .spawn(body_at(target_pos, true, Vec2::ZERO), dummy(target_pos));
        let hit_preview = stationary.aim_preview().unwrap().bank.unwrap();
        assert!(hit_preview.predicted_hit);
        stationary.tunables.ricochet_only = true;
        stationary.world.seals = crate::modes::SealSet::from_key("RX");
        assert!(
            !stationary
                .aim_preview()
                .unwrap()
                .bank
                .unwrap()
                .predicted_hit
        );
        let mut events = Vec::new();
        for tick in 0..60 {
            stationary.step(
                &Input {
                    fire: tick == 0,
                    ..Input::default()
                },
                1.0 / 120.0,
                &mut events,
            );
        }
        assert!(events.iter().any(|e| matches!(e, Event::Deflected { .. })));
        assert!(stationary.world.bodies().any(|b| b.foe && b.alive()));
        assert!(hit_preview.bounce.distance(hit_preview.exit_end.unwrap()) < 1.8);

        let mut moving = test_game(room_arena());
        moving.player.pos = Vec2::new(max_b.x - 4.0, 0.0);
        moving.player.aim = Vec2::new(1.0, 0.4).normalize();
        moving.world.spawn(
            body_at(target_pos, true, Vec2::new(0.0, 3.0)),
            dummy(target_pos),
        );
        let mov_preview = moving.aim_preview().unwrap().bank.unwrap();
        assert!(!mov_preview.predicted_hit);
        assert!(mov_preview.bounce.distance(mov_preview.exit_end.unwrap()) < 1.8);

        // Moving target on leg 1 stops the preview before the wall (no bank drawn).
        let mut blocked = test_game(room_arena());
        blocked.player.pos = Vec2::new(max_b.x - 6.0, 0.0);
        blocked.player.aim = Vec2::X;
        let block_pos = Vec2::new(max_b.x - 3.0, 0.0);
        blocked.world.spawn(
            body_at(block_pos, true, Vec2::new(0.0, 2.0)),
            dummy(block_pos),
        );
        assert_eq!(blocked.aim_preview().unwrap().bank, None);

        // Boost strip on leg 1 stops the preview before the wall.
        let mut arena = room_arena();
        arena.patches.push(FloorPatch::from_def(&GroundPatch {
            kind: PatchKind::Boost,
            center: (max_b.x - 3.0, 0.0),
            half: (1.2, 2.0),
            rotation_deg: 0.0,
            dir: Some((0.0, 1.0)),
        }));
        let mut boosted = test_game(arena);
        boosted.player.pos = Vec2::new(max_b.x - 6.0, 0.0);
        boosted.player.aim = Vec2::X;
        assert_eq!(boosted.aim_preview().unwrap().bank, None);

        // Mirror wall extends exit leg using full flight drag and mirror speed boost.
        let mut mirror_arena = room_arena();
        mirror_arena.walls.push(WallSeg::new(
            Vec2::new(4.0, -5.0),
            Vec2::new(4.0, 5.0),
            WallKind::Mirror,
        ));
        let mut mirror_game = test_game(mirror_arena);
        mirror_game.shells[0].stats.max_bounces = 1;
        mirror_game.player.pos = Vec2::ZERO;
        mirror_game.player.aim = Vec2::new(1.0, 0.3).normalize();
        let m_bank = mirror_game.aim_preview().unwrap().bank.unwrap();
        assert!((m_bank.bounce.distance(m_bank.exit_end.unwrap()) - 3.0).abs() < 0.05);
    }
}
