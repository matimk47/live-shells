//! Stick deadzone and gentle couch aim assist.

use glam::Vec2;

use crate::arena::Arena;

/// Targets further than this from the aim line are ignored.
const CONE_RADIANS: f32 = 10.0 * std::f32::consts::PI / 180.0;
const RANGE: f32 = 24.0;

/// Radial deadzone that rescales the live range back to `0..=1`.
pub fn radial_deadzone(stick: Vec2, deadzone: f32) -> Vec2 {
    let length = stick.length();
    if length <= deadzone {
        return Vec2::ZERO;
    }
    stick / length * ((length - deadzone) / (1.0 - deadzone)).min(1.0)
}

/// Bends `aim` part of the way towards the best visible target inside a narrow cone.
/// Aim that is not near a target, such as a bank shot off a wall, is left alone.
pub fn assist(
    aim: Vec2,
    origin: Vec2,
    targets: impl Iterator<Item = Vec2>,
    arena: &Arena,
    strength: f32,
) -> Vec2 {
    let best = targets
        .filter(|&t| origin.distance(t) <= RANGE)
        .map(|t| (aim.angle_to(t - origin), t))
        .filter(|&(angle, t)| angle.abs() <= CONE_RADIANS && arena.line_clear(origin, t))
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
    match best {
        Some((angle, _)) => Vec2::from_angle(angle * strength.clamp(0.0, 1.0)).rotate(aim),
        None => aim,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadzone_is_radial_and_rescaled() {
        assert_eq!(radial_deadzone(Vec2::new(0.1, 0.1), 0.15), Vec2::ZERO);
        let full = radial_deadzone(Vec2::new(0.0, 1.0), 0.15);
        assert!((full.length() - 1.0).abs() < 1e-5);
        let just_out = radial_deadzone(Vec2::new(0.16, 0.0), 0.15);
        assert!(just_out.x > 0.0 && just_out.x < 0.02);
    }

    #[test]
    fn assist_only_bends_towards_visible_targets_in_the_cone() {
        let near = Vec2::from_angle(0.1) * 8.0;
        let wide = Vec2::from_angle(0.5) * 8.0;
        let open = Arena::default();
        let bent = assist(Vec2::X, Vec2::ZERO, [near].into_iter(), &open, 0.5);
        assert!((bent.to_angle() - 0.05).abs() < 1e-4);
        assert_eq!(
            assist(Vec2::X, Vec2::ZERO, [wide].into_iter(), &open, 0.5),
            Vec2::X
        );
        let blocked = Arena {
            pillars: vec![(near / 2.0, 1.0)],
            ..Arena::default()
        };
        assert_eq!(
            assist(Vec2::X, Vec2::ZERO, [near].into_iter(), &blocked, 0.5),
            Vec2::X
        );
    }
}
