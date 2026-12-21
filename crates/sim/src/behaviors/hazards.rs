//! Hazards that act on their own. Crystals, boulders and mirrors need none of this: their
//! tags say everything.

use glam::Vec2;

use crate::content::Tag;
use crate::entity::{Behavior, Body, Damage, Effects, Ink, Mark, Senses, Tags};
use crate::registry::Reader;
use crate::shell::ShellState;
use crate::tuning::{player, shell, world as tune};
use crate::world::Impact;

/// Warning time before a geyser blows.
const VENT_WARNING_SECS: f32 = 0.7;

#[derive(Debug)]
pub struct Inert;

impl Inert {
    pub fn make(_params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self)
    }
}

impl Behavior for Inert {}

/// A drop: loose things fall, the skater is held off and shells are put back on the rim.
#[derive(Debug)]
pub struct Chasm {
    cushion: f32,
    near: bool,
}

impl Chasm {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            cushion: params.positive("cushion"),
            near: false,
        })
    }
}

impl Behavior for Chasm {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        for other in senses.others {
            if other.uid != body.uid
                && !other.airborne
                && other.tags.has(Tag::Movable)
                && other.pos.distance(body.pos) < body.radius - other.radius * 0.2
            {
                fx.falls.push(other.uid);
            }
        }
        fx.cushions.push((body.pos, body.radius, self.cushion));
        if senses.hazards_hurt
            && senses.player_pos.distance(body.pos) <= body.radius + player::RADIUS * 0.5
        {
            fx.player_hits.push(body.pos);
        }
        self.near =
            senses.player_pos.distance(body.pos) < body.radius + self.cushion + player::RADIUS;
        let rim = body.radius + shell::RADIUS + 0.15;
        for (index, resting) in senses.shells.iter().enumerate() {
            let offset = resting.pos - body.pos;
            if resting.state == ShellState::Sitting && offset.length() < body.radius + shell::RADIUS
            {
                // A resting shell coasts speed / 6 metres before stopping.
                let speed = (rim - offset.length()) * 6.0;
                fx.nudges
                    .push((index, offset.normalize_or(Vec2::Y) * speed));
            }
        }
    }

    /// A lane the skater fits through, so a drop can never seal off a corner.
    fn clearance(&self) -> f32 {
        player::RADIUS * 2.0 + 0.2
    }

    fn drop_radius(&self, body: &Body) -> Option<f32> {
        Some(body.radius)
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if self.near {
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius + self.cushion,
                ink: Ink::Cushion,
            });
        }
    }
}

/// Puffs on a steady beat.
#[derive(Debug)]
pub struct Vent {
    period: f32,
    puff: f32,
    boost: f32,
    stun: f32,
    clock: f32,
    disabled: bool,
    /// Shells already charged by this puff.
    boosted: Vec<usize>,
}

impl Vent {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let period = params.positive("period_secs");
        Box::new(Self {
            period,
            // There must be a lull, which is when the shells it has charged are forgotten.
            puff: params.within("puff_secs", 0.05, (period - 0.1).max(0.05)),
            boost: params.positive("shell_boost"),
            stun: params.positive("stun_secs"),
            clock: 0.0,
            disabled: false,
            boosted: Vec::new(),
        })
    }

    fn time_to_puff(&self) -> f32 {
        self.period - self.puff - self.clock % self.period
    }
}

impl Behavior for Vent {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        if self.disabled {
            return;
        }
        self.clock += senses.dt;
        if self.time_to_puff() > 0.0 {
            self.boosted.clear();
            return;
        }
        if senses.hazards_hurt
            && senses.player_pos.distance(body.pos) <= body.radius + player::RADIUS * 0.5
        {
            fx.player_hits.push(body.pos);
        }
        for (index, passing) in senses.shells.iter().enumerate() {
            let moving = matches!(
                passing.state,
                ShellState::Launched | ShellState::Flying | ShellState::Recalling
            );
            if moving
                && !self.boosted.contains(&index)
                && passing.pos.distance(body.pos) <= body.radius + shell::RADIUS
            {
                self.boosted.push(index);
                fx.boosts.push((index, self.boost));
            }
        }
        for other in senses.others {
            if other.foe && other.pos.distance(body.pos) <= body.radius + other.radius * 0.5 {
                fx.stuns.push((other.uid, self.stun));
            }
        }
    }

    fn on_room_cleared(&mut self, _body: &mut Body) {
        self.disabled = true;
        self.boosted.clear();
    }

    fn stirs_shells(&self) -> bool {
        !self.disabled
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if self.disabled {
            return;
        }
        let wait = self.time_to_puff();
        let mut ring = |scale: f32, ink| {
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius * scale,
                ink,
            });
        };
        if wait <= 0.0 {
            let rise = (-wait / self.puff).clamp(0.0, 1.0);
            ring(1.0, Ink::Puff);
            ring(0.3 + 0.7 * rise, Ink::Puff);
        } else if wait <= VENT_WARNING_SECS {
            ring(1.0 - wait / VENT_WARNING_SECS * 0.7, Ink::Warning);
        }
    }
}

/// Cutting the knot drops a slab a set distance along the trap's facing.
#[derive(Debug)]
pub struct RopeTrap {
    reach: f32,
    slab_radius: f32,
    fall: f32,
    damage: f32,
    disabled: bool,
}

impl RopeTrap {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            reach: params.positive("reach"),
            slab_radius: params.positive("slab_radius"),
            fall: params.positive("fall_secs"),
            damage: params.positive("damage"),
            disabled: false,
        })
    }
}

impl Behavior for RopeTrap {
    fn died(&mut self, body: &Body, _damage: &Damage, fx: &mut Effects) {
        if self.disabled {
            return;
        }
        fx.impacts.push(Impact {
            pos: body.pos + body.facing * self.reach,
            radius: self.slab_radius,
            force: tune::SLAB_FORCE,
            damage: self.damage,
            tags: Tags::of(&[Tag::Heavy]),
            fuse: self.fall,
            warn: true,
            hurts_player: false,
        });
    }

    fn on_room_cleared(&mut self, _body: &mut Body) {
        self.disabled = true;
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if self.disabled {
            return;
        }
        let drop = body.pos + body.facing * self.reach;
        out.push(Mark::Line {
            a: body.pos,
            b: drop,
            ink: Ink::Rope,
        });
        out.push(Mark::Ring {
            center: drop,
            radius: self.slab_radius,
            ink: Ink::Rope,
        });
    }
}
