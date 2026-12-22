//! An old scholar conducting: the right hand carries the next shell on its palm, sends it and
//! calls it back, while the left stays behind the back unless there is something to celebrate.
//! Each moment only names where the hands should be. Springs take them there, so any gesture can
//! interrupt any other without a jump. Sleeves are rigid; the elbow is solved from the ends.
use bevy::prelude::*;
use sim::game::Event;
use sim::shell::{Shell, ShellState};

use crate::mesh::{Model, profile};
use crate::session::{Session, SimEvent};
use crate::style::Style;

const LENGTH: f32 = 0.39;
const KNUCKLE: f32 = 0.083;
const SIDES: [f32; 2] = [-1.0, 1.0];
/// The hand behind the back, and the one that does the work.
const REST: usize = 0;
const CAST: usize = 1;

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
    fn joints(self, side: f32) -> [Transform; 3] {
        let v = |x: f32, y, z| vec3(side * x, y, z);
        let shoulder = v(0.288, 0.958, -0.03);
        let wrist = self.wrist * v(1.0, 1.0, 1.0);
        // An arm never locks straight: a hand asked too far stops short.
        let span = (wrist - shoulder).clamp_length_max(LENGTH * 1.96);
        let wrist = shoulder + span;
        let axis = span.normalize();
        // Elbows hang down and back, but point outwards for a hand behind the back.
        let behind = ramp(self.wrist.z, -0.1, 0.25);
        let pole = v(0.25 + 0.9 * behind, -1.0 + 0.8 * behind, 0.5 - 0.3 * behind);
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
            + 0.018 * (time * 2.2 + i * 0.93 + side).sin())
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

#[derive(Default, Clone, Copy, PartialEq)]
enum Motion {
    #[default]
    Idle,
    Fire(f32),
    Recall,
    Catch,
    Perfect,
}

/// How long the hand is held out after a shot, and the arms up after a Perfect Catch.
const CAST_HOLD: f32 = 0.1;
const FLOURISH_HOLD: f32 = 0.3;

#[derive(Default)]
pub(super) struct Gesture {
    started: bool,
    /// How far the hand is round a shell, and how much further back a big one keeps it.
    ready: f32,
    spread: f32,
    motion: Motion,
    preview: bool,
    age: f32,
    /// What the skater's own speed drags the hands by, in body space.
    drag: Vec3,
    pose: Pose,
    speed: Pose,
}

/// A damped spring. `rate` is how briskly it answers; it overshoots a little.
fn spring(at: &mut Vec3, speed: &mut Vec3, goal: Vec3, rate: f32, dt: f32) {
    const DAMPING: f32 = 0.78;
    *speed += ((goal - *at) * rate * rate - *speed * 2.0 * DAMPING * rate) * dt;
    *at += *speed * dt;
}

impl Gesture {
    fn begin(&mut self, motion: Motion) {
        self.motion = motion;
        self.age = 0.0;
    }

    fn on_event(&mut self, event: Event, shells: &[Shell]) {
        match event {
            Event::Fired {
                shell,
                supercharged,
            } => {
                let mass = shells.get(shell).map_or(1.0, |s| s.stats.mass);
                let extra = 0.25 * f32::from(supercharged);
                self.begin(Motion::Fire(
                    1.0 + (mass - 1.0).clamp(0.0, 5.0) * 0.1 + extra,
                ));
            }
            Event::Reloaded { perfect: true } => self.begin(Motion::Perfect),
            Event::RecallStarted { .. } => self.begin(Motion::Recall),
            Event::PerfectCatch { .. } => self.begin(Motion::Perfect),
            // Several shells can land together. Keep the flourish visible and
            // don't interrupt a fresh shot for a trailing ordinary catch.
            Event::Caught { .. } => match self.motion {
                Motion::Perfect if self.age < FLOURISH_HOLD => {}
                Motion::Fire(_) if self.age < CAST_HOLD => {}
                _ => {
                    self.begin(Motion::Catch);
                    // The weight of it carries the hand back and down.
                    self.speed.hands[CAST].wrist += vec3(0.0, -1.6, 3.2);
                }
            },
            _ => {}
        }
    }

    /// Where everything should be at rest.
    fn rest(&self, time: f32) -> Pose {
        let breath = (time * 1.7).sin();
        let behind = Hand {
            wrist: vec3(0.07, 0.63 + 0.012 * breath, 0.35),
            angles: vec3(-0.25, 1.25, 0.1),
            curl: 0.55,
            fan: 0.05,
        };
        let empty = Hand {
            wrist: vec3(0.42, 0.5 + 0.015 * breath, -0.22),
            angles: vec3(-0.5, 0.2, 0.1),
            curl: 0.42,
            fan: 0.12,
        };
        // The palm behind the shell, ready to push, rising and sinking with it.
        let carry = Hand {
            wrist: vec3(
                0.2,
                0.52 + crate::shells::suspension(time),
                -0.5 + self.spread,
            ),
            angles: vec3(0.95, 0.15, 1.0),
            curl: 0.12,
            fan: 0.6,
        };
        let mut pose = Pose::default();
        pose.hands[REST] = behind;
        let t = self.ready;
        pose.hands[CAST] = Hand {
            wrist: empty.wrist.lerp(carry.wrist, t),
            angles: empty.angles.lerp(carry.angles, t),
            curl: empty.curl + (carry.curl - empty.curl) * t,
            fan: empty.fan + (carry.fan - empty.fan) * t,
        };
        pose
    }

    /// Where everything should be now, and how briskly to go there.
    fn goal(&self, time: f32) -> (Pose, f32) {
        let mut pose = self.rest(time);
        let hand = &mut pose.hands[CAST];
        match self.motion {
            // Turn the palm over and push the shell away.
            Motion::Fire(strength) if self.age < CAST_HOLD => {
                *hand = Hand {
                    wrist: vec3(0.18, 0.9, -0.76),
                    angles: vec3(0.7, 0.25, 1.2),
                    curl: 0.0,
                    fan: 0.65,
                };
                pose.lean = vec3(-0.07, 0.3, 0.0) * strength.min(1.5);
                (pose, 48.0)
            }
            // Close the hand and draw it in, and hold on until the shell lands.
            Motion::Recall => {
                *hand = Hand {
                    wrist: vec3(0.38, 0.86, -0.28),
                    angles: vec3(0.35, 0.35, -1.2),
                    curl: 0.95,
                    fan: 0.0,
                };
                pose.lean = vec3(0.07, -0.2, 0.0);
                (pose, 36.0)
            }
            // The working hand goes up, the other sweeps out low: half a bow.
            Motion::Perfect if self.age < FLOURISH_HOLD => {
                *hand = Hand {
                    wrist: vec3(0.55, 1.38, -0.27),
                    angles: vec3(1.05, -0.35, -0.9),
                    curl: 0.0,
                    fan: 1.0,
                };
                pose.hands[REST] = Hand {
                    wrist: vec3(0.76, 0.62, 0.12),
                    angles: vec3(-0.2, -0.9, 1.2),
                    curl: 0.05,
                    fan: 0.7,
                };
                pose.lean = vec3(0.04, 0.22, -0.07);
                (pose, 30.0)
            }
            // Held out with the palm up: come here.
            _ if self.preview => {
                *hand = Hand {
                    wrist: vec3(0.3, 0.86 + 0.015 * (time * 5.4).sin(), -0.66),
                    angles: vec3(0.2, 0.2, -1.25),
                    curl: 0.14 + 0.1 * (time * 5.4).sin(),
                    fan: 0.8,
                };
                pose.lean = vec3(-0.05, 0.2, 0.0);
                (pose, 30.0)
            }
            Motion::Catch if self.age < 0.2 => (pose, 26.0),
            _ => (pose, 15.0),
        }
    }

    fn step(&mut self, time: f32, dt: f32) {
        if !self.started {
            self.started = true;
            self.pose = self.rest(time);
        }
        // Short steps, so a slow frame cannot throw the springs.
        let steps = (dt * 240.0).ceil().clamp(1.0, 60.0);
        let dt = dt.min(0.25) / steps;
        for _ in 0..steps as usize {
            self.age += dt;
            let (goal, rate) = self.goal(time);
            for i in [REST, CAST] {
                let (at, speed, to) = (
                    &mut self.pose.hands[i],
                    &mut self.speed.hands[i],
                    goal.hands[i],
                );
                let drag = self.drag * vec3(SIDES[i], 1.0, 1.0);
                spring(&mut at.wrist, &mut speed.wrist, to.wrist + drag, rate, dt);
                // The palm follows the wrist round a little late.
                spring(&mut at.angles, &mut speed.angles, to.angles, rate * 0.8, dt);
                let mut grip = vec3(at.curl, at.fan, 0.0);
                let mut grip_speed = vec3(speed.curl, speed.fan, 0.0);
                let wanted = vec3(to.curl, to.fan, 0.0);
                spring(&mut grip, &mut grip_speed, wanted, rate, dt);
                (at.curl, at.fan) = (grip.x, grip.y);
                (speed.curl, speed.fan) = (grip_speed.x, grip_speed.y);
            }
            let lean = &mut self.pose.lean;
            spring(lean, &mut self.speed.lean, goal.lean, rate * 0.85, dt);
        }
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
    for e in events.read() {
        gesture.on_event(e.0, &game.shells);
    }
    // A room change can remove a returning shell without a catch event.
    if gesture.motion == Motion::Recall
        && !game.shells.iter().any(|s| s.state == ShellState::Recalling)
    {
        gesture.begin(Motion::Idle);
    }
    let dressing = mirror.open(&session);
    gesture.preview = !dressing && game.recall_held && game.shells.iter().any(|s| s.can_recall());
    let slot = if dressing { None } else { game.next_shell() };
    let spread = slot.map_or(0.0, |i| {
        let mass = game.shells[i].stats.mass;
        (crate::shells::visual_scale(mass) - 1.0).max(0.0) * 0.3
    });
    let ease = 1.0 - (-dt * 12.0).exp();
    gesture.ready += (f32::from(slot.is_some()) - gesture.ready) * ease;
    gesture.spread += (spread - gesture.spread) * ease;
    let player = &game.player;
    let across = vec2(-player.aim.y, player.aim.x);
    let drag = vec3(-player.vel.dot(across), 0.0, player.vel.dot(player.aim)) * 0.013;
    gesture.drag = if dressing {
        Vec3::ZERO
    } else {
        drag.clamp_length_max(0.17)
    };
    gesture.step(now, dt);
    let pose = gesture.pose;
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

    /// The most the wrist and lean move in one frame at 60 Hz, over `secs`.
    fn play(g: &mut Gesture, secs: f32) -> f32 {
        let mut most = 0.0_f32;
        for _ in 0..(secs * 60.0) as usize {
            let before = g.pose;
            g.step(0.0, 1.0 / 60.0);
            for (i, side) in SIDES.into_iter().enumerate() {
                let hand = g.pose.hands[i];
                most = most.max(hand.wrist.distance(before.hands[i].wrist));
                let [upper, lower, palm] = hand.joints(side);
                for (bone, next) in [(upper, lower), (lower, palm)] {
                    let end = bone.transform_point(Vec3::Y * LENGTH);
                    assert!(end.distance(next.translation) < 1e-4, "a sleeve came apart");
                }
            }
        }
        most
    }

    fn fired() -> Event {
        Event::Fired {
            shell: 0,
            supercharged: true,
        }
    }

    #[test]
    fn a_shot_pushes_out_at_once_then_settles_back() {
        let mut g = Gesture {
            ready: 1.0,
            ..default()
        };
        play(&mut g, 0.5);
        let rest = g.pose;
        g.on_event(fired(), &[]);
        play(&mut g, 0.1);
        let out = g.pose.hands[CAST];
        assert!(out.wrist.z < rest.hands[CAST].wrist.z - 0.12);
        assert!(out.wrist.y > rest.hands[CAST].wrist.y + 0.08);
        let behind = g.pose.hands[REST].wrist;
        assert!(behind.distance(rest.hands[REST].wrist) < 0.02);
        play(&mut g, 1.5);
        assert!(g.pose.hands[CAST].wrist.distance(rest.hands[CAST].wrist) < 0.01);
        assert!(g.pose.lean.length() < 0.01);
    }

    #[test]
    fn a_recall_draws_the_fist_in_until_the_shell_lands() {
        let mut g = Gesture {
            preview: true,
            ..default()
        };
        play(&mut g, 0.6);
        let called = g.pose.hands[CAST];
        assert!(called.fan > 0.7);
        g.preview = false;
        g.on_event(Event::RecallStarted { count: 1 }, &[]);
        play(&mut g, 0.4);
        let drawn = g.pose.hands[CAST];
        assert!(drawn.wrist.z > called.wrist.z + 0.3);
        assert!(drawn.curl > 0.8);
        g.on_event(Event::Caught { shell: 0 }, &[]);
        play(&mut g, 1.2);
        assert!(g.pose.hands[CAST].curl < 0.5);
    }

    #[test]
    fn a_perfect_catch_brings_out_both_hands_and_outlasts_a_second_shell() {
        let mut g = Gesture::default();
        play(&mut g, 0.2);
        g.on_event(Event::PerfectCatch { shell: 0 }, &[]);
        play(&mut g, 0.1);
        g.on_event(Event::Caught { shell: 1 }, &[]);
        play(&mut g, 0.15);
        assert!(g.pose.hands[CAST].wrist.y > 1.2);
        assert!(g.pose.hands[REST].wrist.x > 0.6);
    }

    #[test]
    fn no_gesture_jumps_whatever_it_interrupts() {
        let events = [
            fired(),
            Event::RecallStarted { count: 1 },
            Event::Caught { shell: 0 },
            Event::PerfectCatch { shell: 0 },
        ];
        for first in events {
            for second in events {
                let mut g = Gesture::default();
                play(&mut g, 0.2);
                g.on_event(first, &[]);
                play(&mut g, 0.07);
                g.on_event(second, &[]);
                assert!(play(&mut g, 1.0) < 0.3);
            }
        }
    }

    #[test]
    fn a_long_frame_does_not_throw_the_hands() {
        let mut g = Gesture::default();
        g.on_event(fired(), &[]);
        g.step(0.0, 2.0);
        g.step(0.0, 2.0);
        assert!(g.pose.hands[CAST].wrist.is_finite());
        assert!(g.pose.hands[CAST].wrist.length() < 1.5);
    }
}
