//! One shell's state machine and motion.
//!
//! `Idle -> Launched -> Flying -> Sitting -> Recalling -> Caught -> Idle`. A shell may also
//! be recalled straight from flight once the post-fire lockout has passed.

use glam::Vec2;

use crate::arena::Arena;
use crate::collision::{closest_on_segment, reflect, segment_touches_circle};
use crate::content::{Tag, WallKind};
use crate::entity::{Cause, Damage, Outcome, Peer, Tags};
use crate::game::Event;
use crate::tuning::{player, shell as tune, world as rules};
use crate::world::World;

/// A shell that somehow flies this long is put to rest.
pub(crate) const FLIGHT_FAILSAFE_SECS: f32 = 8.0;
/// A recall that somehow lasts this long ends in a catch.
const RECALL_FAILSAFE_SECS: f32 = 5.5;
/// Time over which recall accelerates to full speed.
const RECALL_RAMP_SECS: f32 = 0.45;
/// How long the catch flash lasts before the shell rejoins the orbit.
pub const CAUGHT_SECS: f32 = 0.1;
/// Drag on a shell that is coming to rest, so it eases to a stop over a few metres.
pub(crate) const GLIDE_DRAG: f32 = 6.0;
const REST_SPEED: f32 = 0.25;
pub(crate) const SUPERCHARGE_SPEED: f32 = 1.35;
/// Speed multiplier applied when a shell bounces off a mirror wall.
pub(crate) const MIRROR_SPEED_MULT: f32 = 1.22;
/// Wall bounces beyond a shell's own limit before one wedged in a gap is stopped dead.
const WEDGED_BOUNCES: u32 = 8;
/// How far a guided bounce looks for a foe, and how far it will turn to meet it: further off
/// another foe, so that a hit in a crowd carries on through it.
const GUIDE_RANGE: f32 = 16.0;
pub(crate) const WALL_CONE: f32 = 0.6;
const FOE_CONE: f32 = 1.3;
/// The least a guided bounce sets off at, before a shell's own pace.
pub(crate) const GUIDED_SPEED: f32 = 22.0;
/// The most bounces that add to a blow.
pub const MAX_CHAIN: u32 = 3;
/// A supercharged flight hits this many times as hard.
const OVERDRIVE_DAMAGE: f32 = 2.0;

/// What makes one kind of shell differ from another in flight.
#[derive(Debug, Clone, Copy)]
pub struct ShellStats {
    pub speed_scale: f32,
    pub damage: f32,
    pub mass: f32,
    pub max_bounces: u32,
    pub tags: Tags,
}

impl Default for ShellStats {
    fn default() -> Self {
        Self {
            speed_scale: 1.0,
            damage: 1.0,
            mass: 1.0,
            max_bounces: tune::MAX_BOUNCES,
            tags: Tags::of(&[Tag::Bouncy]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellState {
    Idle,
    Launched,
    Flying,
    Sitting,
    Recalling,
    Caught,
}

#[derive(Debug, Clone)]
pub struct Shell {
    pub state: ShellState,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    pub state_secs: f32,
    /// Seconds since this shell was last fired.
    pub age: f32,
    pub bounces: u32,
    /// Includes mirrors, which do not consume the normal bounce budget.
    pub ricochets: u32,
    /// The next launch is boosted (earned by a Perfect Catch).
    pub supercharged: bool,
    /// Bounces so far on this flight under `Tunables::guided_bounces`; each adds to the blow.
    pub chain: u32,
    /// The last bounce sent it at a foe, so nothing else should turn it.
    pub homed: bool,
    /// The current flight is boosted.
    pub overdrive: bool,
    pub stats: ShellStats,
    /// Extra damage picked up during this flight.
    pub heat: f32,
    /// Sideways velocity added to a recall for one step.
    pub drift: Vec2,
    /// Bodies already struck on this leg, so one pass counts once.
    touched: Vec<u32>,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            state: ShellState::Idle,
            pos: Vec2::ZERO,
            prev_pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            state_secs: 0.0,
            age: 0.0,
            bounces: 0,
            ricochets: 0,
            supercharged: false,
            chain: 0,
            homed: false,
            overdrive: false,
            stats: ShellStats::default(),
            heat: 0.0,
            drift: Vec2::ZERO,
            touched: Vec::new(),
        }
    }
}

/// Where a shell at `from` bouncing off along `vel` should go to meet a foe instead: the
/// nearest one within `cone` of its heading with nothing in the way, led a little. It goes at
/// `least` that fast, or a long shot would have nothing left to bounce with.
pub(crate) fn guide(
    arena: &Arena,
    world: &World,
    from: Vec2,
    vel: Vec2,
    least: f32,
    cone: f32,
    off: Option<u32>,
) -> Option<Vec2> {
    let speed = vel.length().max(least);
    world
        .bodies()
        .filter(|b| b.foe && b.solid() && Some(b.uid) != off)
        .filter_map(|b| {
            let away = b.pos.distance(from);
            let to = b.pos + b.vel * (away / speed) - from;
            let turn = vel.angle_to(to).abs();
            let clear = away <= GUIDE_RANGE
                && turn <= cone
                && arena.sweep_projectile(from, to, tune::RADIUS).is_none();
            clear.then_some((away * (1.0 + turn), to))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, to)| to.normalize_or_zero() * speed)
}

/// How fast a recall has ramped up to after `secs`, before any stage slows it.
pub(crate) fn recall_speed(secs: f32, end_speed: f32) -> f32 {
    let ramp = (secs / RECALL_RAMP_SECS).min(1.0);
    tune::RECALL_START_SPEED + (end_speed - tune::RECALL_START_SPEED) * ramp
}

/// What a shell needs from its surroundings while it moves.
pub struct Flight<'a> {
    pub arena: &'a mut Arena,
    pub world: &'a mut World,
    pub player_pos: Vec2,
    pub flight_drag: f32,
    pub recall_end_speed: f32,
    /// Slows every shell speed, for pedestal stages.
    pub speed_scale: f32,
    /// Challenge Seal: only banked shells damage enemies.
    pub ricochet_only: bool,
    /// Challenge Seal: every shell delivers shock on impact.
    pub force_conductive: bool,
    /// Bounces bend towards foes and add to the blow.
    pub guided: bool,
    pub events: &'a mut Vec<Event>,
}

impl Shell {
    pub fn idle_at(pos: Vec2) -> Self {
        Self {
            pos,
            prev_pos: pos,
            ..Self::default()
        }
    }

    fn enter(&mut self, state: ShellState) {
        self.state = state;
        self.state_secs = 0.0;
    }

    /// Damage the next blow would do.
    pub fn power(&self) -> f32 {
        let boost = if self.overdrive {
            OVERDRIVE_DAMAGE
        } else {
            1.0
        };
        let chain = 1.0 + self.chain.min(MAX_CHAIN) as f32;
        self.stats.damage * boost * chain + self.heat
    }

    /// Whether the next blow is worth more than usual.
    pub fn is_hot(&self) -> bool {
        self.supercharged || self.overdrive || self.heat > 0.0 || self.chain > 0
    }

    fn unchain(&mut self) {
        self.chain = 0;
        self.homed = false;
    }

    /// Counts a bounce just made, and turns it on a foe within `cone` of where it was going.
    fn steer(&mut self, cone: f32, off: Option<u32>, flight: &Flight) {
        if !flight.guided {
            return;
        }
        self.chain += 1;
        let least = GUIDED_SPEED * self.stats.speed_scale * flight.speed_scale;
        let turned = guide(
            flight.arena,
            flight.world,
            self.pos,
            self.vel,
            least,
            cone,
            off,
        );
        self.homed = turned.is_some();
        self.vel = turned.unwrap_or(self.vel);
    }

    pub fn peer(&self) -> Peer {
        Peer {
            state: self.state,
            pos: self.pos,
            prev_pos: self.prev_pos,
            age: self.age,
            wired: false,
        }
    }

    /// Whether the shell is out in the arena, not orbiting or being caught.
    pub fn is_out(&self) -> bool {
        matches!(
            self.state,
            ShellState::Launched | ShellState::Flying | ShellState::Sitting | ShellState::Recalling
        )
    }

    pub fn can_recall(&self) -> bool {
        matches!(
            self.state,
            ShellState::Launched | ShellState::Flying | ShellState::Sitting
        ) && self.age >= tune::RECALL_LOCKOUT_SECS
    }

    /// Starts a flight at `origin`, the player's centre, which is always open floor. Call
    /// `leave_muzzle` next; hooks run in between, while the heading is still the one aimed.
    pub fn launch(
        &mut self,
        index: usize,
        origin: Vec2,
        dir: Vec2,
        speed_scale: f32,
        events: &mut Vec<Event>,
    ) {
        self.overdrive = self.supercharged;
        self.supercharged = false;
        self.heat = 0.0;
        self.unchain();
        self.drift = Vec2::ZERO;
        let speed = tune::LAUNCH_SPEED
            * self.stats.speed_scale
            * speed_scale
            * if self.overdrive {
                SUPERCHARGE_SPEED
            } else {
                1.0
            };
        self.enter(ShellState::Launched);
        self.pos = origin;
        self.prev_pos = origin;
        self.vel = dir * speed;
        self.age = 0.0;
        self.bounces = 0;
        self.ricochets = 0;
        self.touched.clear();
        events.push(Event::Fired {
            shell: index,
            supercharged: self.overdrive,
        });
    }

    /// Carries a launched shell out to the muzzle with collision, so it cannot start inside
    /// a wall.
    pub fn leave_muzzle(&mut self, index: usize, flight: &mut Flight) {
        let speed = self.vel.length();
        if speed > 0.0 {
            self.travel(index, (player::RADIUS + tune::RADIUS) / speed, flight);
        }
    }

    pub fn recall(&mut self) {
        self.enter(ShellState::Recalling);
        self.unchain();
        self.touched.clear();
    }

    pub fn step(&mut self, index: usize, dt: f32, flight: &mut Flight) {
        self.prev_pos = self.pos;
        self.state_secs += dt;
        self.age += dt;
        match self.state {
            ShellState::Idle => {
                self.pos = flight.player_pos;
                self.prev_pos = self.pos;
            }
            ShellState::Launched | ShellState::Flying => self.fly(index, dt, flight),
            ShellState::Sitting => self.glide(index, dt, flight),
            ShellState::Recalling => self.home(index, dt, flight),
            ShellState::Caught => {
                self.pos = flight.player_pos;
                if self.state_secs >= CAUGHT_SECS {
                    self.enter(ShellState::Idle);
                }
            }
        }
    }

    // Give short-lived shells enough bounces to meet the higher Bank Shots tiers.
    pub(crate) fn bounce_limit(&self, world: &World) -> u32 {
        let tier = world.seals.tier(crate::modes::ChallengeSeal::RicochetOnly);
        if tier > 1 {
            self.stats.max_bounces.max(u32::from(tier))
        } else {
            self.stats.max_bounces
        }
    }

    fn fly(&mut self, index: usize, dt: f32, flight: &mut Flight) {
        // Past its last bounce a shell brakes hard, but stays live until it is slow so it
        // cannot pass through a target at speed.
        let drag = if self.bounces >= self.bounce_limit(flight.world) {
            GLIDE_DRAG
        } else {
            flight.flight_drag
        };
        let surf = flight.arena.surface_at(self.pos, tune::RADIUS);
        if surf.boost_vec != Vec2::ZERO {
            self.vel += surf.boost_vec * 1.4 * dt;
        }
        self.vel *= (-drag * dt).exp();
        self.travel(index, dt, flight);
        if matches!(self.state, ShellState::Launched | ShellState::Flying) {
            if self.vel.length() < tune::SETTLE_SPEED * flight.speed_scale
                || self.age > FLIGHT_FAILSAFE_SECS
            {
                self.settle(index, flight);
            } else if self.state == ShellState::Launched && self.age >= tune::RECALL_LOCKOUT_SECS {
                self.enter(ShellState::Flying);
            }
        }
        self.keep_in_bounds(index, flight);
    }

    fn glide(&mut self, index: usize, dt: f32, flight: &mut Flight) {
        self.vel *= (-GLIDE_DRAG * dt).exp();
        if self.vel.length() < REST_SPEED {
            self.vel = Vec2::ZERO;
        }
        self.travel(index, dt, flight);
        self.keep_in_bounds(index, flight);
    }

    fn settle(&mut self, index: usize, flight: &mut Flight) {
        self.enter(ShellState::Sitting);
        self.unchain();
        self.overdrive = false;
        self.heat = 0.0;
        flight.events.push(Event::Settled { shell: index });
    }

    /// Moves along `vel` for `secs`, bouncing off geometry and, while flying, striking bodies.
    fn travel(&mut self, index: usize, secs: f32, flight: &mut Flight) {
        let mut left = secs;
        for _ in 0..8 {
            let delta = self.vel * left;
            let live = matches!(self.state, ShellState::Launched | ShellState::Flying);
            let wall_hit = flight.arena.sweep_projectile(self.pos, delta, tune::RADIUS);
            let body = live
                .then(|| {
                    flight
                        .world
                        .first_hit(self.pos, delta, tune::RADIUS, &self.touched)
                })
                .flatten()
                .filter(|&(_, hit)| wall_hit.is_none_or(|(w, _)| hit.t < w.t));

            if let Some((uid, hit)) = body {
                self.touched.push(uid);
                let mirror = flight
                    .world
                    .get(uid)
                    .is_some_and(|e| e.body.tags.has(Tag::Reflector));
                let foe = flight.world.get(uid).is_some_and(|e| e.body.foe);
                let outcome = self.strike(index, uid, hit.normal, flight);
                // Bouncy shells (including basic Kinetic shots) ricochet off enemies even on a
                // killing blow; shattered props/jars and non-bouncy heavy slugs fly through.
                let should_bounce =
                    outcome != Outcome::Destroyed || (foe && self.stats.tags.has(Tag::Bouncy));
                if should_bounce {
                    let contact = Arena::contact_point(self.pos, delta, hit);
                    // Easing off the body must not carry the shell into a wall behind it.
                    self.pos = flight.arena.hold_to_floor(self.pos, contact, tune::RADIUS);
                    self.vel = reflect(self.vel, hit.normal);
                    left *= 1.0 - hit.t;
                    self.steer(if foe { FOE_CONE } else { WALL_CONE }, Some(uid), flight);
                    if mirror {
                        // A mirror shot costs no bounce.
                        self.ricochets += 1;
                        self.touched.clear();
                        flight.events.push(Event::Bounced {
                            shell: index,
                            pos: self.pos,
                            speed: self.vel.length(),
                        });
                    }
                }
                continue;
            }
            let Some((hit, seg_hit)) = wall_hit else {
                self.pos += delta;
                return;
            };
            let is_mirror = seg_hit.is_some_and(|w| w.kind == WallKind::Mirror);
            let cracked_idx = seg_hit
                .filter(|w| w.kind == WallKind::Cracked)
                .map(|w| w.index);
            let contact = Arena::contact_point(self.pos, delta, hit);
            self.pos = flight.arena.hold_to_floor(self.pos, contact, tune::RADIUS);
            self.vel = reflect(self.vel, hit.normal);
            if is_mirror {
                self.vel *= MIRROR_SPEED_MULT;
            }
            left *= 1.0 - hit.t;
            if live {
                if let Some(wi) = cracked_idx
                    && let Some(pos) = flight.arena.damage_wall(wi, self.power())
                {
                    flight.events.push(Event::WallBroken { pos });
                }
                if !is_mirror {
                    self.bounces += 1;
                }
                self.ricochets += 1;
                self.touched.clear();
                self.steer(WALL_CONE, None, flight);
                flight.events.push(Event::Bounced {
                    shell: index,
                    pos: self.pos,
                    speed: self.vel.length(),
                });
                if self.bounces >= self.bounce_limit(flight.world) + WEDGED_BOUNCES {
                    self.vel = Vec2::ZERO;
                    return;
                }
            }
        }
    }

    /// Delivers this shell's verbs to a body.
    fn strike(&self, index: usize, uid: u32, side: Vec2, flight: &mut Flight) -> Outcome {
        let push = self.vel * self.stats.mass * rules::SHELL_PUSH;
        self.deliver(index, uid, side, push, flight)
    }

    fn deliver(
        &self,
        index: usize,
        uid: u32,
        side: Vec2,
        push: Vec2,
        flight: &mut Flight,
    ) -> Outcome {
        flight.world.apply_force(uid, push);
        let foe = flight.world.get(uid).is_some_and(|e| e.body.foe);
        if flight.ricochet_only
            && foe
            && self.ricochets
                < u32::from(
                    flight
                        .world
                        .seals
                        .tier(crate::modes::ChallengeSeal::RicochetOnly)
                        .max(1),
                )
        {
            flight.events.push(Event::Deflected {
                pos: flight.world.get(uid).map_or(self.pos, |e| e.body.pos),
            });
            flight.events.push(Event::ShellHit { shell: index, uid });
            return Outcome::Deflected;
        }
        let damage = Damage {
            amount: self.power(),
            side,
            tags: self.stats.tags,
            cause: Cause::Shell,
        };
        let mut outcome = flight.world.apply_damage(uid, damage, flight.events);
        if self.stats.tags.has(Tag::Conductive) || flight.force_conductive {
            flight.world.apply_shock(uid, 1.0, flight.events);
            // What the shock shattered is flown through, like what the blow did.
            if flight.world.get(uid).is_none_or(|e| !e.body.alive()) {
                outcome = Outcome::Destroyed;
            }
        }
        flight.events.push(Event::ShellHit { shell: index, uid });
        outcome
    }

    /// Recall: straight at the player's current position, over walls, cutting through
    /// everything on the way.
    fn home(&mut self, index: usize, dt: f32, flight: &mut Flight) {
        let speed = recall_speed(self.state_secs, flight.recall_end_speed) * flight.speed_scale;
        let offset = flight.player_pos - self.pos;
        let distance = offset.length();
        let dir = offset.normalize_or_zero();
        let arrived = distance - speed * dt <= player::RADIUS + tune::RADIUS
            || self.state_secs > RECALL_FAILSAFE_SECS;
        let next = if arrived {
            flight.player_pos
        } else {
            self.pos + (dir * speed + self.drift) * dt
        };
        self.drift = Vec2::ZERO;

        let crossed: Vec<(u32, Vec2, Vec2)> = flight
            .world
            .bodies()
            // Panels are passed over like walls.
            .filter(|b| b.solid() && b.ends().is_none() && !self.touched.contains(&b.uid))
            // Test in the body's frame so a moving one cannot slip between steps.
            .filter(|b| {
                segment_touches_circle(
                    self.pos - b.prev_pos,
                    next - b.pos,
                    Vec2::ZERO,
                    b.radius + tune::RADIUS,
                )
            })
            .map(|b| {
                let side = (self.pos - b.pos).normalize_or(-dir);
                // Knocked aside and dragged along.
                let away =
                    (b.pos - closest_on_segment(b.pos, self.pos, next)).normalize_or(dir.perp());
                let shove = (away + dir * 0.35).normalize_or_zero();
                (b.uid, side, shove)
            })
            .collect();
        for (uid, side, shove) in crossed {
            self.touched.push(uid);
            let push = shove * speed * self.stats.mass * rules::SHELL_PUSH * 0.7;
            self.deliver(index, uid, side, push, flight);
            flight.world.note_pass(uid, index);
        }

        self.pos = next;
        self.vel = dir * speed;
        if arrived {
            self.overdrive = false;
            self.heat = 0.0;
            self.enter(ShellState::Caught);
        }
    }

    /// No ammo is ever lost: anything outside the floor is put back at rest.
    fn keep_in_bounds(&mut self, index: usize, flight: &mut Flight) {
        let inside = self.pos.is_finite()
            && crate::collision::point_in_polygon(self.pos, &flight.arena.boundary);
        if !inside {
            self.pos = flight.arena.recover(self.pos, tune::RADIUS);
            self.prev_pos = self.pos;
            self.vel = Vec2::ZERO;
            self.enter(ShellState::Sitting);
            flight.events.push(Event::Recovered { shell: index });
        }
    }
}
