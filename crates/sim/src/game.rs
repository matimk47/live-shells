//! One clearing in play: the player, their clip and everything in it, advanced in fixed steps.

use std::sync::Arc;

use glam::Vec2;

use crate::aim;
use crate::arena::Arena;
use crate::behaviors::{enemies::Dummy, shells::Kinetic};
use crate::catch::CatchWindow;
use crate::content::{DecorKind, ShapeDefinition, Tag};
use crate::entity::{Behavior, Body, Mark, Peer, Tags};
use crate::hooks::{Cast, Hooks};
use crate::nav::NavField;
use crate::player::Player;
use crate::props::{self, Prop};
use crate::registry::Catalog;
use crate::shell::{Flight, Shell, ShellState, recall_speed};
use crate::tuning::{input as buffer, player, shell, world as rules};
use crate::world::World;

/// Fixed simulation rate.
pub const STEP_HZ: f64 = 120.0;
/// Default combo decay window for timed modes (Endless defaults to `None`: resets only on hit).
pub const COMBO_WINDOW_SECS: f32 = 6.0;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Fired {
        shell: usize,
        supercharged: bool,
    },
    Bounced {
        shell: usize,
        pos: Vec2,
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
        pos: Vec2,
    },
    Deflected {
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
    Collected {
        pos: Vec2,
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
        for (shell, kit) in self.shells.iter().zip(&self.kits) {
            kit.hooks.marks(shell, &peers, self.player.pos, &mut marks);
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
            .product();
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
        }
        self.step_shells(dt, events);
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

    fn step_shells(&mut self, dt: f32, events: &mut Vec<Event>) {
        for index in 0..self.shells.len() {
            let before = self.shells[index].state;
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
