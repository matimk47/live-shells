//! One shell's state machine and motion.
//!
//! `Idle -> Launched -> Flying -> Sitting -> Recalling -> Caught -> Idle`. A shell may also
//! be recalled straight from flight once the post-fire lockout has passed.

use glam::Vec2;

use crate::arena::Arena;
use crate::collision::{Hit, reflect, segment_touches_circle, sweep_circle};
use crate::game::Event;
use crate::target::Target;
use crate::tuning::{player, shell as tune};

/// A shell that somehow flies this long is put to rest.
const FLIGHT_FAILSAFE_SECS: f32 = 8.0;
/// A recall that somehow lasts this long ends in a catch.
const RECALL_FAILSAFE_SECS: f32 = 4.0;
/// Time over which recall accelerates to full speed.
const RECALL_RAMP_SECS: f32 = 0.45;
/// How long the catch flash lasts before the shell rejoins the orbit.
pub const CAUGHT_SECS: f32 = 0.1;
/// Drag on a shell that is coming to rest, so it eases to a stop over a few metres.
const GLIDE_DRAG: f32 = 6.0;
const REST_SPEED: f32 = 0.25;
const SUPERCHARGE_SPEED: f32 = 1.35;
const BASE_DAMAGE: f32 = 1.0;
const SUPERCHARGE_DAMAGE: f32 = 2.0;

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
    /// The next launch is boosted (earned by a Perfect Catch).
    pub supercharged: bool,
    /// The current flight is boosted.
    pub overdrive: bool,
    /// Targets already struck on this leg, so one pass counts once.
    touched: Vec<usize>,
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
            supercharged: false,
            overdrive: false,
            touched: Vec::new(),
        }
    }
}

/// What a shell needs from the world while it moves.
pub struct World<'a> {
    pub arena: &'a Arena,
    pub targets: &'a mut [Target],
    pub player_pos: Vec2,
    pub flight_drag: f32,
    pub recall_end_speed: f32,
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

    /// Launches from `origin` (the player's centre, which is always open floor) and carries
    /// the shell out to the muzzle with collision, so it cannot start inside a wall.
    pub fn fire(&mut self, index: usize, origin: Vec2, dir: Vec2, world: &mut World) {
        self.overdrive = self.supercharged;
        self.supercharged = false;
        let speed = tune::LAUNCH_SPEED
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
        self.touched.clear();
        world.events.push(Event::Fired {
            shell: index,
            supercharged: self.overdrive,
        });
        self.travel(index, (player::RADIUS + tune::RADIUS) / speed, world);
    }

    pub fn recall(&mut self) {
        self.enter(ShellState::Recalling);
        self.touched.clear();
    }

    pub fn step(&mut self, index: usize, dt: f32, world: &mut World) {
        self.prev_pos = self.pos;
        self.state_secs += dt;
        self.age += dt;
        match self.state {
            ShellState::Idle => {
                self.pos = world.player_pos;
                self.prev_pos = self.pos;
            }
            ShellState::Launched | ShellState::Flying => self.fly(index, dt, world),
            ShellState::Sitting => self.glide(index, dt, world),
            ShellState::Recalling => self.home(dt, world),
            ShellState::Caught => {
                self.pos = world.player_pos;
                if self.state_secs >= CAUGHT_SECS {
                    self.enter(ShellState::Idle);
                }
            }
        }
    }

    fn fly(&mut self, index: usize, dt: f32, world: &mut World) {
        // Past its last bounce a shell brakes hard, but stays live until it is slow so it
        // cannot pass through a target at speed.
        let drag = if self.bounces >= tune::MAX_BOUNCES {
            GLIDE_DRAG
        } else {
            world.flight_drag
        };
        self.vel *= (-drag * dt).exp();
        self.travel(index, dt, world);
        if matches!(self.state, ShellState::Launched | ShellState::Flying) {
            if self.vel.length() < tune::SETTLE_SPEED || self.age > FLIGHT_FAILSAFE_SECS {
                self.settle(index, world);
            } else if self.state == ShellState::Launched && self.age >= tune::RECALL_LOCKOUT_SECS {
                self.enter(ShellState::Flying);
            }
        }
        self.keep_in_bounds(index, world);
    }

    fn glide(&mut self, index: usize, dt: f32, world: &mut World) {
        self.vel *= (-GLIDE_DRAG * dt).exp();
        if self.vel.length() < REST_SPEED {
            self.vel = Vec2::ZERO;
        }
        self.travel(index, dt, world);
        self.keep_in_bounds(index, world);
    }

    fn settle(&mut self, index: usize, world: &mut World) {
        self.enter(ShellState::Sitting);
        self.overdrive = false;
        world.events.push(Event::Settled { shell: index });
    }

    /// Moves along `vel` for `secs`, bouncing off geometry and, while flying, striking targets.
    fn travel(&mut self, index: usize, secs: f32, world: &mut World) {
        let mut left = secs;
        for _ in 0..8 {
            let delta = self.vel * left;
            let wall = world.arena.sweep(self.pos, delta, tune::RADIUS);
            let struck = matches!(self.state, ShellState::Launched | ShellState::Flying)
                .then(|| self.first_target(delta, world.targets))
                .flatten()
                .filter(|&(_, hit)| wall.is_none_or(|w| hit.t < w.t));

            if let Some((target, hit)) = struck {
                self.touched.push(target);
                // A shattered target is flown through; a survivor deflects the shell.
                if !self.strike(target, world) {
                    self.pos = Arena::contact_point(self.pos, delta, hit);
                    self.vel = reflect(self.vel, hit.normal);
                    left *= 1.0 - hit.t;
                }
                continue;
            }
            let Some(hit) = wall else {
                self.pos += delta;
                return;
            };
            self.pos = Arena::contact_point(self.pos, delta, hit);
            self.vel = reflect(self.vel, hit.normal);
            left *= 1.0 - hit.t;
            if matches!(self.state, ShellState::Launched | ShellState::Flying) {
                self.bounces += 1;
                self.touched.clear();
                world.events.push(Event::Bounced {
                    shell: index,
                    pos: self.pos,
                    speed: self.vel.length(),
                });
            }
        }
    }

    fn first_target(&self, delta: Vec2, targets: &[Target]) -> Option<(usize, Hit)> {
        targets
            .iter()
            .enumerate()
            .filter(|(i, t)| t.alive() && !self.touched.contains(i))
            .filter_map(|(i, t)| {
                let hit = sweep_circle(self.pos, delta, t.pos, t.radius + tune::RADIUS)?;
                Some((i, hit))
            })
            .min_by(|a, b| a.1.t.total_cmp(&b.1.t))
    }

    /// Damages a target; true if it shattered.
    fn strike(&self, target: usize, world: &mut World) -> bool {
        let damage = if self.overdrive {
            SUPERCHARGE_DAMAGE
        } else {
            BASE_DAMAGE
        };
        let victim = &mut world.targets[target];
        let pos = victim.pos;
        let shattered = victim.damage(damage);
        world.events.push(if shattered {
            Event::TargetDown { target, pos }
        } else {
            Event::TargetHit { target, pos }
        });
        shattered
    }

    /// Recall: straight at the player's current position, over walls, cutting through
    /// everything on the way.
    fn home(&mut self, dt: f32, world: &mut World) {
        let ramp = (self.state_secs / RECALL_RAMP_SECS).min(1.0);
        let speed =
            tune::RECALL_START_SPEED + (world.recall_end_speed - tune::RECALL_START_SPEED) * ramp;
        let offset = world.player_pos - self.pos;
        let distance = offset.length();
        let dir = offset.normalize_or_zero();
        let arrived = distance - speed * dt <= player::RADIUS + tune::RADIUS
            || self.state_secs > RECALL_FAILSAFE_SECS;
        let next = if arrived {
            world.player_pos
        } else {
            self.pos + dir * speed * dt
        };

        for target in 0..world.targets.len() {
            let t = &world.targets[target];
            // Test in the target's frame so a moving target cannot slip between steps.
            let touched = t.alive()
                && !self.touched.contains(&target)
                && segment_touches_circle(
                    self.pos - t.prev_pos,
                    next - t.pos,
                    Vec2::ZERO,
                    t.radius + tune::RADIUS,
                );
            if touched {
                self.touched.push(target);
                self.strike(target, world);
            }
        }

        self.pos = next;
        self.vel = dir * speed;
        if arrived {
            self.overdrive = false;
            self.enter(ShellState::Caught);
        }
    }

    /// No ammo is ever lost: anything outside the floor is put back at rest.
    fn keep_in_bounds(&mut self, index: usize, world: &mut World) {
        let inside = self.pos.is_finite()
            && crate::collision::point_in_polygon(self.pos, &world.arena.boundary);
        if !inside {
            self.pos = world.arena.recover(self.pos, tune::RADIUS);
            self.prev_pos = self.pos;
            self.vel = Vec2::ZERO;
            self.enter(ShellState::Sitting);
            world.events.push(Event::Recovered { shell: index });
        }
    }
}
