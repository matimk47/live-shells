//! Hover-skate movement and the light dash.

use glam::Vec2;

use crate::arena::Arena;
use crate::tuning::player as tune;

/// Share of acceleration used to bleed sideways speed; below 1 the skater drifts and carves.
const CARVE_GRIP: f32 = 0.6;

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

    /// Starts a dash if off cooldown, towards `move_dir` or else the aim.
    pub fn try_dash(&mut self, move_dir: Vec2) -> bool {
        if self.cooldown_left > 0.0 {
            return false;
        }
        self.dash_dir = move_dir.try_normalize().unwrap_or(self.aim);
        self.dash_left = tune::DASH_SECS;
        self.cooldown_left = tune::DASH_COOLDOWN_SECS;
        true
    }

    pub fn step(&mut self, dt: f32, move_dir: Vec2, arena: &Arena) {
        self.prev_pos = self.pos;
        self.cooldown_left = (self.cooldown_left - dt).max(0.0);
        let wish = move_dir.clamp_length_max(1.0);
        if self.dash_left > 0.0 {
            self.dash_left -= dt;
            self.vel = self.dash_dir * tune::DASH_SPEED;
        } else if let Some(heading) = wish.try_normalize() {
            let along = approach(
                self.vel.dot(heading),
                wish.length() * tune::MAX_SPEED,
                tune::ACCEL * dt,
            );
            let across = self.vel - heading * self.vel.dot(heading);
            let grip = tune::ACCEL * CARVE_GRIP * dt;
            self.vel =
                heading * along + across.normalize_or_zero() * (across.length() - grip).max(0.0);
        } else {
            let brake = tune::MAX_SPEED / tune::STOP_SECS * dt;
            self.vel = self.vel.normalize_or_zero() * (self.vel.length() - brake).max(0.0);
        }
        self.pos = arena.slide(self.pos, &mut self.vel, dt, tune::RADIUS);
    }
}
