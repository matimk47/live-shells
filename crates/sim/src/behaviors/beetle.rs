//! The Kiln Beetle: it marks where the skater is heading, tips its pot there, and the pot goes
//! off a moment later unless it is broken first.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::behaviors::enemies::{closing, navigate};
use crate::content::{Look, Tag};
use crate::entity::{Behavior, Body, Damage, Effects, Ink, Mark, Poise, Senses, Tags, steer};
use crate::game::{Attack, Event};
use crate::registry::Reader;
use crate::world::Impact;

/// How far ahead of a moving skater the pot is aimed, in seconds of travel.
const LEAD_SECS: f32 = 0.25;
/// It only throws at a skater this close that it can see.
const THROW_RANGE: f32 = 14.0;
/// It does not walk any closer than this.
const STANDOFF: f32 = 5.0;
const POT_RADIUS: f32 = 0.45;
const POT_FORCE: f32 = 10.0;
const POT_GLAZE: [u8; 3] = [0xC9, 0x71, 0x3D];

#[derive(Debug, Clone, Copy)]
enum Chore {
    Walk { wait: f32 },
    Tip { left: f32, spot: Vec2 },
}

#[derive(Debug)]
pub struct KilnBeetle {
    speed: f32,
    tip: f32,
    fuse: f32,
    blast_radius: f32,
    blast_damage: f32,
    cooldown: f32,
    chore: Chore,
    /// Time until the pot it set down is gone and it has another.
    out: f32,
}

impl KilnBeetle {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let cooldown = params.positive("cooldown_secs");
        Box::new(Self {
            speed: params.positive("speed"),
            tip: params.positive("tip_secs"),
            fuse: params.positive("fuse_secs"),
            blast_radius: params.positive("blast_radius"),
            blast_damage: params.positive("blast_damage"),
            cooldown,
            chore: Chore::Walk {
                wait: cooldown * 0.5,
            },
            out: 0.0,
        })
    }

    fn pot(&self, owner: u32, spot: Vec2) -> (Body, Box<dyn Behavior>) {
        let mut body = Body::new("kiln_pot", spot, POT_RADIUS);
        body.tags = Tags::of(&[Tag::Breakable]);
        // It can be shot, but stands in nothing's way.
        body.airborne = true;
        body.look = Look::Pot;
        body.color = Some(POT_GLAZE);
        let mind = KilnPot {
            owner,
            fuse: self.fuse,
            left: self.fuse,
            radius: self.blast_radius,
            damage: self.blast_damage,
        };
        (body, Box::new(mind))
    }

    /// Back to walking, with the whole wait before the next pot.
    fn give_up(&mut self) {
        if matches!(self.chore, Chore::Tip { .. }) {
            self.chore = Chore::Walk {
                wait: self.cooldown,
            };
        }
    }
}

impl Behavior for KilnBeetle {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        self.out = (self.out - senses.attack_dt).max(0.0);
        let towards = senses.player_pos - body.pos;
        let distance = towards.length();
        let radial = towards.normalize_or(body.facing);
        match self.chore {
            Chore::Walk { wait } => {
                let wish = if distance > STANDOFF {
                    navigate(body, senses, radial, self.speed)
                } else {
                    Vec2::ZERO
                };
                steer(body, wish, 5.0, senses.dt);
                body.facing = radial;
                let wait = wait - senses.attack_dt * senses.tempo;
                if wait > 0.0
                    || self.out > 0.0
                    || distance > THROW_RANGE
                    || !senses.arena.line_clear(body.pos, senses.player_pos)
                {
                    self.chore = Chore::Walk { wait };
                    return;
                }
                // Where the skater is heading, if a pot can stand there.
                let ahead = senses.player_pos + senses.player_vel * LEAD_SECS;
                let open = |p: Vec2| {
                    senses.arena.is_free(p, POT_RADIUS)
                        && senses.drops.iter().all(|&(c, r)| c.distance(p) > r)
                };
                let spot = if open(ahead) {
                    ahead
                } else {
                    senses.player_pos
                };
                body.facing = (spot - body.pos).normalize_or(radial);
                fx.events.push(Event::Committed {
                    uid: body.uid,
                    pos: body.pos,
                });
                self.chore = Chore::Tip {
                    left: self.tip,
                    spot,
                };
            }
            Chore::Tip { left, spot } => {
                steer(body, Vec2::ZERO, 8.0, senses.dt);
                let left = left - senses.attack_dt;
                if left > 0.0 {
                    self.chore = Chore::Tip { left, spot };
                    return;
                }
                fx.spawns.push(self.pot(body.uid, spot));
                fx.events.push(Event::Attacked {
                    uid: body.uid,
                    pos: spot,
                    attack: Attack::Toss,
                });
                self.out = self.fuse;
                self.chore = Chore::Walk {
                    wait: self.cooldown,
                };
            }
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.give_up();
    }

    /// A blow while it is tipping keeps the pot on its back.
    fn wounded(&mut self, _body: &mut Body, _damage: &Damage, _fx: &mut Effects) {
        self.give_up();
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        let Chore::Tip { left, spot } = self.chore else {
            return;
        };
        // The full reach from the start.
        out.push(Mark::Ring {
            center: spot,
            radius: self.blast_radius,
            ink: Ink::Warning,
        });
        out.push(Mark::Brackets {
            at: body.pos + body.facing * (body.radius + 0.3),
            dir: body.facing,
            gap: closing(1.0 - left / self.tip, 0.9, 0.22),
        });
    }

    fn poise(&self) -> Poise {
        Poise {
            drawn: match self.chore {
                Chore::Tip { left, .. } => 1.0 - left / self.tip,
                Chore::Walk { .. } => 0.0,
            },
            set_down: self.out > 0.0,
        }
    }
}

/// A planted pot. It goes off when its time is up; broken first, or with its beetle dead, it
/// does nothing.
#[derive(Debug)]
struct KilnPot {
    owner: u32,
    fuse: f32,
    left: f32,
    radius: f32,
    damage: f32,
}

impl Behavior for KilnPot {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        if !senses.others.iter().any(|o| o.uid == self.owner) {
            body.dead = true;
            return;
        }
        self.left -= senses.attack_dt;
        if self.left <= 0.0 {
            body.dead = true;
            fx.impacts.push(Impact {
                pos: body.pos,
                radius: self.radius,
                force: POT_FORCE,
                damage: self.damage,
                tags: Tags::default(),
                fuse: 0.0,
                warn: false,
                hurts_player: true,
            });
        }
    }

    fn on_room_cleared(&mut self, body: &mut Body) {
        body.dead = true;
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        out.push(Mark::Ring {
            center: body.pos,
            radius: self.radius,
            ink: Ink::Warning,
        });
        // The inner ring closes on the pot as its time runs out.
        let time = (self.left / self.fuse).clamp(0.0, 1.0);
        out.push(Mark::Arc {
            center: body.pos,
            radius: POT_RADIUS + (self.radius - POT_RADIUS) * time,
            from: 0.0,
            sweep: TAU,
            arrow: false,
            bright: true,
        });
    }
}
