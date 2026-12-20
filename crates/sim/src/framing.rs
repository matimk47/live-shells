//! Camera fit for a camera pitched down by `pitch` radians and looking towards world -Z, and
//! what that camera should lean towards.

use glam::{Vec2, Vec3};

use crate::world::World;

/// Foes closer to each other than this count towards one another as a group.
const GROUP_REACH: f32 = 9.0;
/// A foe this far from the skater has a much weaker pull than one right beside them.
const HALF_PULL: f32 = 6.0;

/// What the player needs to see and may not, with the skater at `from`: every miniboss still
/// standing, else wherever the foes are thickest, else the open doors. Several minibosses or
/// doors count as the spot between them.
pub fn interest(world: &World, from: Vec2, boss_room: bool, exits: &[Vec2]) -> Option<Vec2> {
    let middle = |points: &[Vec2]| {
        (!points.is_empty()).then(|| points.iter().sum::<Vec2>() / points.len() as f32)
    };
    let foes: Vec<Vec2> = world
        .bodies()
        .filter(|b| b.foe && b.alive())
        .map(|b| b.pos)
        .collect();
    if !foes.is_empty() {
        return if boss_room {
            middle(&foes)
        } else {
            Some(thickest(&foes, from))
        };
    }
    middle(exits).filter(|_| world.cleared)
}

/// The heart of the foes. Proximity dominates so nearby threats keep the camera centred
/// on the skater, while at comparable distances a group still outweighs a lone straggler.
/// It slides as they move, so the view never jumps from one group to another.
fn thickest(foes: &[Vec2], from: Vec2) -> Vec2 {
    let (sum, total) = foes.iter().fold((Vec2::ZERO, 0.0), |(sum, total), &at| {
        let company: f32 = foes
            .iter()
            .map(|other| (1.0 - at.distance(*other) / GROUP_REACH).max(0.0))
            .sum();
        let proximity = HALF_PULL / (HALF_PULL + at.distance(from));
        let weight = company * proximity.powi(4);
        (sum + at * weight, total + weight)
    });
    sum / total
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
    fn the_view_seeks_the_foes_a_boss_or_the_open_doors() {
        let exits = [Vec2::new(-10.0, -20.0), Vec2::new(10.0, -20.0)];
        let between_exits = Vec2::new(0.0, -20.0);
        let skater = Vec2::ZERO;
        let mut world = World::default();
        let seek = |world: &World, boss| interest(world, skater, boss, &exits);
        assert_eq!(seek(&world, false), None, "doors still shut");

        foe(&mut world, Vec2::new(4.0, 0.0));
        let second = foe(&mut world, Vec2::new(8.0, 2.0));
        let pair = seek(&world, false).unwrap();
        assert!(pair.x > 4.0 && pair.x < 6.0, "leans to the nearer: {pair}");
        assert_eq!(seek(&world, true), Some(Vec2::new(6.0, 1.0)));

        for e in &mut world.entities {
            e.body.dead |= e.body.uid == second;
        }
        assert_eq!(seek(&world, false), Some(Vec2::new(4.0, 0.0)));

        world.clear();
        world.cleared = true;
        assert_eq!(seek(&world, false), Some(between_exits));
        assert_eq!(seek(&world, true), Some(between_exits));
        assert_eq!(interest(&world, skater, false, &[]), None);
    }

    #[test]
    fn a_group_outweighs_a_straggler_and_a_close_foe_holds_the_view() {
        let group = [(20.0, 0.0), (21.0, 1.0), (21.0, -1.0)].map(Vec2::from);
        let with = |more: &[Vec2]| [&group[..], more].concat();

        let straggler = thickest(&with(&[Vec2::new(-20.0, 0.0)]), Vec2::ZERO);
        assert!(straggler.x > 12.0, "{straggler}");
        // A nearby foe (e.g. a charging exploder) pulls the view back off a far group.
        let close = thickest(&with(&[Vec2::new(-5.0, 0.0)]), Vec2::ZERO);
        assert!(close.x < 1.0, "{close}");

        let mirrored = group.map(|p| -p);
        let level = thickest(&with(&mirrored), Vec2::ZERO);
        assert!(level.length() < 0.1, "{level}");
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
