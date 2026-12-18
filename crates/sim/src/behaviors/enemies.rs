//! The practice dummy and the four enemy archetypes.

use glam::Vec2;

use crate::content::Tag;
use crate::entity::{Behavior, Body, Cause, Damage, Effects, Ink, Mark, Senses, steer};
use crate::registry::Reader;
use crate::tuning::{combat, world as tune};
use crate::world::{Pickup, Shot};

/// How far a turret can see.
const SENTINEL_RANGE: f32 = 22.0;
/// The end of the telegraph, during which the aim no longer follows the skater.
const SENTINEL_LOCK_SECS: f32 = 0.25;
/// Pebble-bots this close count as one herd.
const HERD_RANGE: f32 = 6.0;
const HERD_SPACING: f32 = 1.1;
/// Walkers start to turn away this far outside a drop's rim.
const DROP_BERTH: f32 = 0.8;

/// Bends a walker's chosen velocity round any drop ahead. Only its own legs are steered: a
/// knock still carries it over the edge.
fn around_drops(drops: &[(Vec2, f32)], pos: Vec2, wish: Vec2) -> Vec2 {
    drops.iter().fold(wish, |wish, &(center, radius)| {
        let offset = pos - center;
        let out = offset.normalize_or(Vec2::Y);
        let inwards = -wish.dot(out);
        if offset.length() >= radius + DROP_BERTH || inwards <= 0.0 {
            return wish;
        }
        // Walk round the rim rather than stop dead against it.
        let side = if out.perp().dot(wish) < 0.0 {
            -out.perp()
        } else {
            out.perp()
        };
        (wish + (out + side) * inwards).clamp_length_max(wish.length())
    })
}

/// Stands still or sways, and reforms after being broken.
#[derive(Debug)]
pub struct Dummy {
    pub home: Vec2,
    pub sway: Vec2,
}

impl Behavior for Dummy {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        body.pos = self.home + self.sway * (senses.time * 0.9).sin();
    }
}

/// Draws a line, waits, then sends one slow shot along it.
#[derive(Debug)]
pub struct Sentinel {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    wait: f32,
    /// Time left on the telegraph, while aiming.
    aiming: Option<f32>,
    line: (Vec2, Vec2),
}

impl Sentinel {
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
            line: (Vec2::ZERO, Vec2::ZERO),
        })
    }
}

impl Behavior for Sentinel {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let towards = senses.player_pos - body.pos;
        if self.aiming.is_none() {
            self.wait -= senses.dt;
            if self.wait > 0.0
                || towards.length() > SENTINEL_RANGE
                || !senses.arena.line_clear(body.pos, senses.player_pos)
            {
                return;
            }
            body.facing = towards.normalize_or(body.facing);
        }
        let left = self.aiming.map_or(self.telegraph, |left| left - senses.dt);
        if left > SENTINEL_LOCK_SECS {
            body.facing = towards.normalize_or(body.facing);
        }
        let muzzle = body.pos + body.facing * (body.radius + 0.3);
        let reach = body.facing * 40.0;
        // The line ends where the shot would, so cover can be seen to work.
        let cover = senses
            .others
            .iter()
            .filter(|o| o.uid != body.uid && !o.floor && !o.airborne)
            .filter_map(|o| o.sweep(muzzle, reach));
        let end = senses
            .arena
            .sweep(muzzle, reach, 0.0)
            .into_iter()
            .chain(cover)
            .fold(1.0f32, |end, hit| end.min(hit.t));
        self.line = (muzzle, muzzle + reach * end);
        if left <= 0.0 {
            fx.shots
                .push(Shot::new(muzzle, body.facing * self.shot_speed));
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

    fn marks(&self, _body: &Body, out: &mut Vec<Mark>) {
        if self.aiming.is_some() {
            let (a, b) = self.line;
            out.push(Mark::Line {
                a,
                b,
                ink: Ink::Telegraph,
            });
        }
    }
}

/// Walks at the skater behind a shield that turns slowly.
#[derive(Debug)]
pub struct ShieldCrab {
    speed: f32,
    turn: f32,
    half_arc: f32,
}

impl ShieldCrab {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            speed: params.positive("speed"),
            turn: params.positive("turn_deg_per_sec").to_radians(),
            half_arc: params.within("armor_half_deg", 0.0, 180.0).to_radians(),
        })
    }
}

impl Behavior for ShieldCrab {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let towards = senses.player_pos - body.pos;
        let most = self.turn * senses.dt;
        let turn = body
            .facing
            .angle_to(towards.normalize_or(body.facing))
            .clamp(-most, most);
        body.facing = Vec2::from_angle(turn).rotate(body.facing).normalize();
        let wish = if towards.length() > body.radius + 0.5 {
            body.facing * self.speed
        } else {
            Vec2::ZERO
        };
        let wish = around_drops(senses.drops, body.pos, wish);
        steer(body, wish, 6.0, senses.dt);
    }

    /// Light blows on the front glance off. Heavy things, blasts and crushing get through.
    fn resist(&self, body: &Body, damage: &Damage) -> f32 {
        let aimed = matches!(damage.cause, Cause::Shell | Cause::Shard | Cause::Beam);
        let guarded = body.facing.angle_to(damage.side).abs() <= self.half_arc;
        if aimed && guarded && !damage.tags.has(Tag::Heavy) {
            0.0
        } else {
            damage.amount
        }
    }
}

/// Floats in a slow figure around where it appeared.
#[derive(Debug)]
pub struct BellDrone {
    drift: f32,
    home: Option<Vec2>,
}

impl BellDrone {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            drift: params.positive("drift"),
            home: None,
        })
    }
}

impl Behavior for BellDrone {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let home = *self.home.get_or_insert(body.pos);
        // Each drone keeps its own time.
        let t = senses.time + body.uid as f32 * 2.3;
        let goal = home + Vec2::new((t * 0.5).sin(), (t * 0.8).sin() * 0.6) * self.drift;
        steer(
            body,
            (goal - body.pos).clamp_length_max(2.0),
            4.0,
            senses.dt,
        );
        body.facing = (senses.player_pos - body.pos).normalize_or(body.facing);
    }

    /// Ringing one out cleanly leaves a shimmer behind.
    fn died(&mut self, body: &Body, damage: &Damage, fx: &mut Effects) {
        if matches!(
            damage.cause,
            Cause::Shell | Cause::Shard | Cause::Beam | Cause::Shock
        ) {
            fx.pickups.push(Pickup {
                pos: body.pos,
                left: tune::PICKUP_SECS,
            });
        }
    }
}

/// Shuffles towards the skater in a huddle.
#[derive(Debug)]
pub struct PebbleBot {
    speed: f32,
}

impl PebbleBot {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            speed: params.positive("speed"),
        })
    }
}

impl Behavior for PebbleBot {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let mut middle = Vec2::ZERO;
        let mut herd = 0;
        let mut apart = Vec2::ZERO;
        for other in senses.others.iter().filter(|o| o.uid != body.uid) {
            let offset = body.pos - other.pos;
            let distance = offset.length();
            if other.kind == body.kind && distance < HERD_RANGE {
                middle += other.pos;
                herd += 1;
                apart += offset.normalize_or_zero() * (HERD_SPACING - distance).max(0.0) * 3.0;
            }
        }
        let together = if herd > 0 {
            (middle / herd as f32 - body.pos).normalize_or_zero() * 0.6
        } else {
            Vec2::ZERO
        };
        let chase = (senses.player_pos - body.pos).normalize_or_zero();
        let wish = (chase + together + apart).clamp_length_max(1.0) * self.speed;
        let wish = around_drops(senses.drops, body.pos, wish);
        steer(body, wish, 5.0, senses.dt);
        body.facing = chase;
    }
}
