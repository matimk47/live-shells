//! The Bankshot Heron: it sights one bank off a flat wall, shows both legs, and fires down
//! them. With no route it moves to another perch, or prowls round the skater if there is none.
//! Kept from a bank for long enough, it sights straight at them with the same warning.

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
/// It gives up on a walk to a perch after this, and on prowling sooner, to look again.
const WALK_SECS: f32 = 3.0;
const PROWL_SECS: f32 = 0.7;
/// How far from the skater it prowls.
const PROWL_RANGE: f32 = 7.5;
/// After this long without a bank it settles for a straight shot.
const PATIENCE_SECS: f32 = 2.5;

#[derive(Debug, Clone, Copy)]
enum Stalk {
    /// Standing: the opening after a shot.
    Wait {
        left: f32,
    },
    Aim {
        left: f32,
        route: Route,
    },
    /// Sighting straight at the skater, for want of a bank.
    Level {
        left: f32,
        dir: Vec2,
    },
    /// Off to another perch.
    Walk {
        to: Vec2,
        left: f32,
    },
    /// Circling the skater, or closing in on them, until something opens up.
    Prowl {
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
    /// How long it has gone without a shot to line up.
    idle: f32,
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
            idle: 0.0,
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

    /// The way to the skater, if a straight shot would reach them and they can see the bird.
    fn level(senses: &Senses, blockers: &[Blocker], body: &Body) -> Option<Vec2> {
        let target = senses.player_pos;
        let dir = (target - body.pos).try_normalize()?;
        let muzzle = body.pos + dir * (body.radius + MUZZLE_GAP);
        let ahead = target - muzzle;
        (bank::seen(target, body.pos)
            && ahead.dot(dir) > 0.5
            && trace::meet(senses.arena, blockers.iter().copied(), muzzle, ahead, false).is_none())
        .then_some(dir)
    }

    /// Somewhere it can bank from, near by and behind cover by preference. Failing that it
    /// prowls.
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
            None => Stalk::Prowl { left: PROWL_SECS },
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
        self.idle += senses.attack_dt;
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
                } else if self.idle > PATIENCE_SECS
                    && let Some(dir) = Self::level(senses, &blockers, body)
                {
                    Stalk::Level {
                        left: self.telegraph,
                        dir,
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
                            self.idle = -self.cooldown;
                            Stalk::Wait {
                                left: self.cooldown,
                            }
                        } else {
                            Stalk::Aim { left, route }
                        }
                    }
                }
            }
            Stalk::Level { left: was, dir } => {
                steer(body, Vec2::ZERO, 8.0, senses.dt);
                let left = was - senses.attack_dt;
                let found = if left > HOLD_SECS {
                    Self::level(senses, &blockers, body)
                } else {
                    Some(dir)
                };
                match found {
                    None => self.move_on(body, senses),
                    Some(dir) => {
                        body.facing = dir;
                        let muzzle = body.pos + dir * (body.radius + MUZZLE_GAP);
                        let end =
                            trace::lane_end(senses.arena, blockers.iter().copied(), muzzle, dir);
                        self.legs = (end, None);
                        if was > HOLD_SECS && left <= HOLD_SECS {
                            fx.events.push(Event::Committed {
                                uid: body.uid,
                                pos: muzzle,
                            });
                        }
                        if left <= 0.0 {
                            fx.shots.push(Shot::with_kind(
                                muzzle,
                                dir * self.shot_speed,
                                ShotKind::Dart,
                            ));
                            fx.events.push(Event::Attacked {
                                uid: body.uid,
                                pos: muzzle,
                                attack: Attack::Bank,
                            });
                            self.idle = -self.cooldown;
                            Stalk::Wait {
                                left: self.cooldown,
                            }
                        } else {
                            Stalk::Level { left, dir }
                        }
                    }
                }
            }
            Stalk::Walk { to, left } => {
                let left = left - senses.dt;
                let gap = to - body.pos;
                if left <= 0.0 || gap.length() < 0.4 {
                    Stalk::Wait { left: 0.0 }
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
            Stalk::Prowl { left } => {
                let range = body.pos.distance(senses.player_pos);
                let clear = senses.arena.line_clear(body.pos, senses.player_pos);
                let way = if clear {
                    // Round the skater, always the same way for one bird, holding its distance.
                    let round = if body.uid.is_multiple_of(2) {
                        1.0
                    } else {
                        -1.0
                    };
                    let inward = ((range - PROWL_RANGE) / 3.0).clamp(-1.0, 1.0);
                    towards * inward + towards.perp() * round * (1.0 - inward.abs() * 0.7)
                } else {
                    towards
                };
                let wish = navigate(body, senses, way.normalize_or(towards), self.speed);
                steer(body, wish, 8.0, senses.dt);
                body.facing = towards;
                let left = left - senses.dt;
                if left <= 0.0 {
                    Stalk::Wait { left: 0.0 }
                } else {
                    Stalk::Prowl { left }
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
        let (left, dir, bank) = match self.stalk {
            Stalk::Aim { left, route } => (left, route.dir, Some(route)),
            Stalk::Level { left, dir } => (left, dir, None),
            _ => return,
        };
        let muzzle = body.pos + dir * (body.radius + MUZZLE_GAP);
        let locked = left <= HOLD_SECS;
        let (first, second) = self.legs;
        out.push(Mark::Lane {
            a: bank.map_or(muzzle, |r| r.muzzle),
            b: first,
            locked,
        });
        if let (Some(end), Some(route)) = (second, bank) {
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
            at: muzzle,
            dir,
            gap: closing(shut, 0.9, 0.22),
        });
    }

    fn poise(&self) -> Poise {
        Poise {
            drawn: if matches!(self.stalk, Stalk::Aim { .. } | Stalk::Level { .. }) {
                1.0
            } else {
                0.0
            },
            ..Poise::default()
        }
    }
}
