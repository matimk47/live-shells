//! Swept point-against-shape tests and reflection.
//!
//! "Swept" means the whole segment travelled in a step is tested, so fast shells cannot
//! tunnel. A circular mover is handled by inflating the obstacle by the mover's radius.

use glam::Vec2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Fraction of the movement completed at first contact, in `0..=1`.
    pub t: f32,
    /// Unit surface normal at the contact, pointing towards the mover.
    pub normal: Vec2,
}

impl Hit {
    pub fn earliest(a: Option<Hit>, b: Option<Hit>) -> Option<Hit> {
        match (a, b) {
            (Some(a), Some(b)) => Some(if b.t < a.t { b } else { a }),
            (a, b) => a.or(b),
        }
    }
}

/// First contact of a point moving `from -> from + delta` with a circle.
///
/// A point already inside only collides while moving deeper, so it can always leave.
pub fn sweep_circle(from: Vec2, delta: Vec2, center: Vec2, radius: f32) -> Option<Hit> {
    let offset = from - center;
    let approach = offset.dot(delta);
    if approach >= 0.0 {
        return None;
    }
    let outside = offset.length_squared() - radius * radius;
    if outside <= 0.0 {
        let normal = offset.normalize_or(-delta.normalize_or_zero());
        return Some(Hit { t: 0.0, normal });
    }
    let speed_sq = delta.length_squared();
    let discriminant = approach * approach - speed_sq * outside;
    if discriminant < 0.0 {
        return None;
    }
    let t = (-approach - discriminant.sqrt()) / speed_sq;
    (t <= 1.0).then(|| Hit {
        t: t.max(0.0),
        normal: (offset + delta * t).normalize_or_zero(),
    })
}

/// First contact of a moving point with the segment `a..b` thickened by `radius`.
pub fn sweep_capsule(from: Vec2, delta: Vec2, a: Vec2, b: Vec2, radius: f32) -> Option<Hit> {
    let to = from + delta;
    let m_min = from.min(to) - Vec2::splat(radius);
    let m_max = from.max(to) + Vec2::splat(radius);
    if m_max.x < a.x.min(b.x)
        || m_min.x > a.x.max(b.x)
        || m_max.y < a.y.min(b.y)
        || m_min.y > a.y.max(b.y)
    {
        return None;
    }
    let ends = Hit::earliest(
        sweep_circle(from, delta, a, radius),
        sweep_circle(from, delta, b, radius),
    );
    let seg = b - a;
    let len = seg.length();
    if len <= f32::EPSILON {
        return ends;
    }
    let along = seg / len;
    let across = along.perp();
    let side = (from - a).dot(across);
    let normal = if side < 0.0 { -across } else { across };
    let closing = -delta.dot(normal);
    if closing <= 0.0 {
        return ends;
    }
    let t = ((side.abs() - radius) / closing).max(0.0);
    let reach = (from + delta * t - a).dot(along);
    let face = (t <= 1.0 && (0.0..=len).contains(&reach)).then_some(Hit { t, normal });
    Hit::earliest(face, ends)
}

pub fn closest_on_segment(point: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let axis = b - a;
    let len_sq = axis.length_squared();
    if len_sq <= f32::EPSILON {
        return a;
    }
    a + axis * ((point - a).dot(axis) / len_sq).clamp(0.0, 1.0)
}

/// Shortest distance between the segments `a..b` and `c..d`; zero if they cross.
pub fn segments_distance(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f32 {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return 0.0;
    }
    let mut best = f32::INFINITY;
    for (p, x, y) in [(a, c, d), (b, c, d), (c, a, b), (d, a, b)] {
        best = best.min(closest_on_segment(p, x, y).distance_squared(p));
    }
    best.sqrt()
}

/// Whether the segment `a..b` passes within `radius` of `center`.
pub fn segment_touches_circle(a: Vec2, b: Vec2, center: Vec2, radius: f32) -> bool {
    closest_on_segment(center, a, b).distance_squared(center) <= radius * radius
}

/// Mirrors `velocity` about a unit surface normal.
pub fn reflect(velocity: Vec2, normal: Vec2) -> Vec2 {
    velocity - 2.0 * velocity.dot(normal) * normal
}

/// Even-odd test; works for concave outlines and either winding.
pub fn point_in_polygon(point: Vec2, polygon: &[Vec2]) -> bool {
    let mut inside = false;
    let Some(&last) = polygon.last() else {
        return false;
    };
    let mut previous = last;
    for &current in polygon {
        if (current.y > point.y) != (previous.y > point.y) {
            let x = current.x
                + (point.y - current.y) / (previous.y - current.y) * (previous.x - current.x);
            if point.x < x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// Ear-clipping triangulation of a simple polygon, as index triples.
pub fn triangulate(polygon: &[Vec2]) -> Vec<[usize; 3]> {
    let area: f32 = (0..polygon.len())
        .map(|i| polygon[i].perp_dot(polygon[(i + 1) % polygon.len()]))
        .sum();
    let mut remaining: Vec<usize> = (0..polygon.len()).collect();
    if area < 0.0 {
        remaining.reverse();
    }
    let mut triangles = Vec::new();
    while remaining.len() > 3 {
        let n = remaining.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [(i + n - 1) % n, i, (i + 1) % n].map(|j| polygon[remaining[j]]);
            (b - a).perp_dot(c - b) > 0.0
                && !remaining.iter().any(|&j| {
                    let p = polygon[j];
                    p != a && p != b && p != c && point_in_triangle(p, a, b, c)
                })
        });
        let Some(i) = ear else {
            break;
        };
        triangles.push([
            remaining[(i + n - 1) % n],
            remaining[i],
            remaining[(i + 1) % n],
        ]);
        remaining.remove(i);
    }
    if let [a, b, c] = remaining[..] {
        triangles.push([a, b, c]);
    }
    triangles
}

/// For a counter-clockwise triangle; the edges count as inside.
fn point_in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    (b - a).perp_dot(p - a) >= 0.0
        && (c - b).perp_dot(p - b) >= 0.0
        && (a - c).perp_dot(p - c) >= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_keeps_speed_and_mirrors_the_normal_component() {
        let normal = Vec2::new(-1.0, 1.0).normalize();
        let out = reflect(Vec2::new(10.0, 0.0), normal);
        assert!(out.distance(Vec2::new(0.0, 10.0)) < 1e-4, "{out}");
    }

    #[test]
    fn fast_point_cannot_tunnel_through_a_small_circle() {
        let hit = sweep_circle(Vec2::ZERO, Vec2::new(100.0, 0.0), Vec2::new(50.0, 0.0), 0.5)
            .expect("swept test must see the crossing");
        assert!((hit.t - 0.495).abs() < 1e-4);
        assert!(hit.normal.distance(Vec2::NEG_X) < 1e-4);
    }

    #[test]
    fn overlapping_point_may_leave_but_not_go_deeper() {
        let from = Vec2::new(0.5, 0.0);
        assert!(sweep_circle(from, Vec2::X, Vec2::ZERO, 1.0).is_none());
        assert_eq!(
            sweep_circle(from, Vec2::NEG_X, Vec2::ZERO, 1.0).unwrap().t,
            0.0
        );
    }

    #[test]
    fn capsule_face_and_cap_both_collide() {
        let (a, b) = (Vec2::new(-2.0, 0.0), Vec2::new(2.0, 0.0));
        let face = sweep_capsule(Vec2::new(0.0, 5.0), Vec2::new(0.0, -10.0), a, b, 1.0).unwrap();
        assert!((face.t - 0.4).abs() < 1e-4 && face.normal.distance(Vec2::Y) < 1e-4);
        let cap = sweep_capsule(Vec2::new(8.0, 0.0), Vec2::new(-10.0, 0.0), a, b, 1.0).unwrap();
        assert!((cap.t - 0.5).abs() < 1e-4 && cap.normal.distance(Vec2::X) < 1e-4);
    }

    #[test]
    fn concave_polygon_triangulation_covers_its_area() {
        let notch = [
            Vec2::new(0.0, 0.0),
            Vec2::new(4.0, 0.0),
            Vec2::new(4.0, 4.0),
            Vec2::new(2.0, 1.0),
            Vec2::new(0.0, 4.0),
        ];
        let area: f32 = triangulate(&notch)
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| notch[i]);
                (b - a).perp_dot(c - a).abs() / 2.0
            })
            .sum();
        assert!((area - 10.0).abs() < 1e-4, "{area}");
        assert!(!point_in_polygon(Vec2::new(2.0, 3.0), &notch));
        assert!(point_in_polygon(Vec2::new(0.5, 2.0), &notch));
    }
}
