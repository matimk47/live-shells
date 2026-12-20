//! Stick deadzone and gentle couch aim assist.

use glam::Vec2;

use crate::arena::Arena;

/// Targets further than this from the aim line are ignored.
const CONE_RADIANS: f32 = 10.0 * std::f32::consts::PI / 180.0;
const RANGE: f32 = 24.0;

/// Stick travel at or above this threshold responds without angular damping.
const FULL_TRAVEL: f32 = 0.85;
/// Angle error (radians) above which the stick jumps directly instead of smoothing.
const LARGE_ANGLE_RAD: f32 = 45.0 * std::f32::consts::PI / 180.0;
/// Angle error scale over which partial-travel fine damping opens up smoothly.
const FINE_ANGLE_RAD: f32 = 15.0 * std::f32::consts::PI / 180.0;
/// Exponential response rates (1/s) at partial travel.
const MIN_RESPONSE_RATE: f32 = 4.0;
const MAX_RESPONSE_RATE: f32 = 48.0;
/// Magnitude drop rate (units/s) treated as letting go of the stick.
const RELEASE_DROP_RATE: f32 = 4.0;
/// Single-frame plunge in magnitude that can skip the deadzone during spring snap-back.
const SNAP_DROP: f32 = 0.4;
/// Ignore opposite-direction low/mid rebounds inside this window after release.
const REBOUND_SECS: f32 = 0.09;
const REBOUND_DOT: f32 = -0.35;
const REBOUND_BYPASS_MAG: f32 = 0.75;

/// Radial deadzone that rescales the live range back to `0..=1`.
pub fn radial_deadzone(stick: Vec2, deadzone: f32) -> Vec2 {
    let length = stick.length();
    if length <= deadzone {
        return Vec2::ZERO;
    }
    stick / length * ((length - deadzone) / (1.0 - deadzone)).min(1.0)
}

/// Stabilizes a post-deadzone right-stick aim vector (preserving magnitude).
///
/// - Full travel and large angular jumps (quick reversals / flicks) track immediately.
/// - Partial travel damps small angular jitter for fine adjustment while keeping wider sweeps
///   responsive.
/// - Releasing returns `None` (retaining the last aim direction), freezes angle during rapid
///   spring drop, and rejects low/mid opposite-direction snap-back rebounds.
#[derive(Debug, Default, Clone, Copy)]
pub struct StickAim {
    held: Option<Vec2>,
    prev_mag: f32,
    rebound_dir: Option<Vec2>,
    rebound_timer: f32,
}

impl StickAim {
    /// Clears transient release/rebound tracking (for example when pausing or losing a pad).
    pub fn reset_motion(&mut self) {
        self.prev_mag = 0.0;
        self.rebound_dir = None;
        self.rebound_timer = 0.0;
    }

    pub fn last_dir(&self) -> Option<Vec2> {
        self.held
    }

    pub fn update(&mut self, stick: Vec2, dt: f32) -> Option<Vec2> {
        let dt = dt.clamp(0.0, 0.1);
        if self.rebound_timer > 0.0 {
            self.rebound_timer = (self.rebound_timer - dt).max(0.0);
            if self.rebound_timer == 0.0 {
                self.rebound_dir = None;
            }
        }

        let mag = stick.length().min(1.0);
        if mag <= f32::EPSILON {
            if self.prev_mag > 0.0 {
                self.rebound_dir = self.held;
                self.rebound_timer = REBOUND_SECS;
            }
            self.prev_mag = 0.0;
            return None;
        }
        let dir = stick / stick.length();

        // Reject low/mid opposite rebound after release (either through the deadzone or by
        // skipping across the deadzone in one frame).
        if let Some(ref_dir) = self.rebound_dir
            && self.rebound_timer > 0.0
            && mag < REBOUND_BYPASS_MAG
            && dir.dot(ref_dir) < REBOUND_DOT
        {
            self.prev_mag = 0.0;
            return None;
        }
        if let Some(prev_dir) = self.held
            && self.prev_mag - mag > SNAP_DROP
            && mag < REBOUND_BYPASS_MAG
            && dir.dot(prev_dir) < REBOUND_DOT
        {
            self.rebound_dir = Some(prev_dir);
            self.rebound_timer = REBOUND_SECS;
            self.prev_mag = 0.0;
            return None;
        }

        self.rebound_dir = None;
        self.rebound_timer = 0.0;

        let out = match self.held {
            None => dir,
            Some(current) => {
                let angle = current.angle_to(dir);
                let abs_angle = angle.abs();
                let drop_rate = if dt > 0.0 {
                    (self.prev_mag - mag) / dt
                } else {
                    0.0
                };
                if mag >= FULL_TRAVEL || abs_angle >= LARGE_ANGLE_RAD {
                    dir
                } else if drop_rate > RELEASE_DROP_RATE {
                    // Hold the last settled angle while the stick plunges toward center.
                    current
                } else {
                    let travel = (mag / FULL_TRAVEL).clamp(0.0, 1.0);
                    let sweep = (abs_angle / FINE_ANGLE_RAD).clamp(0.0, 1.0);
                    let weight = (travel * travel).max(sweep * sweep);
                    let rate = MIN_RESPONSE_RATE + (MAX_RESPONSE_RATE - MIN_RESPONSE_RATE) * weight;
                    let alpha = if dt > 0.0 {
                        1.0 - (-rate * dt).exp()
                    } else {
                        1.0
                    };
                    Vec2::from_angle(angle * alpha)
                        .rotate(current)
                        .normalize_or(dir)
                }
            }
        };

        self.held = Some(out);
        self.prev_mag = mag;
        Some(out * mag)
    }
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

    #[test]
    fn partial_travel_damps_small_jitter_while_full_travel_stays_immediate() {
        let mut partial = StickAim::default();
        let start = partial.update(Vec2::new(0.4, 0.0), 1.0 / 60.0).unwrap();
        assert!((start.normalize() - Vec2::X).length() < 1e-5);
        assert!((start.length() - 0.4).abs() < 1e-5);

        // Small 4-degree tremor at partial travel moves only a small fraction on one frame.
        let jitter_dir = Vec2::from_angle(4.0_f32.to_radians());
        let damped = partial
            .update(jitter_dir * 0.4, 1.0 / 60.0)
            .unwrap()
            .normalize();
        let moved_deg = damped.to_angle().to_degrees();
        assert!(
            moved_deg > 0.2 && moved_deg < 1.5,
            "expected fine damping at partial travel, got {moved_deg:.2} deg"
        );

        // Full travel tracks immediately with no lag.
        let mut full = StickAim::default();
        let _ = full.update(Vec2::X, 1.0 / 60.0).unwrap();
        let target = Vec2::from_angle(4.0_f32.to_radians());
        let snapped = full.update(target, 1.0 / 60.0).unwrap().normalize();
        assert!((snapped - target).length() < 1e-5);
    }

    #[test]
    fn quick_reversals_have_no_lag_even_after_release() {
        let mut aim = StickAim::default();
        let _ = aim.update(Vec2::X, 1.0 / 60.0).unwrap();

        // Direct reversal without entering deadzone.
        let rev = aim.update(Vec2::NEG_X, 1.0 / 60.0).unwrap();
        assert!((rev.normalize() - Vec2::NEG_X).length() < 1e-5);

        // Reversal passing through deadzone to full travel bypasses the rebound guard.
        assert_eq!(aim.update(Vec2::ZERO, 1.0 / 60.0), None);
        let slammed = aim.update(Vec2::X, 1.0 / 60.0).unwrap();
        assert!((slammed.normalize() - Vec2::X).length() < 1e-5);
    }

    #[test]
    fn release_freezes_droop_and_filters_spring_snapback() {
        // Rapid falling-edge droop during release keeps the settled direction.
        let mut aim = StickAim::default();
        let _ = aim.update(Vec2::X, 1.0 / 60.0).unwrap();
        let droop_dir = Vec2::from_angle(20.0_f32.to_radians());
        let held = aim.update(droop_dir * 0.6, 1.0 / 60.0).unwrap().normalize();
        assert!((held - Vec2::X).length() < 1e-5);
        assert_eq!(aim.update(Vec2::ZERO, 1.0 / 60.0), None);
        assert_eq!(aim.last_dir(), Some(Vec2::X));

        // Low opposite rebound inside the snap-back window is ignored.
        assert_eq!(aim.update(Vec2::NEG_X * 0.35, 1.0 / 60.0), None);
        assert_eq!(aim.last_dir(), Some(Vec2::X));

        // After the window expires, the same partial opposite push is accepted.
        for _ in 0..6 {
            assert_eq!(aim.update(Vec2::ZERO, 1.0 / 60.0), None);
        }
        let deliberate = aim.update(Vec2::NEG_X * 0.35, 1.0 / 60.0).unwrap();
        assert!((deliberate.normalize() - Vec2::NEG_X).length() < 1e-5);

        // Single-frame snap-back skipping the deadzone is also rejected.
        let mut skip = StickAim::default();
        let _ = skip.update(Vec2::X * 0.9, 1.0 / 60.0).unwrap();
        assert_eq!(skip.update(Vec2::NEG_X * 0.3, 1.0 / 60.0), None);
        assert_eq!(skip.last_dir(), Some(Vec2::X));
    }

    #[test]
    fn compare_magnetism_off_vs_current_assist() {
        let open = Arena::default();
        let origin = Vec2::ZERO;
        // 1. Direct fire: target 10m away, aim 4 degrees off.
        let direct_target = Vec2::new(10.0, 0.0);
        let aim_4deg = Vec2::from_angle(4.0_f32.to_radians());
        let off_direct = assist(aim_4deg, origin, [direct_target].into_iter(), &open, 0.0);
        let on_direct = assist(aim_4deg, origin, [direct_target].into_iter(), &open, 0.5);
        assert!((off_direct.to_angle().to_degrees() - 4.0).abs() < 1e-3);
        assert!((on_direct.to_angle().to_degrees() - 2.0).abs() < 1e-3);

        // 2. Deliberate near miss for rear recall: enemy at (6, 0) with hit clearance ~1.0m.
        // Aiming at 9.5 deg passes clear at 0.0, but 0.5 pulls it into a direct collision.
        let enemy = Vec2::new(6.0, 0.0);
        let miss_aim = Vec2::from_angle(9.5_f32.to_radians());
        let clearance = 0.95; // enemy radius + shell radius
        let miss_dist = |d: Vec2| (enemy - d * enemy.dot(d)).length();
        let off_miss = assist(miss_aim, origin, [enemy].into_iter(), &open, 0.0);
        let on_miss = assist(miss_aim, origin, [enemy].into_iter(), &open, 0.5);
        assert!(miss_dist(off_miss) > clearance, "off preserves near miss");
        assert!(
            miss_dist(on_miss) < clearance,
            "0.5 pulls near miss into hit"
        );

        // 3. Bank past a nearer enemy: wall straight along +X while enemy sits 9 deg off-line.
        let blocker = Vec2::from_angle(9.0_f32.to_radians()) * 6.0;
        let off_bank = assist(Vec2::X, origin, [blocker].into_iter(), &open, 0.0);
        let on_bank = assist(Vec2::X, origin, [blocker].into_iter(), &open, 0.5);
        assert!((off_bank.to_angle().to_degrees()).abs() < 1e-3);
        assert!((on_bank.to_angle().to_degrees() - 4.5).abs() < 1e-3);
    }
}
