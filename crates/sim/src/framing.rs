//! Camera fit for a camera pitched down by `pitch` radians and looking towards world -Z.

use glam::Vec3;

/// How far the look-at point must sit towards the viewer (+Z) for an area to appear centred
/// vertically. A tilted camera sees further beyond its look-at point than in front of it.
pub fn center_offset(distance: f32, pitch: f32, fov_y: f32) -> f32 {
    let height = distance * pitch.sin();
    let back = distance * pitch.cos();
    let far = height / (pitch - fov_y / 2.0).tan() - back;
    let near = back - height / (pitch + fov_y / 2.0).tan();
    (far - near) / 2.0
}

/// Smallest camera distance from `look_at` that keeps every point on screen.
pub fn required_distance(
    points: impl Iterator<Item = Vec3>,
    look_at: Vec3,
    pitch: f32,
    fov_y: f32,
    aspect: f32,
) -> f32 {
    let forward = Vec3::new(0.0, -pitch.sin(), -pitch.cos());
    let up = Vec3::new(0.0, pitch.cos(), -pitch.sin());
    let tan_y = (fov_y / 2.0).tan();
    let tan_x = tan_y * aspect;
    points
        .map(|point| {
            let q = point - look_at;
            (q.x.abs() / tan_x).max(q.dot(up).abs() / tan_y) - q.dot(forward)
        })
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tuning::camera;

    #[test]
    fn locked_camera_sees_about_29_metres_of_depth() {
        let pitch = camera::PITCH_DEG.to_radians();
        let fov = camera::FOV_Y_DEG.to_radians();
        let shift = center_offset(camera::DISTANCE, pitch, fov);
        assert!((shift - 3.41).abs() < 0.05, "{shift}");
        let look_at = Vec3::new(0.0, 0.0, shift);
        // The edges of a 14.4 m half-depth area are just visible from the locked distance.
        let edges = [Vec3::new(0.0, 0.0, -14.4), Vec3::new(0.0, 0.0, 14.4)];
        let needed = required_distance(edges.into_iter(), look_at, pitch, fov, 16.0 / 9.0);
        assert!(
            needed <= camera::DISTANCE && needed > camera::DISTANCE - 0.3,
            "{needed}"
        );
    }

    #[test]
    fn narrow_windows_need_more_distance() {
        let pitch = camera::PITCH_DEG.to_radians();
        let fov = camera::FOV_Y_DEG.to_radians();
        let side = || [Vec3::new(16.0, 0.0, 0.0)].into_iter();
        let wide = required_distance(side(), Vec3::ZERO, pitch, fov, 16.0 / 9.0);
        let square = required_distance(side(), Vec3::ZERO, pitch, fov, 1.0);
        assert!(square > wide * 1.7);
    }
}
