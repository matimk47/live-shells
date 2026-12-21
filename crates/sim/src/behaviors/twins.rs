//! The Twin Pendulums. One rhythm, kept by the elder bell and followed by the other: they burst
//! in turn, and after every second exchange swing to the two ends of a clear lane and hold,
//! where one returning shell through both silences them. Alone, a bell swings to where its
//! partner fell and fires an aimed fan.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::behaviors::enemies::closing;
use crate::entity::{Behavior, Body, Cue, Damage, Effects, Ink, Mark, Seen, Senses, steer};
use crate::game::{Attack, Event};
use crate::registry::Reader;
use crate::trace::{self, Blocker};
use crate::world::{Shot, ShotKind};

const WINDUP_SECS: f32 = 0.85;
/// The end of a windup, in which nothing turns any more.
const LOCK_SECS: f32 = 0.25;
const HOLD_SECS: f32 = 1.2;
const SILENCE_SECS: f32 = 1.0;
/// The exchange a silenced pair loses: a burst and a pause from each.
const EXCHANGE_SECS: f32 = 2.0 * (WINDUP_SECS + 0.55);
/// Strikes on the two bells this close together came from one pass of one shell.
const ONE_PASS_SECS: f32 = 0.6;
const BURST_SHOTS: usize = 8;
const BURST_SPEED: f32 = 9.5;
const FAN_DEG: [f32; 5] = [-30.0, -15.0, 0.0, 15.0, 30.0];
const FAN_SPEED: f32 = 10.6;
/// Half the length of the holding lane, longest first.
const HALF_LANES: [f32; 3] = [4.5, 3.5, 2.8];
/// A lone bell stops this far short of its partner's base, so that the base stays in view.
const BASE_BERTH: f32 = 3.8;
/// How far out a burst's spokes are drawn.
const SPOKE: f32 = 2.4;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Beat {
    /// A windup, then the shot, by the bell of this rank.
    Burst(usize),
    Pause,
    Swing,
    Hold,
    /// Silent, then on to this step of the table.
    Rest(u8),
}

/// Every step of both rhythms, with how long it lasts.
const TABLE: [(Beat, f32); 16] = [
    (Beat::Burst(0), WINDUP_SECS),
    (Beat::Pause, 0.55),
    (Beat::Burst(1), WINDUP_SECS),
    (Beat::Pause, 0.55),
    (Beat::Burst(0), WINDUP_SECS),
    (Beat::Pause, 0.55),
    (Beat::Burst(1), WINDUP_SECS),
    (Beat::Pause, 0.55),
    (Beat::Swing, 1.2),
    (Beat::Hold, HOLD_SECS),
    // The pair starting over.
    (Beat::Rest(0), 1.5),
    // Silenced: the next exchange is lost.
    (Beat::Rest(4), SILENCE_SECS + EXCHANGE_SECS),
    // Alone.
    (Beat::Swing, 1.2),
    (Beat::Burst(0), WINDUP_SECS),
    (Beat::Pause, 0.9),
    (Beat::Rest(12), SILENCE_SECS),
];
const PAIR_STEPS: u8 = 12;
const FIRST_HOLD: u8 = 9;
const START_OVER: u8 = 10;
const SILENCED: u8 = 11;
const ALONE: u8 = 12;
const ALONE_SILENCED: u8 = 15;

fn after(step: u8) -> u8 {
    match TABLE[step as usize].0 {
        Beat::Rest(next) => next,
        _ if step == FIRST_HOLD => 0,
        _ if step == ALONE + 2 => ALONE,
        _ => step + 1,
    }
}

#[derive(Debug)]
pub struct TwinPendulum {
    revive_secs: f32,
    orbit_speed: f32,
    home: Option<Vec2>,
    phase: f32,
    spin: f32,
    step: u8,
    left: f32,
    /// The two ends of the lane being held, the elder's first.
    ends: [Vec2; 2],
    /// The other bell, and where it was last seen.
    partner: Option<(u32, Vec2)>,
    alone: bool,
    /// Downed, and not yet back.
    fallen: bool,
    /// Seconds since the current hold began, kept a moment past it.
    held: Option<f32>,
    /// This hold has already paid out.
    paid: bool,
    /// Which of the pair this is: 0 for the elder.
    rank: usize,
    /// The lanes of an aimed fan.
    fan: [(Vec2, Vec2); 5],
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
            spin: 0.0,
            step: START_OVER,
            left: 1.15,
            ends: [Vec2::ZERO; 2],
            partner: None,
            alone: false,
            fallen: false,
            held: None,
            paid: false,
            rank: 0,
            fan: [(Vec2::ZERO, Vec2::ZERO); 5],
        })
    }

    fn go(&mut self, step: u8) {
        self.step = step;
        self.left = TABLE[step as usize].1;
    }

    /// Two ends of open floor with nothing between them, for the pair to hang at.
    fn lane(body: &Body, mate: Vec2, senses: &Senses) -> Option<[Vec2; 2]> {
        let middles = [(body.pos + mate) / 2.0, senses.arena.center()];
        middles.into_iter().find_map(|middle| {
            HALF_LANES.into_iter().find_map(|half| {
                [0.0_f32, 90.0, 45.0, 135.0].into_iter().find_map(|deg| {
                    let reach = Vec2::from_angle(deg.to_radians()) * half;
                    let (a, b) = (middle - reach, middle + reach);
                    let clear = senses.arena.is_free(a, body.radius)
                        && senses.arena.is_free(b, body.radius)
                        && senses.arena.sweep(a, b - a, body.radius * 0.8).is_none();
                    // Whichever end is nearer is its own.
                    clear.then(|| {
                        if body.pos.distance(a) + mate.distance(b)
                            <= body.pos.distance(b) + mate.distance(a)
                        {
                            [a, b]
                        } else {
                            [b, a]
                        }
                    })
                })
            })
        })
    }

    /// Whether one returning shell has just been through both bells.
    fn struck_through(&self, uid: u32, senses: &Senses) -> bool {
        let (Some(held), Some((mate, _))) = (self.held, self.partner) else {
            return false;
        };
        let fresh = |of: u32| {
            senses
                .passes
                .iter()
                .filter(move |p| p.uid == of && p.age <= held)
        };
        !self.paid
            && fresh(uid).any(|mine| {
                fresh(mate).any(|theirs| {
                    theirs.shell == mine.shell && (theirs.age - mine.age).abs() <= ONE_PASS_SECS
                })
            })
    }

    fn burst(&self) -> impl Iterator<Item = Vec2> + use<> {
        let spin = self.spin;
        (0..BURST_SHOTS).map(move |i| Vec2::from_angle(spin + i as f32 / BURST_SHOTS as f32 * TAU))
    }

    fn aim_fan(&mut self, body: &Body, senses: &Senses) {
        for (lane, deg) in self.fan.iter_mut().zip(FAN_DEG) {
            let dir = Vec2::from_angle(deg.to_radians()).rotate(body.facing);
            let from = body.pos + dir * (body.radius + 0.35);
            let blockers = senses
                .others
                .iter()
                .filter(|o| o.uid != body.uid)
                .map(Blocker::from);
            *lane = (from, trace::lane_end(senses.arena, blockers, from, dir));
        }
    }

    fn fire(&self, body: &Body, fx: &mut Effects) {
        let mut shoot = |dir: Vec2, speed: f32| {
            let muzzle = body.pos + dir * (body.radius + 0.35);
            fx.shots
                .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Chime));
        };
        if self.alone {
            for deg in FAN_DEG {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(body.facing);
                shoot(dir, FAN_SPEED);
            }
        } else {
            for dir in self.burst() {
                shoot(dir, BURST_SPEED);
            }
        }
        fx.events.push(Event::Attacked {
            uid: body.uid,
            pos: body.pos,
            attack: Attack::Chimes,
        });
    }
}

impl Behavior for TwinPendulum {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        body.respawn_secs = self.revive_secs;
        let home = *self.home.get_or_insert(body.pos);
        let kin = |o: &&Seen| o.kind == body.kind;
        let mate = senses
            .others
            .iter()
            .filter(kin)
            .filter(|o| o.uid != body.uid)
            .min_by_key(|o| o.uid);
        let elder = senses
            .others
            .iter()
            .filter(kin)
            .min_by_key(|o| o.uid)
            .filter(|o| o.uid != body.uid);
        self.rank = usize::from(elder.is_some());

        // A shell through both while they hold, even if it felled the other.
        let silenced = self.struck_through(body.uid, senses);
        if silenced {
            self.paid = true;
            if mate.is_none_or(|m| body.uid < m.uid) {
                fx.events.push(Event::Smash { pos: body.pos });
            }
        }

        let alone = mate.is_none();
        if let Some(mate) = mate {
            self.partner = Some((mate.uid, mate.pos));
        }
        if self.fallen {
            self.fallen = false;
            self.alone = alone;
            self.go(if alone { ALONE } else { START_OVER });
        } else if alone != self.alone {
            self.alone = alone;
            // Back from the dead: the pair takes up its rhythm again from the top.
            self.go(if alone { ALONE } else { START_OVER });
        }
        if let Some(cue) = elder.and_then(|e| e.cue)
            && !alone
            && cue.step < PAIR_STEPS
        {
            (self.step, self.left, self.ends) = (cue.step, cue.left, cue.ends);
        }
        if silenced {
            self.go(if alone { ALONE_SILENCED } else { SILENCED });
        }

        let (beat, _) = TABLE[self.step as usize];
        let mine = matches!(beat, Beat::Burst(turn) if alone || turn == self.rank);
        let locked = mine && self.left <= LOCK_SECS;
        let sign = if body.uid.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let pace = if alone { 1.35 } else { 1.0 };
        self.phase += senses.dt * self.orbit_speed * pace * sign;
        if !locked {
            self.spin += senses.dt * 1.15 * sign;
            body.facing = (senses.player_pos - body.pos).normalize_or(body.facing);
        }

        match beat {
            // Off to the lane's end, or to where the other fell.
            Beat::Swing | Beat::Hold => {
                let goal = if alone {
                    let base = self.partner.map_or(home, |(_, at)| at);
                    base + (body.pos - base).normalize_or(Vec2::X) * BASE_BERTH
                } else {
                    self.ends[self.rank]
                };
                let urgency = if beat == Beat::Hold {
                    0.15
                } else {
                    self.left.max(0.15)
                };
                let wish = ((goal - body.pos) / urgency).clamp_length_max(12.0);
                // Hard enough to beat their drag and arrive on time.
                steer(body, wish, 40.0, senses.dt);
            }
            // It hovers to take a shot.
            _ if mine => steer(body, Vec2::ZERO, 8.0, senses.dt),
            _ => {
                let drift = home.lerp(senses.player_pos, 0.22);
                let goal =
                    drift + Vec2::new(self.phase.sin() * 5.8, (self.phase * 0.5).cos() * 3.8);
                let fastest = if alone { 5.8 } else { 4.8 };
                steer(
                    body,
                    (goal - body.pos).clamp_length_max(fastest),
                    5.8,
                    senses.dt,
                );
            }
        }

        if mine && alone {
            self.aim_fan(body, senses);
        }
        let was = self.left;
        self.left -= senses.attack_dt;
        if mine && was > LOCK_SECS && self.left <= LOCK_SECS {
            fx.events.push(Event::Committed {
                uid: body.uid,
                pos: body.pos,
            });
        }
        self.held = match self.held {
            _ if beat == Beat::Hold => Some(self.held.unwrap_or(0.0) + senses.attack_dt),
            // A moment over, so that a blow on the last step still counts.
            Some(held) if held < HOLD_SECS + 0.3 => Some(held + senses.attack_dt),
            _ => {
                self.paid = false;
                None
            }
        };
        if self.left > 0.0 {
            return;
        }
        if mine {
            self.fire(body, fx);
        }
        let mut next = after(self.step);
        match TABLE[next as usize].0 {
            Beat::Swing if !alone => {
                let mate = self.partner.map_or(body.pos, |(_, at)| at);
                match Self::lane(body, mate, senses) {
                    Some(ends) => self.ends = ends,
                    // Nowhere to hang: straight back to bursting.
                    None => next = 0,
                }
            }
            Beat::Hold => self.held = Some(0.0),
            _ => {}
        }
        self.go(next);
    }

    fn died(&mut self, _body: &Body, _damage: &Damage, _fx: &mut Effects) {
        self.fallen = true;
        self.held = None;
    }

    fn cue(&self) -> Option<Cue> {
        Some(Cue {
            step: self.step,
            left: self.left,
            ends: self.ends,
        })
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        out.push(Mark::Ring {
            center: body.pos,
            radius: body.radius + 0.5,
            ink: Ink::Field,
        });
        let (beat, secs) = TABLE[self.step as usize];
        match beat {
            Beat::Burst(turn) if self.alone || turn == self.rank => {
                let locked = self.left <= LOCK_SECS;
                if self.alone {
                    out.extend(self.fan.iter().map(|&(a, b)| Mark::Lane { a, b, locked }));
                } else {
                    out.extend(self.burst().map(|dir| {
                        let a = body.pos + dir * (body.radius + 0.35);
                        Mark::Lane {
                            a,
                            b: a + dir * SPOKE,
                            locked,
                        }
                    }));
                }
                let shut = (secs - self.left) / (secs - LOCK_SECS);
                out.push(Mark::Brackets {
                    at: body.pos + body.facing * (body.radius + 0.35),
                    dir: body.facing,
                    gap: closing(shut, 0.9, 0.22),
                });
            }
            // Each bell opens towards the other: send one shell back through both.
            Beat::Hold if !self.alone => {
                let inward = (self.ends[1 - self.rank] - body.pos).to_angle();
                out.push(Mark::Arc {
                    center: body.pos,
                    // Outside the ground rings and the health arc.
                    radius: body.radius * 1.56 + 0.9,
                    from: inward - 0.55,
                    sweep: 1.1,
                    arrow: false,
                    bright: true,
                });
            }
            _ => {}
        }
    }
}
