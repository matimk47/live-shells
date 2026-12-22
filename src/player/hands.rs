//! Each sleeve is rigid. Solve the elbow from the shoulder and wrist so the
//! hands can cup a hovering shell, cast it away and relax without stretching.
use bevy::prelude::*;
use sim::game::Event;
use sim::shell::{Shell, ShellState};

use crate::mesh::{Model, profile};
use crate::session::{Session, SimEvent};
use crate::style::Style;

const LENGTH: f32 = 0.39;
/// How far the arms were drawn in when the body was slimmed.
const NARROW: f32 = 0.07;
const KNUCKLE: f32 = 0.083;
const RECOVER: f32 = 0.55;
const SIDES: [f32; 2] = [-1.0, 1.0];

#[derive(Component)]
pub(super) struct Rig {
    arms: [Arm; 2],
}

struct Arm {
    joints: [Entity; 3],
    digits: [[Entity; 2]; 5],
}

fn glove(s: &Style, side: f32) -> Model {
    let mut p = Model::default();
    let v = |x: f32, y, z| vec3(side * x, y, z);
    p.strut(&s.ink, Vec3::Z * 0.035, Vec3::NEG_Z * 0.15, 0.073, 0.106);
    p.strut(
        &s.trim,
        v(-0.074, 0.0, -0.113),
        v(-0.104, 0.0, -0.113),
        0.062,
        0.044,
    );
    p.strut(
        &s.brass,
        v(0.071, 0.0, -0.105),
        v(0.102, 0.0, -0.105),
        0.068,
        0.049,
    );
    p.strut(
        &s.shell_next,
        v(0.102, 0.0, -0.105),
        v(0.11, 0.0, -0.105),
        0.036,
        0.025,
    );
    p
}

pub(super) fn spawn(commands: &mut Commands, root: Entity, s: &Style, meshes: &mut Assets<Mesh>) {
    // All ten fingers instance the same pair of tapered segments. Overlap the
    // joint a little so it stays closed even at full flexion.
    let mut segment = |rings: &[(f32, f32)]| {
        meshes
            .add(profile(6, rings).rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)))
    };
    let base = segment(&[(-0.016, 0.026), (0.0, 0.032), (KNUCKLE + 0.012, 0.026)]);
    let tip = segment(&[(-0.012, 0.026), (0.06, 0.023), (0.076, 0.014)]);
    let arms = SIDES.map(|side| {
        let mut upper = Model::default();
        upper.stack(
            &s.player,
            8,
            &[(-0.06, 0.06), (0.01, 0.085), (0.115, 0.108), (LENGTH, 0.08)],
        );
        // Three lames over the shoulder, which lift with the arm.
        for (y, r) in [(0.1, 0.125), (0.02, 0.143), (-0.06, 0.14)] {
            upper.stack(&s.slate, 8, &[(y, r - 0.045), (y + 0.02, r), (y + 0.1, r)]);
            upper.stack(&s.brass, 8, &[(y + 0.09, r + 0.004), (y + 0.115, r)]);
        }
        upper.stack(&s.slate, 8, &[(-0.1, 0.06), (-0.055, 0.138)]);
        let mut lower = Model::default();
        lower.stack(
            &s.player,
            8,
            &[(-0.055, 0.05), (0.0, 0.088), (0.235, 0.118)],
        );
        lower.stack(&s.brass, 8, &[(0.224, 0.126), (0.275, 0.12)]);
        lower.stack(&s.ink, 8, &[(0.27, 0.09), (LENGTH, 0.068)]);
        lower.stack(&s.trim, 8, &[(0.32, 0.088), (0.342, 0.086)]);
        let joints = [upper, lower, glove(s, side)].map(|piece| {
            let joint = commands
                .spawn((ChildOf(root), Transform::default(), Visibility::default()))
                .id();
            for (material, mesh) in piece.0 {
                let is_cloak = material == s.player;
                let e = commands
                    .spawn((
                        ChildOf(joint),
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material),
                    ))
                    .id();
                if is_cloak {
                    commands.entity(e).insert(crate::profiles::CloakPart);
                }
            }
            joint
        });
        let mut phalanx = |parent, mesh: &Handle<Mesh>| {
            commands
                .spawn((
                    ChildOf(parent),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(s.ink.clone()),
                ))
                .id()
        };
        let digits = std::array::from_fn(|_| {
            let proximal = phalanx(joints[2], &base);
            [proximal, phalanx(proximal, &tip)]
        });
        Arm { joints, digits }
    });
    commands.entity(root).insert(Rig { arms });
}

/// In mirrored shoulder space. Angles are pitch, yaw and roll in radians.
#[derive(Clone, Copy, Default)]
struct Hand {
    wrist: Vec3,
    angles: Vec3,
    curl: f32,
    fan: f32,
}

impl Hand {
    fn blend(self, next: Self, t: f32) -> Self {
        Self {
            wrist: self.wrist.lerp(next.wrist, t),
            angles: self.angles.lerp(next.angles, t),
            curl: self.curl + (next.curl - self.curl) * t,
            fan: self.fan + (next.fan - self.fan) * t,
        }
    }

    fn joints(self, side: f32) -> [Transform; 3] {
        let v = |x: f32, y, z| vec3(side * x, y, z);
        let shoulder = v(0.358 - NARROW, 0.958, -0.03);
        let wrist = (self.wrist - Vec3::X * NARROW) * v(1.0, 1.0, 1.0);
        // An arm never locks straight: a hand asked too far stops short.
        let span = (wrist - shoulder).clamp_length_max(LENGTH * 1.96);
        let wrist = shoulder + span;
        let axis = span.normalize();
        // Elbows hang down and back, close to the ribs.
        let pole = v(0.22, -1.0, 0.5);
        let bend = (pole - axis * axis.dot(pole)).normalize();
        let elbow = shoulder
            + span * 0.5
            + bend
                * (LENGTH * LENGTH - span.length_squared() * 0.25)
                    .max(0.0)
                    .sqrt();
        let bone = |a: Vec3, b: Vec3| {
            Transform::from_translation(a)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()))
        };
        let palm = Quat::from_rotation_y(side * self.angles.y)
            * Quat::from_rotation_x(self.angles.x)
            * Quat::from_rotation_z(side * self.angles.z);
        [
            bone(shoulder, elbow),
            bone(elbow, wrist),
            Transform::from_translation(wrist)
                .with_rotation(palm)
                .with_scale(Vec3::splat(0.86)),
        ]
    }

    fn finger(self, side: f32, index: usize, time: f32) -> [Transform; 2] {
        // The little finger closes first. The index lingers in the line of fire.
        let i = index as f32;
        let flex = ((self.curl - 0.038 * i) * (1.22 - 0.065 * i)
            + 0.043 * (time * 3.6 + i * 0.93 + side).sin())
        .clamp(0.0, 1.0);
        let (origin, splay, bend, hinge, scale) = if index == 4 {
            // Thumb opposes the palm, sweeping across as the glove closes.
            (
                vec3(-side * 0.026, 0.046, -0.06),
                0.8 + self.fan * 0.43 - flex * 0.46,
                0.46 + flex * 0.85,
                0.38 + flex,
                vec3(1.32, 1.32, 0.86),
            )
        } else {
            let offset = i - 1.5;
            let length = [0.78, 0.96, 1.08, 1.0][index];
            (
                vec3(0.0, offset * 0.049, -0.134),
                offset * (0.067 + 0.31 * self.fan),
                -0.12 + flex * 1.31,
                0.09 + flex * 1.52,
                vec3(1.0, 1.0, length),
            )
        };
        let base = Transform::from_translation(origin)
            .with_rotation(Quat::from_rotation_x(splay) * Quat::from_rotation_y(side * bend))
            .with_scale(scale);
        let tip = Transform::from_translation(Vec3::NEG_Z * KNUCKLE)
            .with_rotation(Quat::from_rotation_y(side * hinge));
        [base, tip]
    }
}

fn ramp(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[derive(Default, Clone, Copy)]
struct Pose {
    hands: [Hand; 2],
    lean: Vec3,
}

impl Pose {
    fn blend(self, next: Self, t: f32) -> Self {
        Self {
            hands: std::array::from_fn(|i| self.hands[i].blend(next.hands[i], t)),
            lean: self.lean.lerp(next.lean, t),
        }
    }

    // The same open palm anticipates a held recall and begins a quick tap.
    fn reach(lead: usize, time: f32) -> Self {
        let pulse = (time * 5.4).sin();
        let mut pose = Self {
            lean: vec3(-0.09, SIDES[lead] * 0.145, 0.0),
            ..default()
        };
        pose.hands[lead] = Hand {
            wrist: vec3(0.44, 0.93 + 0.025 * pulse, -0.812),
            angles: vec3(0.54, -0.49, -0.93),
            curl: 0.095 + 0.06 * pulse,
            fan: 0.95,
        };
        pose.hands[1 - lead] = Hand {
            wrist: vec3(0.82, 0.72, -0.55),
            angles: vec3(0.14, 0.06, -1.17),
            curl: 0.21,
            fan: 0.68,
        };
        pose
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Motion {
    #[default]
    Idle,
    Fire(f32),
    Recall {
        windup: f32,
    },
    Catch,
    Perfect,
}

#[derive(Default)]
pub(super) struct Gesture {
    ready: f32,
    spread: f32,
    lead: usize,
    motion: Motion,
    preview: f32,
    age: f32,
    start: Pose,
    current: Pose,
}

impl Gesture {
    fn begin(&mut self, motion: Motion) {
        self.start = self.current;
        self.motion = motion;
        self.age = 0.0;
    }

    fn fire(&mut self, mass: f32, supercharged: bool) {
        self.lead = 1 - self.lead;
        let strength = 1.0 + (mass - 1.0).clamp(0.0, 5.0) * 0.075 + 0.25 * f32::from(supercharged);
        self.begin(Motion::Fire(strength));
    }

    fn on_event(&mut self, event: Event, shells: &[Shell]) {
        match event {
            Event::Fired {
                shell,
                supercharged,
            } => {
                let mass = shells.get(shell).map_or(1.0, |s| s.stats.mass);
                self.fire(mass, supercharged);
            }
            Event::RecallStarted { .. } => {
                // A held preview already supplied the windup.
                self.begin(Motion::Recall {
                    windup: 0.065 * (1.0 - self.preview),
                });
            }
            Event::PerfectCatch { .. } => self.begin(Motion::Perfect),
            // Several shells can land together. Keep the flourish visible and
            // don't interrupt a fresh shot for a trailing ordinary catch.
            Event::Caught { .. } => match self.motion {
                Motion::Perfect if self.age < 0.38 => {}
                Motion::Fire(_) if self.age < 0.16 => {}
                _ => self.begin(Motion::Catch),
            },
            _ => {}
        }
    }

    fn sample(&self, time: f32) -> Pose {
        let mut pose = Pose::default();
        for (i, side) in SIDES.into_iter().enumerate() {
            let sway = (time * 2.7 + side * 0.45).cos();
            // Even empty, keep one palm raised to call the shell back.
            let guard = if i == self.lead {
                Hand {
                    wrist: vec3(0.42, 0.84 + 0.034 * sway, -0.56),
                    angles: vec3(0.29, 0.17, -0.92 + 0.12 * sway),
                    curl: 0.34,
                    fan: 0.52,
                }
            } else {
                Hand {
                    wrist: vec3(0.44, 0.58 + 0.028 * sway, -0.4),
                    angles: vec3(-0.13, 0.38, -0.28),
                    curl: 0.71,
                    fan: 0.12,
                }
            };
            let hold = Hand {
                wrist: vec3(
                    0.535 + NARROW + self.spread + 0.025 * sway,
                    0.57 + crate::shells::suspension(time),
                    -0.635 + 0.025 * sway,
                ),
                angles: vec3(0.21, 0.09, -0.48 + 0.18 * sway),
                curl: 0.28 + 0.075 * sway,
                fan: 0.5 - 0.13 * sway,
            };
            pose.hands[i] = guard.blend(hold, self.ready);
        }
        let reach = Pose::reach(self.lead, time);
        let idle = pose.blend(reach, self.preview);
        match self.motion {
            Motion::Fire(strength) if self.age < RECOVER => self.shoot(idle, strength),
            Motion::Recall { windup } => self.recall(reach, windup),
            Motion::Catch | Motion::Perfect => self.catch(idle),
            _ => idle,
        }
    }

    fn recall(&self, reach: Pose, windup: f32) -> Pose {
        // Hook the fingers and draw the leading fist back to the shoulder.
        // Keep the other palm open to guide the incoming shell until it lands.
        let mut pull = Pose {
            lean: vec3(0.115, -SIDES[self.lead] * 0.215, SIDES[self.lead] * 0.065),
            ..default()
        };
        pull.hands[self.lead] = Hand {
            wrist: vec3(0.51, 1.015, -0.37),
            angles: vec3(0.74, 0.63, -1.18),
            curl: 0.88,
            fan: 0.06,
        };
        pull.hands[1 - self.lead] = Hand {
            wrist: vec3(0.805, 0.935, -0.65),
            angles: vec3(0.39, -0.12, -0.61),
            curl: 0.26,
            fan: 0.65,
        };
        let extended = if windup > 0.01 {
            self.start.blend(reach, ramp(self.age, 0.0, windup))
        } else {
            self.start
        };
        extended.blend(pull, ramp(self.age, windup, windup + 0.145))
    }

    fn catch(&self, idle: Pose) -> Pose {
        // Cushion the impact outside the shell's brief enlarged catch flash.
        let t = self.age;
        let cradle = Pose {
            hands: [Hand {
                wrist: vec3(0.735 + NARROW * 0.5 + self.spread, 0.795, -0.53),
                angles: vec3(0.17, 0.25, -0.83),
                curl: 0.55,
                fan: 0.31,
            }; 2],
            lean: vec3(0.105, 0.0, 0.0),
        };
        let absorb = self.start.blend(cradle, ramp(t, 0.0, 0.072));
        if self.motion == Motion::Catch {
            return absorb.blend(idle, ramp(t, 0.075, 0.285));
        }
        // Uncoil into a high, broad silhouette with the gold shockwave.
        let flare = Pose {
            hands: [Hand {
                wrist: vec3(0.93, 1.23, -0.39),
                angles: vec3(0.98, -0.62, -0.46),
                curl: 0.0,
                fan: 1.0,
            }; 2],
            lean: vec3(-0.085, SIDES[self.lead] * 0.08, -SIDES[self.lead] * 0.095),
        };
        absorb
            .blend(flare, ramp(t, 0.052, 0.177))
            .blend(idle, ramp(t, 0.205, 0.48))
    }

    fn shoot(&self, idle: Pose, strength: f32) -> Pose {
        let t = self.age;
        let lead = SIDES[self.lead];
        // Throw the lead shoulder forward, rock back at the hips, then
        // counterbalance. A new shot picks up wherever the last one left off.
        let drive = ramp(t, 0.0, 0.072);
        let kick = ramp(t, 0.06, 0.175);
        let rebound = ramp(t, 0.175, 0.365);
        let settle = ramp(t, 0.365, RECOVER);
        let torque = vec3(-0.058, lead * 0.22, -lead * 0.06) * (drive - kick)
            + vec3(0.14, -lead * 0.11, lead * 0.088) * (kick - rebound)
            + vec3(-0.035, lead * 0.044, -lead * 0.018) * (rebound - settle);
        Pose {
            lean: self.start.lean * (1.0 - drive) + torque * strength + idle.lean * settle,
            hands: std::array::from_fn(|i| self.cast(i, idle.hands[i], strength)),
        }
    }

    fn cast(&self, i: usize, idle: Hand, kick: f32) -> Hand {
        let t = self.age;
        let (release, recoil, delay) = if i == self.lead {
            // Open the palm toward the shot, then let the wrist flick up.
            (
                Hand {
                    wrist: vec3(0.39, 0.88, -0.825),
                    angles: vec3(0.42, -0.83, -0.11),
                    curl: 0.0,
                    fan: 1.0,
                },
                Hand {
                    wrist: vec3(0.59, 0.94 + kick * 0.105, -0.745 + kick * 0.135),
                    angles: vec3(0.91, -0.22, -0.66),
                    curl: 0.13,
                    fan: 0.81,
                },
                0.0,
            )
        } else {
            // The trailing arm sweeps out and folds in close to the ribs.
            (
                Hand {
                    wrist: vec3(0.79, 0.72, -0.56),
                    angles: vec3(0.01, -0.38, -0.85),
                    curl: 0.08,
                    fan: 0.88,
                },
                Hand {
                    wrist: vec3(0.65, 0.64, -0.29),
                    angles: vec3(0.17, 0.72, -1.12),
                    curl: 0.76,
                    fan: 0.08,
                },
                0.035,
            )
        };
        let follow_through = self.start.hands[i]
            .blend(release, ramp(t, 0.0, 0.065 + delay))
            .blend(recoil, ramp(t, 0.075 + delay, 0.185 + delay));
        if i != self.lead {
            return follow_through.blend(idle, ramp(t, 0.22, 0.46));
        }
        let gather = Hand {
            wrist: vec3(0.48, 0.71, -0.445),
            angles: vec3(0.13, 0.56, -1.02),
            curl: 0.82,
            fan: 0.08,
        };
        follow_through
            .blend(gather, ramp(t, 0.20, 0.35))
            .blend(idle, ramp(t, 0.325, RECOVER))
    }
}

pub(super) fn animate(
    mirror: crate::ui::Mirror,
    time: Res<Time<super::SkaterClock>>,
    session: Res<Session>,
    mut events: MessageReader<SimEvent>,
    mut gesture: Local<Gesture>,
    rig: Single<(Entity, &Rig)>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let game = &session.game;
    if gesture.motion == Motion::Idle && gesture.age == 0.0 {
        gesture.current = gesture.sample(now);
    }
    for e in events.read() {
        gesture.on_event(e.0, &game.shells);
    }
    // A room change can remove a returning shell without a catch event.
    if matches!(gesture.motion, Motion::Recall { .. })
        && !game.shells.iter().any(|s| s.state == ShellState::Recalling)
    {
        gesture.begin(Motion::Idle);
    }
    let dressing = mirror.open(&session);
    let preview = !dressing && game.recall_held && game.shells.iter().any(|s| s.can_recall());
    gesture.preview += (f32::from(preview) - gesture.preview) * (1.0 - (-dt * 18.0).exp());
    gesture.age += dt;
    let slot = if dressing { None } else { game.next_shell() };
    let spread = slot.map_or(0.0, |i| {
        let mass = game.shells[i].stats.mass;
        (crate::shells::visual_scale(mass) - 1.0).max(0.0) * 0.35
    });
    let ease = 1.0 - (-dt * 12.0).exp();
    gesture.ready += (f32::from(slot.is_some()) - gesture.ready) * ease;
    gesture.spread += (spread - gesture.spread) * ease;
    gesture.current = gesture.sample(now);
    let pose = gesture.current;
    let (torso, rig) = rig.into_inner();
    let mut set = |id, at| {
        if let Ok(mut transform) = transforms.get_mut(id) {
            *transform = at;
        }
    };
    let hip = Vec3::Y * 0.42;
    let rotation = Quat::from_rotation_x(pose.lean.x)
        * Quat::from_rotation_y(pose.lean.y)
        * Quat::from_rotation_z(pose.lean.z);
    set(
        torso,
        Transform::from_translation(hip - rotation * hip).with_rotation(rotation),
    );
    for (i, arm) in rig.arms.iter().enumerate() {
        let hand = pose.hands[i];
        for (id, at) in arm.joints.into_iter().zip(hand.joints(SIDES[i])) {
            set(id, at);
        }
        for (j, digit) in arm.digits.iter().enumerate() {
            for (id, at) in digit.iter().zip(hand.finger(SIDES[i], j, now)) {
                set(*id, at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_reach(pose: Pose) {
        for (hand, side) in pose.hands.into_iter().zip(SIDES) {
            let [upper, lower, palm] = hand.joints(side);
            for (bone, next) in [(upper, lower), (lower, palm)] {
                assert!(
                    bone.transform_point(Vec3::Y * LENGTH)
                        .distance(next.translation)
                        < 1e-4
                );
            }
        }
    }

    #[test]
    fn sleeves_stay_connected_through_cast_and_recovery() {
        for ready in [0.0, 0.5, 1.0] {
            let mut gesture = Gesture {
                ready,
                spread: 0.13,
                ..default()
            };
            for _ in 0..2 {
                gesture.current = gesture.sample(0.0);
                gesture.fire(6.0, true);
                for frame in 0..240 {
                    gesture.age = frame as f32 / 120.0;
                    let pose = gesture.sample(gesture.age);
                    check_reach(pose);
                }
            }
        }
    }

    #[test]
    fn fingers_open_on_release_then_curl_and_settle_into_guard() {
        let mut gesture = Gesture::default();
        gesture.current = gesture.sample(0.0);
        gesture.fire(1.0, false);
        gesture.age = 0.07;
        let release = gesture.sample(0.07).hands[gesture.lead];
        gesture.age = 0.35;
        let gathered = gesture.sample(0.35).hands[gesture.lead];
        for i in 0..5 {
            let open = release.finger(1.0, i, 0.07);
            let closed = gathered.finger(1.0, i, 0.35);
            for (a, b) in open.into_iter().zip(closed) {
                assert!(a.rotation.angle_between(b.rotation) > 0.3);
            }
        }
        gesture.age = RECOVER;
        let guard = gesture.sample(RECOVER);
        assert_eq!(guard.lean, Vec3::ZERO);
        assert!(guard.hands[1].wrist.y > guard.hands[0].wrist.y + 0.2);
        assert!(guard.hands[1].curl < gathered.curl);
    }

    #[test]
    fn quick_follow_up_switches_hands_without_resetting_the_pose() {
        let mut gesture = Gesture::default();
        gesture.fire(1.0, false);
        gesture.age = 0.175;
        let kick = gesture.sample(0.175);
        gesture.current = kick;
        let lead = gesture.lead;
        gesture.fire(6.0, true);
        assert_ne!(lead, gesture.lead);
        let start = gesture.sample(0.175);
        assert_eq!(start.lean, kick.lean);
        for (a, b) in start.hands.into_iter().zip(kick.hands) {
            assert_eq!(a.wrist, b.wrist);
            assert_eq!(a.angles, b.angles);
            assert_eq!(a.curl, b.curl);
        }
        gesture.age = 0.175;
        assert!(gesture.sample(0.35).lean.x > kick.lean.x);
    }

    #[test]
    fn recall_draws_back_the_lead_hand_and_guides_with_the_other() {
        for lead in 0..2 {
            for preview in [0.0, 0.5, 1.0] {
                let mut g = Gesture {
                    lead,
                    preview,
                    ..default()
                };
                g.current = g.sample(0.0);
                g.on_event(Event::RecallStarted { count: 1 }, &[]);
                let start = g.sample(0.0);
                assert_eq!(start.hands[lead].wrist, g.current.hands[lead].wrist);
                g.age = 0.06;
                let early = g.sample(0.06);
                check_reach(early);
                if preview == 1.0 {
                    assert!(early.hands[lead].curl > start.hands[lead].curl);
                } else if preview == 0.0 {
                    assert!(early.hands[lead].fan > 0.9);
                }
                g.age = 0.25;
                let pull = g.sample(0.25);
                check_reach(pull);
                assert!(pull.hands[lead].curl > 0.8);
                assert!(pull.hands[lead].wrist.z > pull.hands[1 - lead].wrist.z + 0.25);
                assert!(pull.hands[1 - lead].curl < 0.3);
            }
        }
    }

    #[test]
    fn late_perfect_catch_unfolds_from_the_catch_and_survives_a_second_shell() {
        let mut g = Gesture::default();
        g.current = g.sample(0.0);
        g.on_event(Event::Caught { shell: 0 }, &[]);
        g.age = 0.05;
        g.current = g.sample(0.05);
        g.on_event(Event::PerfectCatch { shell: 0 }, &[]);
        assert_eq!(g.sample(0.05).lean, g.current.lean);
        assert_eq!(g.sample(0.05).hands[0].wrist, g.current.hands[0].wrist);
        g.age = 0.1;
        g.on_event(Event::Caught { shell: 1 }, &[]);
        g.age = 0.18;
        let flare = g.sample(0.23);
        for hand in flare.hands {
            assert!(hand.wrist.y > 1.2 && hand.wrist.x > 0.9);
            assert!(hand.curl < 0.05 && hand.fan > 0.95);
        }
        g.current = flare;
        g.fire(1.0, true);
        assert_eq!(g.sample(0.23).hands[1].wrist, flare.hands[1].wrist);
    }

    #[test]
    fn both_catches_settle_around_the_next_shell() {
        for event in [Event::Caught { shell: 0 }, Event::PerfectCatch { shell: 0 }] {
            let mut g = Gesture {
                ready: 1.0,
                spread: 0.13,
                ..default()
            };
            let idle = g.sample(0.6);
            g.on_event(Event::RecallStarted { count: 1 }, &[]);
            g.age = 0.3;
            g.current = g.sample(0.3);
            g.on_event(event, &[]);
            for frame in 0..=72 {
                g.age = frame as f32 / 120.0;
                let pose = g.sample(g.age);
                check_reach(pose);
            }
            let end = g.sample(0.6);
            assert_eq!(end.lean, Vec3::ZERO);
            for (a, b) in end.hands.into_iter().zip(idle.hands) {
                assert!(a.wrist.distance(b.wrist) < 1e-5);
            }
        }
    }
}
