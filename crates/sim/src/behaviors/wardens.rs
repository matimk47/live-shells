//! The three Sanctum Wardens: Bastion Crab, Twin Pendulums and Prism Weaver.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::content::Tag;
use crate::entity::{Behavior, Body, Cause, Damage, Effects, Ink, Mark, Senses, steer};
use crate::registry::Reader;
use crate::tuning::combat;
use crate::world::Shot;

/// **The Bastion Crab**: patrols slowly while rotating armor plates around its hull.
/// Light shots hitting a plate arc glance off; bank shots, rear recalls, blasts, and
/// heavy impacts slip through the gaps or shatter its poise.
#[derive(Debug)]
pub struct BastionCrab {
    plates: u32,
    turn_rate: f32,
    plate_angle: f32,
    phase: f32,
}

impl BastionCrab {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let plates = params.within("plates", 2.0, 6.0).round() as u32;
        let turn_rate = params
            .within("plate_turn_deg_per_sec", 5.0, 120.0)
            .to_radians();
        Box::new(Self {
            plates,
            turn_rate,
            plate_angle: 0.0,
            phase: 0.0,
        })
    }

    fn arc_guarded(&self, dir: Vec2) -> bool {
        let angle = dir.y.atan2(dir.x);
        let step = TAU / self.plates as f32;
        let half_plate = step * 0.28;
        for i in 0..self.plates {
            let center = self.plate_angle + i as f32 * step;
            let diff = (angle - center).rem_euclid(TAU);
            let wrapped = if diff > std::f32::consts::PI {
                TAU - diff
            } else {
                diff
            };
            if wrapped <= half_plate {
                return true;
            }
        }
        false
    }
}

impl Behavior for BastionCrab {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        self.plate_angle = (self.plate_angle + self.turn_rate * senses.dt).rem_euclid(TAU);
        self.phase += senses.dt * 0.55;
        let center = senses.arena.center();
        let goal = center + Vec2::new(self.phase.cos() * 4.2, self.phase.sin() * 2.4);
        let desired = (goal - body.pos).clamp_length_max(2.6);
        steer(body, desired, 3.2, senses.dt);
        body.facing = Vec2::from_angle(self.plate_angle);
    }

    fn resist(&self, _body: &Body, damage: &Damage) -> f32 {
        let aimed = matches!(damage.cause, Cause::Shell | Cause::Shard | Cause::Beam);
        if aimed && !damage.tags.has(Tag::Heavy) && self.arc_guarded(damage.side) {
            0.0
        } else {
            damage.amount
        }
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        let step = TAU / self.plates as f32;
        let half_plate = step * 0.28;
        let ring = body.radius + 0.55;
        for i in 0..self.plates {
            let c = self.plate_angle + i as f32 * step;
            let a = body.pos + Vec2::from_angle(c - half_plate) * ring;
            let b = body.pos + Vec2::from_angle(c + half_plate) * ring;
            out.push(Mark::Line {
                a,
                b,
                ink: Ink::Warning,
            });
        }
    }
}

/// **The Twin Pendulums**: a linked pair of hovering jade bells. Down both within
/// `revive_secs` to finish the encounter, otherwise a downed bell reforms.
#[derive(Debug)]
pub struct TwinPendulum {
    revive_secs: f32,
    orbit_speed: f32,
    home: Option<Vec2>,
    phase: f32,
}

impl TwinPendulum {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let revive_secs = params.within("revive_secs", 2.5, 10.0);
        let orbit_speed = params.within("orbit_speed", 0.2, 2.5);
        Box::new(Self {
            revive_secs,
            orbit_speed,
            home: None,
            phase: 0.0,
        })
    }
}

impl Behavior for TwinPendulum {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        body.respawn_secs = self.revive_secs;
        let home = *self.home.get_or_insert(body.pos);
        // Opposite sign from uid parity gives the two bells graceful opposing arcs.
        let sign = if body.uid.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        self.phase += senses.dt * self.orbit_speed * sign;
        let goal = home + Vec2::new(self.phase.sin() * 3.8, (self.phase * 0.5).cos() * 2.2);
        steer(
            body,
            (goal - body.pos).clamp_length_max(3.6),
            5.0,
            senses.dt,
        );
        body.facing = (senses.player_pos - body.pos).normalize_or(body.facing);
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        out.push(Mark::Ring {
            center: body.pos,
            radius: body.radius + 0.5,
            ink: Ink::Field,
        });
    }
}

/// **The Prism Weaver**: hovering crystalline diamond that glides smoothly and fires
/// telegraphed 3-bolt fans while reflecting glancing blows? Its outer prism angles let
/// skilled shots slice cleanly or deflect shots back across the arena.
#[derive(Debug)]
pub struct PrismWeaver {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    wait: f32,
    aiming: Option<f32>,
    aim_dir: Vec2,
    drift_phase: f32,
}

impl PrismWeaver {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let telegraph = params.within(
            "telegraph_secs",
            combat::TELEGRAPH_MIN_SECS,
            combat::TELEGRAPH_MAX_SECS,
        );
        let shot_speed = params.within(
            "shot_speed",
            combat::PROJECTILE_MIN_SPEED,
            combat::PROJECTILE_MAX_SPEED,
        );
        let cooldown = params.positive("cooldown_secs");
        Box::new(Self {
            telegraph,
            shot_speed,
            cooldown,
            wait: cooldown * 0.5,
            aiming: None,
            aim_dir: Vec2::Y,
            drift_phase: 0.0,
        })
    }
}

impl Behavior for PrismWeaver {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        self.drift_phase += senses.dt * 0.65;
        let center = senses.arena.center();
        let goal = center
            + Vec2::new(
                self.drift_phase.sin() * 5.8,
                (self.drift_phase * 2.0).sin() * 1.8 - 2.0,
            );
        steer(
            body,
            (goal - body.pos).clamp_length_max(3.4),
            4.2,
            senses.dt,
        );

        let towards = (senses.player_pos - body.pos).normalize_or(body.facing);
        if self.aiming.is_none() {
            body.facing = towards;
            self.wait -= senses.dt;
            if self.wait <= 0.0 {
                self.aim_dir = towards;
                self.aiming = Some(self.telegraph);
            }
            return;
        }
        let left = self.aiming.unwrap_or(0.0) - senses.dt;
        if left > 0.25 {
            self.aim_dir = towards;
            body.facing = towards;
        }
        if left <= 0.0 {
            for deg in [-22.0_f32, 0.0, 22.0] {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(self.aim_dir);
                let muzzle = body.pos + dir * (body.radius + 0.35);
                fx.shots.push(Shot::new(muzzle, dir * self.shot_speed));
            }
            self.aiming = None;
            self.wait = self.cooldown;
        } else {
            self.aiming = Some(left);
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.aiming = None;
        self.wait = self.wait.max(self.cooldown * 0.5);
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if self.aiming.is_some() {
            for deg in [-22.0_f32, 0.0, 22.0] {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(self.aim_dir);
                let a = body.pos + dir * (body.radius + 0.35);
                let b = a + dir * 24.0;
                out.push(Mark::Line {
                    a,
                    b,
                    ink: Ink::Telegraph,
                });
            }
        }
    }
}
