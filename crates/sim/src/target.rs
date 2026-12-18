//! Dummy targets for Phase 1. Phase 2 replaces them with tagged entities and enemies.

use glam::Vec2;

const RESPAWN_SECS: f32 = 3.0;
const SWAY_RATE: f32 = 0.9;

#[derive(Debug, Clone)]
pub struct Target {
    pub home: Vec2,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub radius: f32,
    pub health: f32,
    pub max_health: f32,
    /// Peak displacement of a slow back-and-forth drift; zero for a static target.
    pub sway: Vec2,
    /// Seconds until a shattered target returns; zero while standing.
    pub down_secs: f32,
}

impl Target {
    pub fn new(home: Vec2, radius: f32, health: f32, sway: Vec2) -> Self {
        Self {
            home,
            pos: home,
            prev_pos: home,
            radius,
            health,
            max_health: health,
            sway,
            down_secs: 0.0,
        }
    }

    pub fn alive(&self) -> bool {
        self.down_secs <= 0.0
    }

    /// Returns true if this blow shattered the target.
    pub fn damage(&mut self, amount: f32) -> bool {
        if !self.alive() {
            return false;
        }
        self.health -= amount;
        let shattered = self.health <= 0.0;
        if shattered {
            self.down_secs = RESPAWN_SECS;
        }
        shattered
    }

    pub fn step(&mut self, time: f32, dt: f32) {
        self.prev_pos = self.pos;
        self.pos = self.home + self.sway * (time * SWAY_RATE).sin();
        if !self.alive() {
            self.down_secs -= dt;
            if self.alive() {
                self.health = self.max_health;
            }
        }
    }
}
