//! Camera fit for a camera pitched down by `pitch` radians and looking towards world -Z, and
//! what that camera should lean towards.

use glam::{Vec2, Vec3};

use crate::world::World;

/// What the player needs to see and may not: every miniboss still standing, else the last foe,
/// else the open doors. Several points count as the spot between them.
pub fn interest(world: &World, boss_room: bool, exits: &[Vec2]) -> Option<Vec2> {
    let middle = |points: &[Vec2]| {
        (!points.is_empty()).then(|| points.iter().sum::<Vec2>() / points.len() as f32)
    };
    let foes: Vec<Vec2> = world
        .bodies()
        .filter(|b| b.foe && b.alive())
        .map(|b| b.pos)
        .collect();
    if !foes.is_empty() {
        return middle(&foes).filter(|_| boss_room || foes.len() == 1);
    }
    middle(exits).filter(|_| world.cleared)
}

/// How far to move the view off the skater at `from` to show `target`: half way there, so that
/// both sit equally far from the centre, but never further than `reach` along either axis.
pub fn lean_towards(from: Vec2, target: Vec2, reach: Vec2) -> Vec2 {
    ((target - from) * 0.5).clamp(-reach, reach)
}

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

    fn foe(world: &mut World, at: Vec2) -> u32 {
        #[derive(Debug)]
        struct Still;
        impl crate::entity::Behavior for Still {}
        let mut body = crate::entity::Body::new("foe", at, 0.8);
        body.foe = true;
        world.spawn(body, Box::new(Still))
    }

    #[test]
    fn the_view_seeks_the_last_foe_a_boss_or_the_open_doors() {
        let exits = [Vec2::new(-10.0, -20.0), Vec2::new(10.0, -20.0)];
        let between_exits = Vec2::new(0.0, -20.0);
        let mut world = World::default();
        assert_eq!(interest(&world, false, &exits), None, "doors still shut");

        foe(&mut world, Vec2::new(4.0, 0.0));
        let second = foe(&mut world, Vec2::new(8.0, 2.0));
        assert_eq!(interest(&world, false, &exits), None, "a fight, not a hunt");
        assert_eq!(interest(&world, true, &exits), Some(Vec2::new(6.0, 1.0)));

        for e in &mut world.entities {
            e.body.dead |= e.body.uid == second;
        }
        assert_eq!(interest(&world, false, &exits), Some(Vec2::new(4.0, 0.0)));

        world.clear();
        world.cleared = true;
        assert_eq!(interest(&world, false, &exits), Some(between_exits));
        assert_eq!(interest(&world, true, &exits), Some(between_exits));
        assert_eq!(interest(&world, false, &[]), None);
    }

    #[test]
    fn a_lean_splits_the_distance_without_losing_the_skater() {
        let reach = Vec2::new(7.0, 5.0);
        assert_eq!(
            lean_towards(Vec2::ONE, Vec2::new(5.0, -3.0), reach),
            Vec2::new(2.0, -2.0)
        );
        assert_eq!(
            lean_towards(Vec2::ZERO, Vec2::new(100.0, -100.0), reach),
            Vec2::new(7.0, -5.0)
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
