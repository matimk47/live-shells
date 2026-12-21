//! The Bankshot Heron: it sights one bank off a flat wall, shows both legs, and fires down
//! them. With no route it moves to another perch, and it never takes a direct shot.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::bank::{self, MUZZLE_GAP, Route};
use crate::behaviors::enemies::{closing, navigate};
use crate::entity::{Behavior, Body, Effects, Mark, Poise, Senses, steer};
use crate::game::{Attack, Event};
use crate::registry::Reader;
use crate::trace::{self, Blocker};
use crate::tuning::combat;
use crate::world::{Shot, ShotKind};

/// The end of the windup, in which the angle is held.
const HOLD_SECS: f32 = 0.4;
/// It does not shoot from further off than this.
const FARTHEST: f32 = 18.0;
/// Where it looks for a new perch: round itself, then round the skater.
const OWN_RINGS: [f32; 3] = [3.0, 5.5, 8.5];
const SKATER_RINGS: [f32; 3] = [5.0, 8.0, 11.0];
const PERCH_SPOKES: u32 = 12;
/// How far it likes to be from the skater.
const PERCH_RANGE: f32 = 11.0;
/// Pause before looking again when nowhere will do.
const RETRY_SECS: f32 = 0.5;
/// It gives up on a walk to a perch after this, and on closing in sooner, to look again.
const WALK_SECS: f32 = 3.0;
const APPROACH_SECS: f32 = 1.0;
/// Closing in stops here.
const CLOSE_ENOUGH: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
enum Stalk {
    /// Standing: the opening after a shot, or a pause before looking again.
    Wait {
        left: f32,
    },
    Aim {
        left: f32,
        route: Route,
    },
    /// Off to another perch.
    Walk {
        to: Vec2,
        left: f32,
    },
}

#[derive(Debug)]
pub struct Heron {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    speed: f32,
    stalk: Stalk,
    /// Where each leg shown ends. The second is missing while something is in the first.
    legs: (Vec2, Option<Vec2>),
}

impl Heron {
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
        Box::new(Self {
            telegraph,
            shot_speed,
            cooldown: params.positive("cooldown_secs"),
            speed: params.positive("walk_speed"),
            stalk: Stalk::Wait { left: 1.2 },
            legs: (Vec2::ZERO, None),
        })
    }

    /// A route from `from` to the skater with its bank in view.
    fn route(
        senses: &Senses,
        blockers: &[Blocker],
        from: Vec2,
        radius: f32,
        only: Option<usize>,
    ) -> Option<Route> {
        let target = senses.player_pos;
        (from.distance(target) <= FARTHEST)
            .then(|| bank::find(senses.arena, blockers, from, radius, target, only))
            .flatten()
            .filter(|r| r.in_view(target))
    }

    /// Somewhere it can bank from, near by and behind cover by preference. Failing that it
    /// closes in on the skater.
    fn move_on(&self, body: &Body, senses: &Senses) -> Stalk {
        let others: Vec<Blocker> = senses
            .others
            .iter()
            .filter(|o| o.uid != body.uid)
            .map(Blocker::from)
            .collect();
        let round = |centre: Vec2, rings: [f32; 3]| {
            rings.into_iter().flat_map(move |ring| {
                (0..PERCH_SPOKES).map(move |i| {
                    centre + Vec2::from_angle(i as f32 / PERCH_SPOKES as f32 * TAU) * ring
                })
            })
        };
        let best = round(body.pos, OWN_RINGS)
            .chain(round(senses.player_pos, SKATER_RINGS))
            .filter(|&p| {
                senses.arena.is_free(p, body.radius + 0.2)
                    && senses
                        .drops
                        .iter()
                        .all(|&(c, r)| c.distance(p) > r + body.radius + 0.6)
                    && Self::route(senses, &others, p, body.radius, None).is_some()
            })
            .map(|p| {
                // A straight walk, being exposed and standing at a poor range all count against.
                let walled = senses
                    .arena
                    .sweep(body.pos, p - body.pos, body.radius * 0.8)
                    .is_some();
                let exposed = senses.arena.line_clear(p, senses.player_pos);
                let range = (p.distance(senses.player_pos) - PERCH_RANGE).abs() * 0.5;
                let cost = p.distance(body.pos)
                    + if walled { 8.0 } else { 0.0 }
                    + if exposed { 6.0 } else { 0.0 }
                    + range;
                (p, cost)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((to, _)) => Stalk::Walk {
                to,
                left: WALK_SECS,
            },
            None if body.pos.distance(senses.player_pos) > CLOSE_ENOUGH => Stalk::Walk {
                to: senses.player_pos,
                left: APPROACH_SECS,
            },
            None => Stalk::Wait { left: RETRY_SECS },
        }
    }

    /// The legs a shot fired now would really fly.
    fn trace(&mut self, senses: &Senses, blockers: &[Blocker], muzzle: Vec2, route: &mut Route) {
        self.legs = match bank::trace_legs(senses.arena, blockers, muzzle, route.dir) {
            Some((strike, end)) => {
                route.strike = strike;
                (strike, Some(end))
            }
            None => (
                trace::lane_end(senses.arena, blockers.iter().copied(), muzzle, route.dir),
                None,
            ),
        };
        route.muzzle = muzzle;
    }
}

impl Behavior for Heron {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let blockers: Vec<Blocker> = senses.others.iter().map(Blocker::from).collect();
        let towards = (senses.player_pos - body.pos).normalize_or(body.facing);
        self.stalk = match self.stalk {
            Stalk::Wait { left } => {
                steer(body, Vec2::ZERO, 8.0, senses.dt);
                body.facing = towards;
                let left = left - senses.attack_dt;
                if left > 0.0 {
                    Stalk::Wait { left }
                } else if let Some(mut route) =
                    Self::route(senses, &blockers, body.pos, body.radius, None)
                {
                    self.trace(senses, &blockers, route.muzzle, &mut route);
                    body.facing = route.dir;
                    Stalk::Aim {
                        left: self.telegraph,
                        route,
                    }
                } else {
                    self.move_on(body, senses)
                }
            }
            Stalk::Aim {
                left: was,
                mut route,
            } => {
                steer(body, Vec2::ZERO, 8.0, senses.dt);
                let left = was - senses.attack_dt;
                // While adjusting it follows the skater along the same wall.
                let found = if left > HOLD_SECS {
                    Self::route(
                        senses,
                        &blockers,
                        body.pos,
                        body.radius,
                        Some(route.surface),
                    )
                } else {
                    Some(route)
                };
                match found {
                    None => self.move_on(body, senses),
                    Some(found) => {
                        route = found;
                        body.facing = route.dir;
                        let muzzle = body.pos + route.dir * (body.radius + MUZZLE_GAP);
                        self.trace(senses, &blockers, muzzle, &mut route);
                        if was > HOLD_SECS && left <= HOLD_SECS {
                            fx.events.push(Event::Committed {
                                uid: body.uid,
                                pos: muzzle,
                            });
                        }
                        if left <= 0.0 {
                            let mut shot = Shot::with_kind(
                                muzzle,
                                route.dir * self.shot_speed,
                                ShotKind::Dart,
                            );
                            shot.bank = Some(route.strike);
                            fx.shots.push(shot);
                            fx.events.push(Event::Attacked {
                                uid: body.uid,
                                pos: muzzle,
                                attack: Attack::Bank,
                            });
                            Stalk::Wait {
                                left: self.cooldown,
                            }
                        } else {
                            Stalk::Aim { left, route }
                        }
                    }
                }
            }
            Stalk::Walk { to, left } => {
                let left = left - senses.dt;
                let gap = to - body.pos;
                if left <= 0.0 || gap.length() < 0.4 {
                    Stalk::Wait { left: 0.0 }
                } else if to == senses.player_pos && gap.length() < CLOSE_ENOUGH {
                    Stalk::Wait { left: RETRY_SECS }
                } else {
                    let wish = navigate(body, senses, gap.normalize_or(towards), self.speed);
                    let wish = if senses.arena.sweep(body.pos, gap, body.radius).is_none() {
                        gap.normalize_or(towards) * self.speed
                    } else {
                        wish
                    };
                    steer(body, wish, 8.0, senses.dt);
                    body.facing = gap.normalize_or(towards);
                    Stalk::Walk { to, left }
                }
            }
        };
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.stalk = Stalk::Wait {
            left: self.cooldown * 0.5,
        };
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        let Stalk::Aim { left, route } = self.stalk else {
            return;
        };
        let locked = left <= HOLD_SECS;
        let (first, second) = self.legs;
        out.push(Mark::Lane {
            a: route.muzzle,
            b: first,
            locked,
        });
        if let Some(end) = second {
            out.push(Mark::Lane {
                a: first,
                b: end,
                locked,
            });
            // A double chevron between the legs, pointing at the spot it will come off.
            for back in [1.0, 1.55] {
                out.push(Mark::Chevron {
                    at: first + route.normal * back,
                    dir: -route.normal,
                });
            }
        }
        let shut = (self.telegraph - left) / (self.telegraph - HOLD_SECS);
        out.push(Mark::Brackets {
            at: body.pos + route.dir * (body.radius + MUZZLE_GAP),
            dir: route.dir,
            gap: closing(shut, 0.9, 0.22),
        });
    }

    fn poise(&self) -> Poise {
        Poise {
            drawn: if matches!(self.stalk, Stalk::Aim { .. }) {
                1.0
            } else {
                0.0
            },
            ..Poise::default()
        }
    }
}
