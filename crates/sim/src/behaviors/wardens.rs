//! The three Sanctum Wardens: Bastion Crab, Twin Pendulums and Prism Weaver.
//! Tuned as genuine escalating multi-phase boss encounters with dense sliceable patterns.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::behaviors::enemies::navigate;
use crate::content::Tag;
use crate::entity::{Behavior, Body, Cause, Damage, Effects, Ink, Mark, Senses, steer};
use crate::registry::Reader;
use crate::tuning::combat;
use crate::world::{Shot, ShotKind};

/// **The Bastion Crab**: aggressively stalks while rotating armor plates around its hull.
/// Light shots hitting a plate arc glance off; bank shots, rear recalls, blasts, and
/// heavy impacts slip through the gaps. Below 50% HP it enrages with faster plates & double rings.
#[derive(Debug)]
pub struct BastionCrab {
    plates: u32,
    turn_rate: f32,
    plate_angle: f32,
    phase: f32,
    burst_wait: f32,
    burst_telegraph: Option<f32>,
    volley_count: u32,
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
            burst_wait: 1.4,
            burst_telegraph: None,
            volley_count: 0,
        })
    }

    fn half_plate(&self) -> f32 {
        // Leave generous open windows between plates (~34% covered vs ~66% open).
        TAU / self.plates as f32 * 0.17
    }

    fn arc_guarded(&self, dir: Vec2) -> bool {
        let angle = dir.y.atan2(dir.x);
        let step = TAU / self.plates as f32;
        let half_plate = self.half_plate();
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
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let enraged = body.health <= body.max_health * 0.5;
        let spin_mult = if enraged { 1.55 } else { 1.0 };
        self.plate_angle =
            (self.plate_angle + self.turn_rate * spin_mult * senses.dt).rem_euclid(TAU);
        body.shield_plates = Some((self.plates, self.plate_angle, self.half_plate()));
        self.phase += senses.dt * if enraged { 0.9 } else { 0.65 };

        let to_player = senses.player_pos - body.pos;
        let perp = to_player.normalize_or(Vec2::X).perp() * (self.phase.sin() * 0.55);
        let goal_dir = (to_player.normalize_or_zero() + perp).normalize_or(Vec2::Y);
        let move_speed = if enraged { 5.7 } else { 4.8 };
        let desired = if to_player.length() > body.radius + 1.1 {
            navigate(body, senses, goal_dir, move_speed)
        } else {
            perp * 3.0
        };
        steer(body, desired, 6.2, senses.dt);
        body.facing = Vec2::from_angle(self.plate_angle);

        if let Some(left) = self.burst_telegraph {
            let next = left - senses.dt;
            if next <= 0.0 {
                let count = if enraged { 16 } else { 12 };
                let speed = if enraged { 11.4 } else { 10.2 };
                let stagger = (self.volley_count as f32) * (TAU / count as f32 * 0.5);
                for i in 0..count {
                    let a = self.plate_angle + stagger + i as f32 / count as f32 * TAU;
                    let dir = Vec2::from_angle(a);
                    let muzzle = body.pos + dir * (body.radius + 0.42);
                    fx.shots
                        .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Bastion));
                }
                if enraged {
                    // Bonus aimed shock trio straight at the skater during Phase 2!
                    let aim = to_player.normalize_or(Vec2::Y);
                    for deg in [-14.0_f32, 0.0, 14.0] {
                        let d = Vec2::from_angle(deg.to_radians()).rotate(aim);
                        let m = body.pos + d * (body.radius + 0.45);
                        fx.shots
                            .push(Shot::with_kind(m, d * 12.6, ShotKind::Bastion));
                    }
                }
                self.volley_count = self.volley_count.wrapping_add(1);
                self.burst_telegraph = None;
                self.burst_wait = if enraged { 1.35 } else { 2.05 };
            } else {
                self.burst_telegraph = Some(next);
            }
        } else {
            self.burst_wait -= senses.dt * senses.tempo;
            if self.burst_wait <= 0.0 {
                self.burst_telegraph = Some(if enraged { 0.68 } else { 0.85 });
            }
        }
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
        // Shield plates are rendered as solid 3D rotating armor slabs via `body.shield_plates`.
        if self.burst_telegraph.is_some() {
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius + 1.35,
                ink: Ink::Telegraph,
            });
        }
    }
}

/// **The Twin Pendulums**: a linked pair of aggressive hovering jade bells. Down both within
/// `revive_secs` to finish the encounter; otherwise the fallen twin reforms while the survivor
/// speeds up its chime barrages.
#[derive(Debug)]
pub struct TwinPendulum {
    revive_secs: f32,
    orbit_speed: f32,
    home: Option<Vec2>,
    phase: f32,
    burst_wait: f32,
    burst_telegraph: Option<f32>,
    spin: f32,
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
            burst_wait: 1.15,
            burst_telegraph: None,
            spin: 0.0,
        })
    }
}

impl Behavior for TwinPendulum {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        body.respawn_secs = self.revive_secs;
        let home = *self.home.get_or_insert(body.pos);
        let sign = if body.uid.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let twin_alive = senses
            .others
            .iter()
            .any(|o| o.uid != body.uid && o.kind == body.kind);
        let rage = !twin_alive;

        self.phase += senses.dt * self.orbit_speed * if rage { 1.35 } else { 1.0 } * sign;
        self.spin += senses.dt * 1.15 * sign;
        let drift_home = home.lerp(senses.player_pos, 0.22);
        let goal = drift_home + Vec2::new(self.phase.sin() * 5.8, (self.phase * 0.5).cos() * 3.8);
        steer(
            body,
            (goal - body.pos).clamp_length_max(if rage { 5.8 } else { 4.8 }),
            5.8,
            senses.dt,
        );
        body.facing = (senses.player_pos - body.pos).normalize_or(body.facing);

        if let Some(left) = self.burst_telegraph {
            let next = left - senses.dt;
            if next <= 0.0 {
                let count = if rage { 10 } else { 8 };
                let speed = if rage { 10.6 } else { 9.5 };
                for i in 0..count {
                    let a = self.spin + i as f32 / count as f32 * TAU;
                    let dir = Vec2::from_angle(a);
                    let muzzle = body.pos + dir * (body.radius + 0.35);
                    fx.shots
                        .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Chime));
                }
                self.burst_telegraph = None;
                self.burst_wait = if rage { 1.25 } else { 1.95 };
            } else {
                self.burst_telegraph = Some(next);
            }
        } else {
            self.burst_wait -= senses.dt * senses.tempo;
            if self.burst_wait <= 0.0 {
                self.burst_telegraph = Some(if rage { 0.65 } else { 0.85 });
            }
        }
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        out.push(Mark::Ring {
            center: body.pos,
            radius: body.radius + 0.5,
            ink: Ink::Field,
        });
        if let Some(left) = self.burst_telegraph {
            let grow = 1.0 + (1.0 - left / 0.85).clamp(0.0, 1.0) * 1.1;
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius * grow,
                ink: Ink::Telegraph,
            });
        }
    }
}

/// **The Prism Weaver**: hovering crystalline diamond firing dense prismatic fans (7-bolt
/// Phase 1, 9-bolt Phase 2 + defensive prism ring bursts) while strafing swiftly.
#[derive(Debug)]
pub struct PrismWeaver {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    wait: f32,
    aiming: Option<f32>,
    aim_dir: Vec2,
    drift_phase: f32,
    ring_wait: f32,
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
            wait: cooldown * 0.45,
            aiming: None,
            aim_dir: Vec2::Y,
            drift_phase: 0.0,
            ring_wait: 2.2,
        })
    }
}

impl Behavior for PrismWeaver {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let enraged = body.health <= body.max_health * 0.5;
        self.drift_phase += senses.dt * if enraged { 1.05 } else { 0.78 };
        let to_player = senses.player_pos - body.pos;
        let dist = to_player.length().max(0.01);
        let radial = to_player / dist;
        let strafe = radial.perp() * self.drift_phase.sin().signum();
        let pull = ((dist - 11.0) / 4.0).clamp(-1.0, 1.0);
        let goal_dir = (strafe * 0.85 + radial * pull).normalize_or(strafe);
        let desired = navigate(body, senses, goal_dir, if enraged { 5.8 } else { 5.0 });
        steer(body, desired, 6.4, senses.dt);

        if enraged {
            self.ring_wait -= senses.dt * senses.tempo;
            if self.ring_wait <= 0.0 {
                for i in 0..8 {
                    let a = self.drift_phase + i as f32 / 8.0 * TAU;
                    let d = Vec2::from_angle(a);
                    fx.shots.push(Shot::with_kind(
                        body.pos + d * (body.radius + 0.35),
                        d * (self.shot_speed * 0.82),
                        ShotKind::Prism,
                    ));
                }
                self.ring_wait = 2.15;
            }
        }

        if self.aiming.is_none() {
            body.facing = radial;
            self.wait -= senses.dt * senses.tempo;
            if self.wait <= 0.0 {
                self.aim_dir = radial;
                self.aiming = Some(self.telegraph);
            }
            return;
        }
        let left = self.aiming.unwrap_or(0.0) - senses.dt;
        if left > 0.25 {
            self.aim_dir = radial;
            body.facing = radial;
        }
        if left <= 0.0 {
            let spread: &[f32] = if enraged {
                &[-52.0, -39.0, -26.0, -13.0, 0.0, 13.0, 26.0, 39.0, 52.0]
            } else {
                &[-42.0, -28.0, -14.0, 0.0, 14.0, 28.0, 42.0]
            };
            let speed = if enraged {
                self.shot_speed * 1.08
            } else {
                self.shot_speed
            };
            for &deg in spread {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(self.aim_dir);
                let muzzle = body.pos + dir * (body.radius + 0.35);
                fx.shots
                    .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Prism));
            }
            self.aiming = None;
            self.wait = if enraged {
                self.cooldown * 0.78
            } else {
                self.cooldown
            };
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
            let enraged = body.health <= body.max_health * 0.5;
            let spread: &[f32] = if enraged {
                &[-52.0, -26.0, 0.0, 26.0, 52.0]
            } else {
                &[-42.0, -21.0, 0.0, 21.0, 42.0]
            };
            for &deg in spread {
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
