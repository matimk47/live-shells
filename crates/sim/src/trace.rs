//! What a hostile shot meets along a leg. Shot stepping and every warning lane use this one
//! rule, so a lane can never promise something the shot will not do.

use glam::Vec2;

use crate::arena::Arena;
use crate::collision::{Hit, sweep_capsule, sweep_circle};
use crate::content::{Tag, WallKind};
use crate::entity::{Body, Seen};
use crate::tuning::world::SHOT_RADIUS;

/// Speed a mirror wall adds to what it turns back.
const MIRROR_WALL_GAIN: f32 = 1.15;
/// Longer than any room.
const REACH: f32 = 60.0;

/// The part of a body a shot cares about.
#[derive(Debug, Clone, Copy)]
pub struct Blocker {
    pub pos: Vec2,
    pub radius: f32,
    pub ends: Option<[Vec2; 2]>,
    pub reflector: bool,
    /// Can be hurt, so its mirroring does not save it from a shot turned against it.
    pub breakable: bool,
    /// Stands on the floor and is solid: absorbs shots.
    pub stops: bool,
    pub foe: bool,
}

impl Blocker {
    fn sweep(&self, from: Vec2, delta: Vec2) -> Option<Hit> {
        let reach = self.radius + SHOT_RADIUS;
        match self.ends {
            Some([a, b]) => sweep_capsule(from, delta, a, b, reach),
            None => sweep_circle(from, delta, self.pos, reach),
        }
    }
}

impl From<&Body> for Blocker {
    fn from(body: &Body) -> Self {
        Self {
            pos: body.pos,
            radius: body.radius,
            ends: body.ends(),
            reflector: body.tags.has(Tag::Reflector),
            breakable: body.tags.has(Tag::Breakable),
            stops: body.solid() && !body.airborne,
            foe: body.foe,
        }
    }
}

impl From<&Seen> for Blocker {
    fn from(seen: &Seen) -> Self {
        Self {
            pos: seen.pos,
            radius: seen.radius,
            ends: seen.ends,
            reflector: seen.tags.has(Tag::Reflector),
            breakable: seen.tags.has(Tag::Breakable),
            stops: !seen.floor && !seen.airborne,
            foe: seen.foe,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Meet {
    /// Turned back, keeping `gain` times its speed.
    Reflect { hit: Hit, gain: f32 },
    /// Absorbed, by a `wall` or by something standing on the floor.
    Stop { hit: Hit, wall: bool },
}

impl Meet {
    pub fn hit(&self) -> Hit {
        match self {
            Self::Reflect { hit, .. } | Self::Stop { hit, .. } => *hit,
        }
    }
}

/// The first thing a shot moving from `from` by `delta` meets. A friendly shot flies on into
/// foes, which it damages.
pub fn meet(
    arena: &Arena,
    blockers: impl Iterator<Item = Blocker>,
    from: Vec2,
    delta: Vec2,
    friendly: bool,
) -> Option<Meet> {
    let wall = arena
        .sweep_projectile(from, delta, SHOT_RADIUS)
        .map(|(hit, seg)| {
            if seg.is_some_and(|w| w.kind == WallKind::Mirror) {
                Meet::Reflect {
                    hit,
                    gain: MIRROR_WALL_GAIN,
                }
            } else {
                Meet::Stop { hit, wall: true }
            }
        });
    blockers
        .filter_map(|b| {
            // A turned shot bites a mirrored foe before its mirror can turn it away.
            let bites = friendly && b.foe && b.breakable;
            if b.reflector && !bites {
                Some(Meet::Reflect {
                    hit: b.sweep(from, delta)?,
                    gain: 1.0,
                })
            } else if b.stops && !(friendly && b.foe) {
                Some(Meet::Stop {
                    hit: b.sweep(from, delta)?,
                    wall: false,
                })
            } else {
                None
            }
        })
        .chain(wall)
        .min_by(|a, b| a.hit().t.total_cmp(&b.hit().t))
}

/// Where a hostile shot fired from `from` along `dir` ends its first leg.
pub fn lane_end(
    arena: &Arena,
    blockers: impl Iterator<Item = Blocker>,
    from: Vec2,
    dir: Vec2,
) -> Vec2 {
    let delta = dir * REACH;
    match meet(arena, blockers, from, delta, false) {
        Some(found) => Arena::contact_point(from, delta, found.hit()),
        None => from + delta,
    }
}
