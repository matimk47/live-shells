//! Hover-skate movement and the light dash.

use glam::Vec2;

use crate::arena::Arena;
use crate::tuning::player as tune;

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
    pub cooldown_left: f32,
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
            cooldown_left: 0.0,
            dash_dir: Vec2::NEG_Y,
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
        self.dash_left = tune::DASH_SECS;
        self.cooldown_left = tune::DASH_COOLDOWN_SECS;
        true
    }

    pub fn step(&mut self, dt: f32, move_dir: Vec2, arena: &Arena) {
        self.prev_pos = self.pos;
        self.cooldown_left = (self.cooldown_left - dt).max(0.0);
        let wish = move_dir.clamp_length_max(1.0);
        let dashing = self.dash_left > 0.0;
        if dashing {
            self.dash_left -= dt;
            self.vel = self.dash_dir * tune::DASH_SPEED;
        } else if let Some(heading) = wish.try_normalize() {
            // Turning must not add speed: only momentum from a kick may exceed the maximum.
            let limit = tune::MAX_SPEED.max(self.vel.length() - tune::ACCEL * dt);
            let along = approach(
                self.vel.dot(heading),
                wish.length() * tune::MAX_SPEED,
                tune::ACCEL * dt,
            );
            let across = self.vel - heading * self.vel.dot(heading);
            let grip = tune::ACCEL * CARVE_GRIP * dt;
            let across = across.normalize_or_zero() * (across.length() - grip).max(0.0);
            self.vel = (heading * along + across).clamp_length_max(limit);
        } else {
            let brake = tune::MAX_SPEED / tune::STOP_SECS * dt;
            self.vel = self.vel.normalize_or_zero() * (self.vel.length() - brake).max(0.0);
        }
        self.pos = arena.slide(self.pos, &mut self.vel, dt, tune::RADIUS);
        if dashing && self.dash_left <= 0.0 {
            // Without this the dash's speed carries on and more than doubles its length.
            self.vel = self.vel.clamp_length_max(tune::MAX_SPEED);
        }
    }
}
