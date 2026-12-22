//! Hover-skate movement and the light dash.

use glam::Vec2;

use crate::arena::Arena;
use crate::game::Event;
use crate::tuning::{player as tune, world as rules};

/// Share of acceleration used to bleed sideways speed; below 1 the skater drifts and carves.
const CARVE_GRIP: f32 = 0.6;
/// Slower than this counts as standing still, with no drift for a dash to follow.
const MIN_DRIFT: f32 = 1.0;

#[derive(Debug, Clone)]
pub struct Player {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    /// Unit aim direction.
    pub aim: Vec2,
    pub dash_left: f32,
    /// Dashes are rolls: longer, sooner ready, and nothing hurts during one.
    pub rolls: bool,
    pub cooldown_left: f32,
    /// Seconds during which nothing can hurt.
    pub invuln: f32,
    /// Brief protection granted by a close call (no hurt blink).
    pub grace: f32,
    /// Seconds left of a collected shimmer's protection.
    pub shimmer: f32,
    /// Seconds left of a speed pulse.
    pub boost: f32,
    /// Diegetic shield petals (3 max, 0 triggers soft run reset).
    pub petals: u8,
    pub max_petals: u8,
    /// Active while the clearing has no living foes left (grants brisk exploration speed).
    pub cleared_haste: bool,
    dash_dir: Vec2,
}

fn approach(value: f32, goal: f32, step: f32) -> f32 {
    value + (goal - value).clamp(-step, step)
}

impl Player {
    pub fn new(pos: Vec2) -> Self {
        Self {
            pos,
            prev_pos: pos,
            vel: Vec2::ZERO,
            aim: Vec2::NEG_Y,
            dash_left: 0.0,
            rolls: false,
            cooldown_left: 0.0,
            invuln: 0.0,
            grace: 0.0,
            shimmer: 0.0,
            boost: 0.0,
            petals: 3,
            max_petals: 3,
            cleared_haste: false,
            dash_dir: Vec2::NEG_Y,
        }
    }

    pub fn regrow_petal(&mut self) -> bool {
        if self.petals < self.max_petals {
            self.petals += 1;
            true
        } else {
            false
        }
    }

    /// Starts a dash if off cooldown: along the stick, or else along the current drift. From a
    /// standstill there is none, so a catch tap does not throw the skater off its timing.
    pub fn try_dash(&mut self, move_dir: Vec2) -> bool {
        let drift = (self.vel.length() >= MIN_DRIFT).then_some(self.vel);
        let heading = move_dir
            .try_normalize()
            .or_else(|| drift.and_then(Vec2::try_normalize));
        let Some(heading) = heading.filter(|_| self.cooldown_left <= 0.0) else {
            return false;
        };
        self.dash_dir = heading;
        self.dash_left = if self.rolls {
            tune::ROLL_SECS
        } else {
            tune::DASH_SECS
        };
        self.cooldown_left = self.dash_cooldown();
        true
    }

    /// Seconds from one dash to the next.
    pub fn dash_cooldown(&self) -> f32 {
        if self.rolls {
            tune::ROLL_COOLDOWN_SECS
        } else {
            tune::DASH_COOLDOWN_SECS
        }
    }

    pub fn rolling(&self) -> bool {
        self.rolls && self.dash_left > 0.0
    }

    /// Knocks the skater away from `from`, unless still recovering from the last knock.
    pub fn hurt(&mut self, from: Vec2, events: &mut Vec<Event>) {
        if self.rolling() || self.invuln > 0.0 || self.grace > 0.0 {
            return;
        }
        self.invuln = rules::HURT_INVULN_SECS;
        self.vel += (self.pos - from).normalize_or(Vec2::Y) * rules::HURT_KNOCKBACK;
        self.petals = self.petals.saturating_sub(1);
        events.push(Event::PlayerHit { pos: self.pos });
        events.push(Event::PetalLost {
            remaining: self.petals,
        });
        if self.petals == 0 {
            events.push(Event::RunLost);
        }
    }

    /// The hover cushion at a drop: cancels movement towards `center` more the deeper the
    /// skater is into the `cushion` around `rim`, and never lets them past the rim. Returns
    /// the step that eases them back out.
    pub fn hold_off(&mut self, center: Vec2, rim: f32, cushion: f32) -> Vec2 {
        let offset = self.pos - center;
        let distance = offset.length();
        let depth = rim + cushion - distance;
        if depth <= 0.0 {
            return Vec2::ZERO;
        }
        let out = offset.normalize_or(Vec2::Y);
        let inwards = (-self.vel.dot(out)).max(0.0);
        self.vel += out * inwards * (depth / cushion).min(1.0);
        // A dash can outrun the soft push, so the rim itself is solid.
        out * (depth * 0.15).max(rim - distance)
    }

    pub fn step(&mut self, dt: f32, move_dir: Vec2, arena: &Arena) {
        self.prev_pos = self.pos;
        self.cooldown_left = (self.cooldown_left - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        self.grace = (self.grace - dt).max(0.0);
        self.shimmer = (self.shimmer - dt).max(0.0);
        self.boost = (self.boost - dt).max(0.0);
        let surf = arena.surface_at(self.pos, tune::RADIUS);
        let cleared_mult = if self.cleared_haste { 1.35 } else { 1.0 };
        let base_top = if self.boost > 0.0 {
            tune::MAX_SPEED * rules::BOOST_SPEED * cleared_mult
        } else {
            tune::MAX_SPEED * cleared_mult
        };
        let top = base_top * surf.speed_scale;
        let wish = move_dir.clamp_length_max(1.0);
        let dashing = self.dash_left > 0.0;
        if dashing {
            self.dash_left -= dt;
            self.vel = self.dash_dir * tune::DASH_SPEED;
        } else if let Some(heading) = wish.try_normalize() {
            // Turning must not add speed: only momentum from a kick/boost/ice may exceed max.
            let haste_accel = if self.cleared_haste { 1.25 } else { 1.0 };
            let accel = tune::ACCEL * surf.accel_scale * haste_accel;
            let limit = top.max(self.vel.length() - tune::ACCEL * surf.drag_scale * dt);
            let along = approach(self.vel.dot(heading), wish.length() * top, accel * dt);
            let across = self.vel - heading * self.vel.dot(heading);
            let grip = tune::ACCEL * CARVE_GRIP * surf.drag_scale * dt;
            let across = across.normalize_or_zero() * (across.length() - grip).max(0.0);
            self.vel = (heading * along + across).clamp_length_max(limit);
        } else {
            let brake = tune::MAX_SPEED / tune::STOP_SECS * surf.drag_scale * dt;
            self.vel = self.vel.normalize_or_zero() * (self.vel.length() - brake).max(0.0);
        }
        if !dashing && surf.boost_vec != Vec2::ZERO {
            self.vel = (self.vel + surf.boost_vec * dt).clamp_length_max(tune::MAX_SPEED * 1.48);
        }
        self.pos = arena.slide(self.pos, &mut self.vel, dt, tune::RADIUS);
        if dashing && self.dash_left <= 0.0 {
            // Without this the dash's speed carries on and more than doubles its length.
            self.vel = self.vel.clamp_length_max(top);
        }
        // Nothing should ever get here; if something does, the skater must not be lost.
        if !(self.pos.is_finite() && self.vel.is_finite()) {
            self.vel = Vec2::ZERO;
            self.pos = arena.recover(self.prev_pos, tune::RADIUS);
        }
    }
}
