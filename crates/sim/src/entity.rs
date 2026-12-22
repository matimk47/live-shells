//! Bodies in a clearing and the contract their behaviours follow.
//!
//! Everything interactive is a [`Body`] with a set of tags. The world reacts to tags, never
//! to what a thing is called, so any shell or hazard works with any other.

use std::fmt::Debug;
use std::sync::Arc;

use glam::Vec2;

use crate::arena::Arena;
use crate::collision::{Hit, segments_distance, sweep_capsule, sweep_circle};
use crate::content::{Blast, Look, Tag, Volley};
use crate::game::Event;
use crate::nav::NavField;
use crate::shell::ShellState;
use crate::world::{Flash, Impact, LaserSeg, Pickup, Shard, Shot};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tags(u8);

impl Tags {
    const ALL: [Tag; 8] = [
        Tag::Bouncy,
        Tag::Conductive,
        Tag::Breakable,
        Tag::Explosive,
        Tag::Movable,
        Tag::Heavy,
        Tag::Magnetic,
        Tag::Reflector,
    ];

    pub fn of(tags: &[Tag]) -> Self {
        Self(tags.iter().fold(0, |bits, &tag| bits | 1 << tag as u8))
    }

    pub fn has(self, tag: Tag) -> bool {
        self.0 & (1 << tag as u8) != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Tag> {
        Self::ALL.into_iter().filter(move |&tag| self.has(tag))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Shell,
    Shard,
    Beam,
    Shock,
    Blast,
    Crush,
    Shot,
}

#[derive(Debug, Clone, Copy)]
pub struct Damage {
    pub amount: f32,
    /// Unit vector from the body towards where the blow landed.
    pub side: Vec2,
    /// Tags of whatever delivered it.
    pub tags: Tags,
    pub cause: Cause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Not something that can be damaged.
    Ignored,
    /// Armour stopped it.
    Deflected,
    Damaged,
    Destroyed,
}

#[derive(Debug, Clone)]
pub struct Body {
    pub uid: u32,
    /// The definition's id.
    pub kind: Arc<str>,
    pub tags: Tags,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    /// Unit vector the body is turned towards.
    pub facing: Vec2,
    pub radius: f32,
    /// Non-zero for a straight panel lying across `facing`.
    pub half_length: f32,
    pub mass: f32,
    pub drag: f32,
    pub health: f32,
    pub max_health: f32,
    pub stun: f32,
    /// Seconds a geyser keeps the body aloft.
    pub lift: f32,
    pub airborne: bool,
    /// Touching it hurts the skater.
    pub contact: bool,
    /// Painted on the floor: blocks nothing and cannot be struck.
    pub floor: bool,
    /// Counts towards clearing the room.
    pub foe: bool,
    pub blast: Option<Blast>,
    /// Bullets it fires in the gunplay style, and the seconds until it next does.
    pub volley: Option<Volley>,
    pub volley_in: f32,
    pub look: Look,
    pub color: Option<[u8; 3]>,
    /// Optional rotating shield plate ring `(count, angle_rad, half_plate_rad)` exposed to views.
    pub shield_plates: Option<(u32, f32, f32)>,
    /// Non-zero if a destroyed body reforms after this long.
    pub respawn_secs: f32,
    /// Seconds left before it reforms.
    pub down: f32,
    pub dead: bool,
    pub(crate) shock_cooldown: f32,
    pub(crate) crush_cooldown: f32,
}

impl Body {
    /// A body with no tags, to be filled in from a definition.
    pub fn new(kind: &str, pos: Vec2, radius: f32) -> Self {
        Self {
            uid: 0,
            kind: kind.into(),
            tags: Tags::default(),
            pos,
            prev_pos: pos,
            vel: Vec2::ZERO,
            facing: Vec2::Y,
            radius,
            half_length: 0.0,
            mass: 1.0,
            drag: 0.0,
            health: 1.0,
            max_health: 1.0,
            stun: 0.0,
            lift: 0.0,
            airborne: false,
            contact: false,
            floor: false,
            foe: false,
            blast: None,
            volley: None,
            volley_in: 0.0,
            look: Look::Sphere,
            color: None,
            shield_plates: None,
            respawn_secs: 0.0,
            down: 0.0,
            dead: false,
            shock_cooldown: 0.0,
            crush_cooldown: 0.0,
        }
    }

    pub fn alive(&self) -> bool {
        !self.dead && self.down <= 0.0
    }

    /// Whether shells and other bodies can run into it.
    pub fn solid(&self) -> bool {
        self.alive() && !self.floor
    }

    /// Whether touching this body can hurt the skater right now.
    pub fn hurts_on_contact(&self) -> bool {
        self.contact && self.stun <= 0.0 && !self.airborne && self.solid()
    }

    /// The two ends of a panel.
    pub fn ends(&self) -> Option<[Vec2; 2]> {
        (self.half_length > 0.0).then(|| {
            let arm = self.facing.perp() * self.half_length;
            [self.pos - arm, self.pos + arm]
        })
    }

    /// First contact with a circle of `radius` moving from `from` by `delta`.
    pub fn sweep(&self, from: Vec2, delta: Vec2, radius: f32) -> Option<Hit> {
        match self.ends() {
            Some([a, b]) => sweep_capsule(from, delta, a, b, self.radius + radius),
            None => sweep_circle(from, delta, self.pos, self.radius + radius),
        }
    }

    /// Whether the segment `a..b` passes within `pad` of the body's surface.
    pub fn touches_segment(&self, a: Vec2, b: Vec2, pad: f32) -> bool {
        let [c, d] = self.ends().unwrap_or([self.pos; 2]);
        segments_distance(a, b, c, d) <= self.radius + pad
    }
}

/// What a behaviour can see of another body.
#[derive(Debug, Clone)]
pub struct Seen {
    pub uid: u32,
    pub kind: Arc<str>,
    pub tags: Tags,
    pub pos: Vec2,
    pub radius: f32,
    /// The two ends, for a panel.
    pub ends: Option<[Vec2; 2]>,
    pub airborne: bool,
    pub floor: bool,
    pub foe: bool,
    pub cue: Option<Cue>,
}

impl Seen {
    /// First contact of a point moving from `from` by `delta`.
    pub fn sweep(&self, from: Vec2, delta: Vec2) -> Option<Hit> {
        match self.ends {
            Some([a, b]) => sweep_capsule(from, delta, a, b, self.radius),
            None => sweep_circle(from, delta, self.pos, self.radius),
        }
    }
}

/// What a behaviour can see of a shell.
#[derive(Debug, Clone, Copy)]
pub struct Peer {
    pub state: ShellState,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    /// Seconds since it was fired.
    pub age: f32,
    /// It holds one end of a wire of its own.
    pub wired: bool,
}

impl Peer {
    /// Out in the arena, not orbiting or being caught.
    pub fn is_out(&self) -> bool {
        !matches!(self.state, ShellState::Idle | ShellState::Caught)
    }
}

pub struct Senses<'a> {
    pub dt: f32,
    /// Clock for enemy attack cycles. Movement and status durations use dt.
    pub attack_dt: f32,
    pub hazards_hurt: bool,
    /// Scales reload timers only, so telegraphs stay as long as they are written.
    pub tempo: f32,
    pub time: f32,
    pub player_pos: Vec2,
    pub player_vel: Vec2,
    pub arena: &'a Arena,
    pub nav: Option<&'a NavField>,
    pub others: &'a [Seen],
    pub shells: &'a [Peer],
    pub passes: &'a [Pass],
    /// Centre and radius of every open drop.
    pub drops: &'a [(Vec2, f32)],
}

/// Changes a behaviour asks the world to make after it has had its turn.
#[derive(Debug, Default)]
pub struct Effects {
    /// World hazards that touch the skater.
    pub player_hits: Vec<Vec2>,
    pub shots: Vec<Shot>,
    pub shards: Vec<Shard>,
    pub impacts: Vec<Impact>,
    pub flashes: Vec<Flash>,
    pub pickups: Vec<Pickup>,
    pub lasers: Vec<LaserSeg>,
    /// Bodies to stun and lift, with how long for.
    pub stuns: Vec<(u32, f32)>,
    /// Bodies that have dropped out of the world.
    pub falls: Vec<u32>,
    /// Shell slot and speed multiplier.
    pub boosts: Vec<(usize, f32)>,
    /// Shell slot and the velocity to give it.
    pub nudges: Vec<(usize, Vec2)>,
    /// Drops the skater is held off from: centre, rim radius and cushion depth.
    pub cushions: Vec<(Vec2, f32, f32)>,
    /// What the behaviour wants heard or posed: commitments and attacks.
    pub events: Vec<Event>,
    /// Bodies to put in the world, each with its behaviour.
    pub spawns: Vec<(Body, Box<dyn Behavior>)>,
}

/// Colour role of a ground marking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Telegraph,
    Warning,
    Wire,
    Rope,
    Field,
    Puff,
    Blast,
    Shimmer,
    Cushion,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    Line {
        a: Vec2,
        b: Vec2,
        ink: Ink,
    },
    Ring {
        center: Vec2,
        radius: f32,
        ink: Ink,
    },
    /// Where a shot will go: broken until release, capped once the aim stops tracking.
    Lane {
        a: Vec2,
        b: Vec2,
        locked: bool,
    },
    /// Two brackets `gap` either side of a muzzle; they close as the windup runs out.
    Brackets {
        at: Vec2,
        dir: Vec2,
        gap: f32,
    },
    /// Where a rush that can still steer is likely to set off.
    Wedge {
        apex: Vec2,
        dir: Vec2,
        half_angle: f32,
        length: f32,
    },
    /// Points the way a beam will sweep.
    Chevron {
        at: Vec2,
        dir: Vec2,
    },
    /// A bar where something in the way stops a beam.
    Stop {
        at: Vec2,
        across: Vec2,
    },
    /// The way a bolt will come back off a mirror: open arcs, as a returned shot wears.
    Return {
        a: Vec2,
        b: Vec2,
    },
    /// Part of a circle from angle `from` through `sweep`: an opening to aim for when
    /// `bright`, or with an arrow head, which way something is about to turn.
    Arc {
        center: Vec2,
        radius: f32,
        from: f32,
        sweep: f32,
        arrow: bool,
        bright: bool,
    },
}

/// What a body tells others of its kind about what they are doing together.
#[derive(Debug, Clone, Copy)]
pub struct Cue {
    pub step: u8,
    pub left: f32,
    pub ends: [Vec2; 2],
}

/// A returning shell's blow, remembered for a moment.
#[derive(Debug, Clone, Copy)]
pub struct Pass {
    pub uid: u32,
    /// Which shell it was.
    pub shell: usize,
    /// Seconds since.
    pub age: f32,
}

/// What the view needs to pose a weapon.
#[derive(Debug, Clone, Copy, Default)]
pub struct Poise {
    /// How far it is drawn, from 0 to 1.
    pub drawn: f32,
    /// What it carries has been set down.
    pub set_down: bool,
}

/// The behaviour named by a definition's `behavior_id`.
pub trait Behavior: Debug + Send + Sync {
    fn step(&mut self, _body: &mut Body, _senses: &Senses, _fx: &mut Effects) {}

    /// Called instead of `step` while stunned.
    fn stunned(&mut self, _body: &mut Body) {}

    /// How much of a blow gets through.
    fn resist(&self, _body: &Body, damage: &Damage) -> f32 {
        damage.amount
    }

    /// A blow got through. Runs before `died`.
    fn wounded(&mut self, _body: &mut Body, _damage: &Damage, _fx: &mut Effects) {}

    fn died(&mut self, _body: &Body, _damage: &Damage, _fx: &mut Effects) {}

    /// Called once when all foes in the clearing are defeated so traps disarm cleanly.
    fn on_room_cleared(&mut self, _body: &mut Body) {}

    fn marks(&self, _body: &Body, _out: &mut Vec<Mark>) {}

    fn cue(&self) -> Option<Cue> {
        None
    }

    fn poise(&self) -> Poise {
        Poise::default()
    }

    /// Extra room to leave between this and any wall when it is placed.
    fn clearance(&self) -> f32 {
        0.0
    }

    /// The radius of the drop this opens in the floor, which walkers steer around.
    fn drop_radius(&self, _body: &Body) -> Option<f32> {
        None
    }

    /// Whether a shell passing over it sets something off, so recall previews light up.
    fn stirs_shells(&self) -> bool {
        false
    }
}

/// Turns a body's velocity towards `desired`, so knocks and pulls wear off gradually.
pub fn steer(body: &mut Body, desired: Vec2, accel: f32, dt: f32) {
    body.vel += (desired - body.vel).clamp_length_max(accel * dt);
}
