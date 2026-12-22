//! A single bank off a flat, ordinary wall, checked leg by leg with the same trace the shot
//! flies by.

use glam::Vec2;

use crate::arena::{Arena, WALL_HALF_THICKNESS};
use crate::collision::reflect;
use crate::content::WallKind;
use crate::trace::{self, Blocker, Meet};
use crate::tuning::world::SHOT_RADIUS;

/// A strike this close to either end of a wall is a corner graze.
const END_MARGIN: f32 = 0.6;
/// The shallowest strike worth taking, as the sine of the angle to the wall.
const MIN_SINE: f32 = 0.34;
/// Neither leg may be shorter than this.
const MIN_LEG: f32 = 2.0;
/// How far past a body's rim its shot starts.
pub const MUZZLE_GAP: f32 = 0.3;
/// Longer than any room.
const REACH: f32 = 60.0;
/// Roughly half of what the camera shows round the skater.
const SEEN: Vec2 = Vec2::new(14.0, 9.0);

#[derive(Debug, Clone, Copy)]
pub struct Route {
    /// Which flat surface it comes off.
    pub surface: usize,
    pub dir: Vec2,
    pub muzzle: Vec2,
    /// Where the shot is when it meets the wall.
    pub strike: Vec2,
    /// Away from the wall, towards the shooter.
    pub normal: Vec2,
}

impl Route {
    /// Whether a skater at `target` can see where this comes off the wall.
    pub fn in_view(&self, target: Vec2) -> bool {
        seen(target, self.strike)
    }
}

/// Whether `point` is on screen for a skater at `target`.
pub fn seen(target: Vec2, point: Vec2) -> bool {
    (point - target).abs().cmple(SEEN).all()
}

/// The flat surfaces a shot can come off: the outline's edges, then free-standing walls that
/// are not mirrors (those turn a shot friendly) or grates (shots pass through). Each with how
/// far off its line a shot touches it.
fn surfaces(arena: &Arena) -> impl Iterator<Item = (usize, [Vec2; 2], f32)> + '_ {
    let edges = arena.boundary.len();
    let outline = arena
        .edges()
        .enumerate()
        .map(|(i, seg)| (i, seg, SHOT_RADIUS));
    let walls = arena
        .active_walls()
        .filter(|(_, w)| matches!(w.kind, WallKind::Stone | WallKind::Cracked))
        .map(move |(i, w)| (edges + i, w.seg, SHOT_RADIUS + WALL_HALF_THICKNESS));
    outline.chain(walls)
}

/// The shortest open route from a body of `radius` at `from` to `target` off one surface, or
/// off `only` that one. Both legs are clear of `blockers`.
pub fn find(
    arena: &Arena,
    blockers: &[Blocker],
    from: Vec2,
    radius: f32,
    target: Vec2,
    only: Option<usize>,
) -> Option<Route> {
    surfaces(arena)
        .filter(|(i, ..)| only.is_none_or(|o| o == *i))
        .filter_map(|(surface, [a, b], offset)| {
            let along = (b - a).try_normalize()?;
            let mut normal = along.perp();
            if (from - a).dot(normal) < 0.0 {
                normal = -normal;
            }
            let near = (from - a).dot(normal) - offset;
            let far = (target - a).dot(normal) - offset;
            if near <= 0.0 || far <= 0.0 {
                return None;
            }
            // Aim at the target's image behind the wall.
            let image = target - normal * (2.0 * far);
            let strike = from.lerp(image, near / (near + far));
            let reach = (strike - a).dot(along);
            if reach < END_MARGIN || reach > a.distance(b) - END_MARGIN {
                return None;
            }
            let dir = (strike - from).try_normalize()?;
            let muzzle = from + dir * (radius + MUZZLE_GAP);
            if -dir.dot(normal) < MIN_SINE
                || near < radius + MUZZLE_GAP - offset
                || muzzle.distance(strike) < MIN_LEG
                || strike.distance(target) < MIN_LEG
            {
                return None;
            }
            let route = Route {
                surface,
                dir,
                muzzle,
                strike,
                normal,
            };
            open(arena, blockers, &route, target).then_some(route)
        })
        .min_by(|a, b| {
            let length = |r: &Route| r.muzzle.distance(r.strike) + r.strike.distance(target);
            length(a).total_cmp(&length(b))
        })
}

/// Whether a shot down this route really gets there: the wall first, then nothing.
fn open(arena: &Arena, blockers: &[Blocker], route: &Route, target: Vec2) -> bool {
    let met = trace::meet(
        arena,
        blockers.iter().copied(),
        route.muzzle,
        route.dir * REACH,
        false,
    );
    let Some(Meet::Stop { hit, wall: true }) = met else {
        return false;
    };
    let contact = Arena::contact_point(route.muzzle, route.dir * REACH, hit);
    contact.distance(route.strike) < 0.15
        && trace::meet(
            arena,
            blockers.iter().copied(),
            contact,
            target - contact,
            false,
        )
        .is_none()
}

/// Where the second leg of a shot fired along `dir` from `muzzle` ends, and where it banks.
/// `None` if it no longer meets a wall first.
pub fn trace_legs(
    arena: &Arena,
    blockers: &[Blocker],
    muzzle: Vec2,
    dir: Vec2,
) -> Option<(Vec2, Vec2)> {
    let delta = dir * REACH;
    let met = trace::meet(arena, blockers.iter().copied(), muzzle, delta, false)?;
    let Meet::Stop { hit, wall: true } = met else {
        return None;
    };
    let strike = Arena::contact_point(muzzle, delta, hit);
    let onward = reflect(dir, hit.normal);
    Some((
        strike,
        trace::lane_end(arena, blockers.iter().copied(), strike, onward),
    ))
}
