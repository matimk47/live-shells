//! The Bastion Crab, the first Sanctum Warden. The others are in `twins` and `weaver`.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::behaviors::enemies::navigate;
use crate::content::Tag;
use crate::entity::{Behavior, Body, Cause, Damage, Effects, Mark, Senses, steer};
use crate::game::{Attack, Event};
use crate::registry::Reader;
use crate::world::{Shot, ShotKind};

/// Seconds the Crab plants its feet for.
const BRACE_SECS: f32 = 1.2;
/// Half the rear arc in which a hit snaps a brace.
const SEAM_HALF: f32 = 25.0 * std::f32::consts::PI / 180.0;
/// Seconds a snapped brace leaves the plates folded.
const FOLD_SECS: f32 = 1.5;
/// Seconds of the turn that moves the seam to a flank, below half health.
const TURN_SECS: f32 = 0.5;
/// The turn that goes with it: a sixth of a revolution.
const TURN_ANGLE: f32 = TAU / 6.0;
/// The plates swing into place over this much of a brace.
const SETTLE_SECS: f32 = 0.25;
/// Angles of the fan a brace ends in, about where the skater stood.
const FAN_DEG: [f32; 3] = [-20.0, 0.0, 20.0];
/// The end of a ring volley's windup, in which its angles no longer turn.
const RING_LOCK_SECS: f32 = 0.25;

#[derive(Debug, Clone, Copy)]
enum Stance {
    /// Stalking, with the next attack `wait` away.
    Roam { wait: f32 },
    /// Winding up a volley all round.
    Ring { left: f32, enraged: bool },
    /// Turning the plates before planting.
    Turn { left: f32, brace: Brace },
    /// Planted, with a seam open at its back.
    Braced { left: f32, brace: Brace },
    /// Snapped out of a brace with every plate folded.
    Folded { left: f32 },
}

/// What a brace was set up to do when it began.
#[derive(Debug, Clone, Copy)]
struct Brace {
    /// The way a plate faces once planted; the seam is straight behind it.
    front: f32,
    /// Where the fan will go.
    aim: f32,
}

/// **The Bastion Crab**: aggressively stalks while rotating armor plates around its hull.
/// Light shots hitting a plate glance off; bank shots, rear recalls, blasts, and heavy
/// impacts slip through the gaps. Every other attack it braces, opening a seam at its back.
#[derive(Debug)]
pub struct BastionCrab {
    plates: u32,
    turn_rate: f32,
    plate_angle: f32,
    phase: f32,
    stance: Stance,
    volley_count: u32,
}

/// The shortest signed turn from `a` to `b`.
fn turn_between(a: f32, b: f32) -> f32 {
    (b - a + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0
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
            stance: Stance::Roam { wait: 1.4 },
            volley_count: 0,
        })
    }

    fn step_angle(&self) -> f32 {
        TAU / self.plates as f32
    }

    /// The turn that leaves one of the plates facing `front`, by the shortest way.
    fn to_front(&self, front: f32) -> f32 {
        let step = self.step_angle();
        (front - self.plate_angle + step / 2.0).rem_euclid(step) - step / 2.0
    }

    /// The same turning forwards only, and far enough to be seen.
    fn to_front_ahead(&self, front: f32) -> f32 {
        let step = self.step_angle();
        let least = TURN_ANGLE / 2.0;
        (front - self.plate_angle - least).rem_euclid(step) + least
    }

    fn half_plate(&self) -> f32 {
        // Leave generous open windows between plates (~34% covered vs ~66% open).
        self.step_angle() * 0.17
    }

    fn arc_guarded(&self, dir: Vec2) -> bool {
        if matches!(self.stance, Stance::Folded { .. }) {
            return false;
        }
        let angle = dir.y.atan2(dir.x);
        (0..self.plates).any(|i| {
            let center = self.plate_angle + i as f32 * self.step_angle();
            turn_between(center, angle).abs() <= self.half_plate()
        })
    }

    /// The angles of the volley all round.
    fn ring(&self, enraged: bool) -> impl Iterator<Item = Vec2> + use<> {
        let count = if enraged { 16 } else { 12 };
        let stagger = self.volley_count as f32 * (TAU / count as f32 * 0.5);
        let base = self.plate_angle + stagger;
        (0..count).map(move |i| Vec2::from_angle(base + i as f32 / count as f32 * TAU))
    }

    /// Starts the next attack: a ring of stones and a brace, turn and turn about.
    fn attack(&mut self, body: &Body, senses: &Senses) -> Stance {
        let enraged = body.health <= body.max_health * 0.5;
        let brace = self.volley_count % 2 == 1;
        if !brace {
            return Stance::Ring {
                left: if enraged { 0.68 } else { 0.85 },
                enraged,
            };
        }
        let aim = (senses.player_pos - body.pos).to_angle();
        // Below half health the front plate is turned aside, taking the seam to a flank.
        let front = aim + if enraged { TURN_ANGLE } else { 0.0 };
        let brace = Brace { front, aim };
        if enraged {
            Stance::Turn {
                left: TURN_SECS,
                brace,
            }
        } else {
            Stance::Braced {
                left: BRACE_SECS,
                brace,
            }
        }
    }

    /// Fires `dirs` from the rim.
    fn volley(body: &Body, speed: f32, dirs: impl Iterator<Item = Vec2>, fx: &mut Effects) {
        for dir in dirs {
            let muzzle = body.pos + dir * (body.radius + 0.42);
            fx.shots
                .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Bastion));
        }
        fx.events.push(Event::Attacked {
            uid: body.uid,
            pos: body.pos,
            attack: Attack::Stones,
        });
    }

    fn fan(aim: f32) -> impl Iterator<Item = Vec2> {
        FAN_DEG
            .iter()
            .map(move |deg| Vec2::from_angle(aim + deg.to_radians()))
    }
}

impl Behavior for BastionCrab {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let enraged = body.health <= body.max_health * 0.5;
        let spin = self.turn_rate * if enraged { 1.55 } else { 1.0 };
        self.phase += senses.dt * if enraged { 0.9 } else { 0.65 };

        let to_player = senses.player_pos - body.pos;
        let perp = to_player.normalize_or(Vec2::X).perp() * (self.phase.sin() * 0.55);
        let goal_dir = (to_player.normalize_or_zero() + perp).normalize_or(Vec2::Y);
        let move_speed = if enraged { 5.7 } else { 4.8 };
        let planted = matches!(
            self.stance,
            Stance::Turn { .. } | Stance::Braced { .. } | Stance::Folded { .. }
        );
        let desired = if planted {
            Vec2::ZERO
        } else if to_player.length() > body.radius + 1.1 {
            navigate(body, senses, goal_dir, move_speed)
        } else {
            perp * 3.0
        };
        steer(body, desired, if planted { 24.0 } else { 6.2 }, senses.dt);

        let turning = self.plate_angle + spin * senses.dt;
        self.stance = match self.stance {
            Stance::Roam { wait } => {
                self.plate_angle = turning;
                let wait = wait - senses.attack_dt * senses.tempo;
                if wait <= 0.0 {
                    let next = self.attack(body, senses);
                    if matches!(next, Stance::Braced { .. }) {
                        fx.events.push(Event::Committed {
                            uid: body.uid,
                            pos: body.pos,
                        });
                    }
                    next
                } else {
                    Stance::Roam { wait }
                }
            }
            Stance::Ring { left, enraged } => {
                let next = left - senses.attack_dt;
                // The spokes stop turning for the last moment.
                if next > RING_LOCK_SECS {
                    self.plate_angle = turning;
                } else if left > RING_LOCK_SECS {
                    fx.events.push(Event::Committed {
                        uid: body.uid,
                        pos: body.pos,
                    });
                }
                if next <= 0.0 {
                    let speed = if enraged { 11.4 } else { 10.2 };
                    Self::volley(body, speed, self.ring(enraged), fx);
                    self.volley_count = self.volley_count.wrapping_add(1);
                    Stance::Roam {
                        wait: if enraged { 1.35 } else { 2.05 },
                    }
                } else {
                    Stance::Ring {
                        left: next,
                        enraged,
                    }
                }
            }
            Stance::Turn { left, brace } => {
                let next = left - senses.attack_dt;
                let gap = self.to_front_ahead(brace.front);
                self.plate_angle += gap * (senses.attack_dt / left.max(senses.attack_dt)).min(1.0);
                if next <= 0.0 {
                    fx.events.push(Event::Committed {
                        uid: body.uid,
                        pos: body.pos,
                    });
                    Stance::Braced {
                        left: BRACE_SECS,
                        brace,
                    }
                } else {
                    Stance::Turn { left: next, brace }
                }
            }
            Stance::Braced { left, brace } => {
                let next = left - senses.attack_dt;
                let settle = (left - (BRACE_SECS - SETTLE_SECS)).max(senses.attack_dt);
                let gap = self.to_front(brace.front);
                self.plate_angle += gap * (senses.attack_dt / settle).min(1.0);
                if next <= 0.0 {
                    let speed = if enraged { 11.4 } else { 10.2 };
                    Self::volley(body, speed, Self::fan(brace.aim), fx);
                    self.volley_count = self.volley_count.wrapping_add(1);
                    Stance::Roam {
                        wait: if enraged { 1.35 } else { 2.05 },
                    }
                } else {
                    Stance::Braced { left: next, brace }
                }
            }
            Stance::Folded { left } => {
                let next = left - senses.attack_dt;
                if next <= 0.0 {
                    Stance::Roam {
                        wait: if enraged { 0.9 } else { 1.4 },
                    }
                } else {
                    Stance::Folded { left: next }
                }
            }
        };
        self.plate_angle = self.plate_angle.rem_euclid(TAU);
        let half = if matches!(self.stance, Stance::Folded { .. }) {
            0.0
        } else {
            self.half_plate()
        };
        body.shield_plates = Some((self.plates, self.plate_angle, half));
        body.facing = Vec2::from_angle(self.plate_angle);
    }

    fn stunned(&mut self, _body: &mut Body) {
        if !matches!(self.stance, Stance::Folded { .. }) {
            self.stance = Stance::Roam { wait: 1.0 };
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

    /// A hit into the seam at its back snaps a brace.
    fn wounded(&mut self, body: &mut Body, damage: &Damage, fx: &mut Effects) {
        let Stance::Braced { brace, .. } = self.stance else {
            return;
        };
        let back = brace.front + TAU / 2.0;
        if damage.side == Vec2::ZERO || turn_between(back, damage.side.to_angle()).abs() > SEAM_HALF
        {
            return;
        }
        self.stance = Stance::Folded { left: FOLD_SECS };
        self.volley_count = self.volley_count.wrapping_add(1);
        body.shield_plates = Some((self.plates, self.plate_angle, 0.0));
        fx.events.push(Event::Smash { pos: body.pos });
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        // Shield plates are rendered as solid 3D rotating armor slabs via `body.shield_plates`.
        let lane = |dir: Vec2, length: f32, locked: bool| {
            let a = body.pos + dir * (body.radius + 0.95);
            Mark::Lane {
                a,
                b: a + dir * length,
                locked,
            }
        };
        match self.stance {
            Stance::Ring { left, enraged } => out.extend(
                self.ring(enraged)
                    .map(|dir| lane(dir, 2.0, left <= RING_LOCK_SECS)),
            ),
            Stance::Turn { brace, .. } => out.push(Mark::Arc {
                center: body.pos,
                radius: body.radius + 1.3,
                from: self.plate_angle,
                sweep: self.to_front_ahead(brace.front),
                arrow: true,
                bright: true,
            }),
            Stance::Braced { left, brace } => {
                out.extend(Self::fan(brace.aim).map(|dir| lane(dir, 3.6, true)));
                out.push(Mark::Arc {
                    center: body.pos,
                    radius: body.radius + 1.45,
                    from: brace.front + TAU / 2.0 - SEAM_HALF,
                    sweep: SEAM_HALF * 2.0,
                    arrow: false,
                    bright: true,
                });
                out.push(Mark::Brackets {
                    at: body.pos,
                    dir: Vec2::from_angle(brace.aim),
                    gap: body.radius + 0.85 + 0.8 * (left / BRACE_SECS),
                });
            }
            Stance::Roam { .. } | Stance::Folded { .. } => {}
        }
    }
}
