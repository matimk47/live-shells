//! The Heron's joints, and how it steps, looks round, coils and strikes. All of it is worked
//! out from what the body is doing, so none of it can affect play.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;
use sim::entity::Body;

use super::models::Joint;

/// Order of the joints in the rig.
pub const ROOT: usize = 0;
pub const TORSO: usize = 1;
pub const NECK: usize = 2;
pub const HEAD: usize = 3;
pub const WINGS: usize = 4;
pub const THIGHS: usize = 6;
pub const SHINS: usize = 8;
pub const JOINTS: usize = 10;

/// Ground covered by one step of each leg.
const STRIDE: f32 = 1.7;
/// The bill along the body.
const HEAD_AHEAD: f32 = -FRAC_PI_2;

pub struct Rig {
    joints: [Entity; JOINTS],
    rest: [Vec3; JOINTS],
    /// Which way the body lies and the bill points, as turns in the room.
    lie: f32,
    look: f32,
    /// Where it is in its stride, and how much of a walk it is in.
    phase: f32,
    gait: f32,
    /// How far it has coiled to shoot.
    coil: f32,
}

impl Rig {
    /// Spawns a node per joint under `model`.
    pub fn new(commands: &mut Commands, model: Entity, body: &Body, joints: &[Joint]) -> Self {
        let mut nodes = [Entity::PLACEHOLDER; JOINTS];
        let mut rest = [Vec3::ZERO; JOINTS];
        for (i, joint) in joints.iter().enumerate() {
            let from = joint.parent.map_or(Vec3::ZERO, |p| joints[p].pivot);
            rest[i] = joint.pivot - from;
            nodes[i] = commands
                .spawn((
                    ChildOf(joint.parent.map_or(model, |p| nodes[p])),
                    Transform::from_translation(rest[i]),
                    Visibility::default(),
                ))
                .id();
        }
        let lie = heading(body.facing);
        Self {
            joints: nodes,
            rest,
            lie,
            look: lie + HEAD_AHEAD,
            phase: body.uid as f32,
            gait: 0.0,
            coil: 0.0,
        }
    }

    pub fn node(&self, joint: usize) -> Entity {
        self.joints[joint]
    }

    /// `drawn` is whether it is aiming, `kick` runs from one to nothing as it fires.
    pub fn animate(
        &mut self,
        body: &Body,
        drawn: f32,
        kick: f32,
        (time, dt): (f32, f32),
        nodes: &mut Query<&mut Transform, Without<super::BodyView>>,
    ) {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let stunned = body.stun > 0.0;
        let speed = if stunned { 0.0 } else { body.vel.length() };
        self.gait += ((speed / 1.6).min(1.0) - self.gait) * ease(9.0);
        self.phase = (self.phase + speed * dt / STRIDE * TAU) % TAU;
        self.coil += (drawn - self.coil) * ease(7.0);
        let (gait, coil) = (self.gait, self.coil);
        let still = 1.0 - gait;

        // It walks the way its body lies, and stands side on to shoot, by the shorter turn.
        let ahead = heading(body.facing);
        let lie = if speed > 0.6 && drawn < 0.5 {
            heading(body.vel) + FRAC_PI_2
        } else if wrap(ahead - self.lie).abs() > FRAC_PI_2 {
            ahead + PI
        } else {
            ahead
        };
        self.lie = wrap(self.lie + wrap(lie - self.lie) * ease(8.0));

        // Aiming, the bill is on its mark. Otherwise it follows the skater as far as the neck
        // lets it, with a glance elsewhere every so often while it stands.
        let along = self.lie + HEAD_AHEAD;
        let look = if drawn > 0.5 {
            ahead
        } else {
            let beat = (time * 1.3 + body.uid as f32 * 0.37).floor();
            let glance = ((beat * 12.9898 + body.uid as f32).sin() * 43_758.547).fract();
            along + (wrap(ahead - along) * 0.6).clamp(-1.0, 1.0) * gait + glance * 0.75 * still
        };
        self.look = wrap(self.look + wrap(look - self.look) * ease(14.0));

        let breath = (time * 2.1 + body.uid as f32).sin();
        let (swing, lift) = self.phase.sin_cos();
        let mut pose = |joint: usize, shift: Vec3, turn: Quat| {
            if let Ok(mut node) = nodes.get_mut(self.joints[joint]) {
                node.translation = self.rest[joint] + shift * body.radius;
                node.rotation = turn;
            }
        };
        pose(ROOT, Vec3::ZERO, Quat::from_rotation_y(self.lie - ahead));

        // The body dips onto each step, breathes at rest and settles low to shoot.
        let dip = -0.07 * gait * swing.abs() + 0.03 * still * breath - 0.12 * coil;
        let slump = if stunned { 0.2 } else { 0.0 };
        let pitch = 0.05 * gait * lift + 0.02 * still * breath - slump;
        let torso = Quat::from_rotation_z(pitch) * Quat::from_rotation_x(0.06 * gait * swing);
        pose(TORSO, Vec3::Y * (dip - slump * 0.8), torso);

        // The neck thrusts forward twice a stride, draws back to aim and stabs as it fires.
        let neck = Quat::from_rotation_z(
            -0.2 * gait * (self.phase * 2.0).sin() + 0.05 * still * breath + 0.5 * coil
                - 0.75 * kick
                - slump * 2.5,
        );
        pose(NECK, Vec3::ZERO, neck);
        // Kept level whatever the neck does.
        let level = (torso * neck).inverse();
        let droop = Quat::from_rotation_x(-slump * 2.0);
        pose(
            HEAD,
            Vec3::ZERO,
            level * Quat::from_rotation_y(self.look - self.lie) * droop,
        );

        for (i, side) in [-1.0_f32, 1.0].into_iter().enumerate() {
            // Wings held off the back while it aims, thrown out by the shot or a blow.
            let beat = if stunned { (time * 26.0).sin() } else { 0.0 };
            let ruffle = (time * 0.7 + body.uid as f32).sin().max(0.93) - 0.93;
            let open = 0.42 * coil
                + 0.5 * kick
                + slump * 3.0
                + ruffle * 5.0 * still * (time * 24.0).sin()
                + 0.04 * gait * swing * side;
            pose(
                WINGS + i,
                Vec3::ZERO,
                Quat::from_rotation_y(open * side)
                    * Quat::from_rotation_z(-0.25 * open - 0.3 * beat),
            );

            // The leg off the ground tucks its foot up as it comes forward.
            let (swing, lift) = (swing * side, lift * side);
            let crouch = 0.3 * coil + slump * 2.0;
            pose(
                THIGHS + i,
                Vec3::ZERO,
                Quat::from_rotation_z(0.5 * gait * swing + 0.35 * gait * lift.max(0.0) - crouch),
            );
            pose(
                SHINS + i,
                Vec3::ZERO,
                Quat::from_rotation_z(-gait * lift.max(0.0) + crouch),
            );
        }
    }
}

/// The turn that brings -Z onto a direction on the floor.
fn heading(dir: Vec2) -> f32 {
    (-dir.x).atan2(-dir.y)
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_turn_the_front_onto_the_direction() {
        for dir in [Vec2::X, Vec2::Y, Vec2::NEG_X, vec2(0.6, -0.8)] {
            let front = Quat::from_rotation_y(heading(dir)) * Vec3::NEG_Z;
            assert!(front.abs_diff_eq(vec3(dir.x, 0.0, dir.y), 1e-5));
            // Walking, the breast (+X) leads.
            let breast = Quat::from_rotation_y(heading(dir) + FRAC_PI_2) * Vec3::X;
            assert!(breast.abs_diff_eq(vec3(dir.x, 0.0, dir.y), 1e-5));
        }
    }
}
