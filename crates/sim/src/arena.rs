//! A clearing's static geometry and movement against it.

use glam::Vec2;

use crate::collision::{Hit, closest_on_segment, point_in_polygon, sweep_capsule, sweep_circle};
use crate::content::{Obstacle, ShapeDefinition};

/// Half the thickness of free-standing wall obstacles.
pub const WALL_HALF_THICKNESS: f32 = 0.3;

/// Gap left after a contact so the next sweep does not start inside the surface.
const SKIN: f32 = 1e-3;

#[derive(Debug, Clone, Default)]
pub struct Arena {
    pub boundary: Vec<Vec2>,
    pub pillars: Vec<(Vec2, f32)>,
    pub walls: Vec<[Vec2; 2]>,
}

impl Arena {
    pub fn from_shape(shape: &ShapeDefinition) -> Self {
        let mut arena = Self {
            boundary: shape.boundary.iter().copied().map(Vec2::from).collect(),
            ..Self::default()
        };
        for obstacle in &shape.obstacles {
            match obstacle {
                Obstacle::Pillar { center, radius } => {
                    arena.pillars.push((Vec2::from(*center), *radius));
                }
                Obstacle::Wall { points } => {
                    for pair in points.windows(2) {
                        arena.walls.push([Vec2::from(pair[0]), Vec2::from(pair[1])]);
                    }
                }
            }
        }
        arena
    }

    /// The outline's edges.
    pub fn edges(&self) -> impl Iterator<Item = [Vec2; 2]> + '_ {
        let n = self.boundary.len();
        (0..n).map(move |i| [self.boundary[i], self.boundary[(i + 1) % n]])
    }

    /// Corners of the outline's bounding box.
    fn bounds(&self) -> (Vec2, Vec2) {
        self.boundary
            .iter()
            .copied()
            .map(|p| (p, p))
            .reduce(|(min, max), (p, _)| (min.min(p), max.max(p)))
            .unwrap_or_default()
    }

    /// Centre of the outline's bounding box.
    pub fn center(&self) -> Vec2 {
        let (min, max) = self.bounds();
        (min + max) / 2.0
    }

    /// First contact of a circle of `radius` moving from `from` by `delta`.
    pub fn sweep(&self, from: Vec2, delta: Vec2, radius: f32) -> Option<Hit> {
        let edges = self
            .edges()
            .filter_map(|[a, b]| sweep_capsule(from, delta, a, b, radius));
        let walls = self
            .walls
            .iter()
            .filter_map(|&[a, b]| sweep_capsule(from, delta, a, b, radius + WALL_HALF_THICKNESS));
        let pillars = self
            .pillars
            .iter()
            .filter_map(|&(c, r)| sweep_circle(from, delta, c, radius + r));
        edges
            .chain(walls)
            .chain(pillars)
            .fold(None, |best, hit| Hit::earliest(best, Some(hit)))
    }

    /// Moves a circle, sliding along anything it touches. Also removes the blocked part of
    /// `velocity`.
    pub fn slide(&self, mut pos: Vec2, velocity: &mut Vec2, dt: f32, radius: f32) -> Vec2 {
        let mut delta = *velocity * dt;
        for _ in 0..4 {
            let Some(hit) = self.sweep(pos, delta, radius) else {
                return pos + delta;
            };
            let next = Self::contact_point(pos, delta, hit);
            pos = self.hold_to_floor(pos, next, radius);
            delta *= 1.0 - hit.t;
            delta -= hit.normal * delta.dot(hit.normal).min(0.0);
            *velocity -= hit.normal * velocity.dot(hit.normal).min(0.0);
        }
        pos
    }

    /// Position just off a surface after touching it `hit.t` of the way along `delta`.
    pub fn contact_point(from: Vec2, delta: Vec2, hit: Hit) -> Vec2 {
        from + delta * hit.t + hit.normal * SKIN
    }

    /// `next`, unless that would take a circle off the open floor it is on at `from`. Easing
    /// off one wall of a very sharp corner can otherwise step into the other, a little
    /// further every time.
    pub fn hold_to_floor(&self, from: Vec2, next: Vec2, radius: f32) -> Vec2 {
        if self.is_free(next, radius) || !self.is_free(from, radius) {
            next
        } else {
            from
        }
    }

    /// Whether a circle lies wholly in open floor.
    pub fn is_free(&self, pos: Vec2, radius: f32) -> bool {
        let slack = radius - SKIN * 2.0;
        point_in_polygon(pos, &self.boundary)
            && self
                .edges()
                .all(|[a, b]| closest_on_segment(pos, a, b).distance(pos) >= slack)
            && self.walls.iter().all(|&[a, b]| {
                closest_on_segment(pos, a, b).distance(pos) >= slack + WALL_HALF_THICKNESS
            })
            && self
                .pillars
                .iter()
                .all(|&(c, r)| c.distance(pos) >= slack + r)
    }

    /// The nearest open spot to `pos`, searched outwards in rings. Used as a failsafe so a
    /// shell or body is never lost or trapped.
    pub fn recover(&self, pos: Vec2, radius: f32) -> Vec2 {
        // Starting inside the bounding box keeps even a wildly wrong position within reach.
        let (min, max) = self.bounds();
        let start = if pos.is_finite() {
            pos.clamp(min, max)
        } else {
            self.center()
        };
        if self.is_free(start, radius) {
            return start;
        }
        const RING_STEP: f32 = 0.1;
        const SPOKES: u32 = 48;
        (1..800)
            .flat_map(|ring| {
                (0..SPOKES).map(move |spoke| {
                    let angle = spoke as f32 / SPOKES as f32 * std::f32::consts::TAU;
                    start + Vec2::from_angle(angle) * (ring as f32 * RING_STEP)
                })
            })
            .find(|&candidate| self.is_free(candidate, radius))
            .unwrap_or_else(|| self.center())
    }

    /// Whether nothing solid lies between two points.
    pub fn line_clear(&self, from: Vec2, to: Vec2) -> bool {
        self.sweep(from, to - from, 0.0).is_none()
    }
}
