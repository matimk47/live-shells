//! Preserve the last visible pose for a short tumble. Only the painted body
//! survives the hit, leaving the threat ring, shields and aim cues behind.
use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sim::game::Event;

use super::BodyView;
use crate::mesh::scatter;
use crate::session::{Session, SimEvent};
use crate::ui::Paused;

#[derive(SystemParam)]
pub(super) struct Deaths<'w, 's> {
    events: MessageReader<'w, 's, SimEvent>,
    poses: Query<'w, 's, &'static Transform>,
    meshes: Query<'w, 's, &'static Mesh3d>,
}

impl Deaths<'_, '_> {
    pub(super) fn read(&mut self) -> HashMap<u32, Vec2> {
        self.events
            .read()
            .filter_map(|e| match e.0 {
                Event::Destroyed { uid, pos, .. } => Some((uid, pos)),
                _ => None,
            })
            .collect()
    }

    pub(super) fn spawn(
        &self,
        commands: &mut Commands,
        session: &Session,
        view: &BodyView,
        root: &Transform,
        pos: Vec2,
        radius: f32,
    ) {
        let Ok(model) = self.poses.get(view.model) else {
            return;
        };
        let mut start = root.mul_transform(*model);
        start.translation.x = pos.x;
        start.translation.z = pos.y;
        let away = (pos - session.game.player.pos).normalize_or(Vec2::X);
        let fall = Fall {
            layout: session.layout,
            start,
            radius,
            direction: Vec3::new(away.x, 0., away.y),
            twist: (scatter(view.uid) - 0.5) * 2.4,
            age: 0.,
        };
        // Share the meshes and restore their normal paint even during a hit flash.
        let mut ghost = commands.spawn((fall, start, Visibility::default()));
        for (part, paint) in &view.parts {
            if let Ok(mesh) = self.meshes.get(*part) {
                ghost.with_child((mesh.clone(), MeshMaterial3d(paint.clone())));
            }
        }
    }
}

#[derive(Component)]
pub(super) struct Fall {
    layout: u32,
    start: Transform,
    radius: f32,
    direction: Vec3,
    twist: f32,
    age: f32,
}

impl Fall {
    fn duration(&self) -> f32 {
        0.28 + 0.10 * self.radius.min(2.)
    }

    fn step(&mut self, layout: u32, dt: f32) -> Option<Transform> {
        self.age += dt;
        let t = self.age / self.duration();
        (layout == self.layout && t < 1.).then(|| self.pose(t))
    }

    fn pose(&self, t: f32) -> Transform {
        // Fly to contact, then settle and contract into the dust. A hovering
        // enemy already has height to lose, so it gets less upward impulse.
        let flight = (t / 0.72).min(1.);
        let impact = ((t - 0.72) / 0.28).max(0.);
        let lift = self.start.translation.y;
        let kick = 0.56 * self.radius.min(1.4) / (1. + lift);
        let height = lift * (1. - flight * flight) + 4. * kick * flight * (1. - flight);
        let travel = self.direction * self.radius.min(1.2) * (1. - (1. - flight).powi(2));
        let roll = Quat::from_axis_angle(Vec3::Y.cross(self.direction), flight * 1.52);
        let turn = Quat::from_rotation_y(self.twist * flight) * roll;
        let size = (1. - 0.38 * flight) * (1. - impact * impact);
        let pivot = Vec3::Y * (0.65 * self.radius * size);
        let centre = pivot * (1. - impact);
        Transform {
            translation: self.start.translation + travel + Vec3::Y * (height - lift) + centre
                - turn * pivot,
            rotation: turn * self.start.rotation,
            scale: self.start.scale * size,
        }
    }
}

pub(super) fn advance(
    mut commands: Commands,
    session: Res<Session>,
    paused: Res<Paused>,
    time: Res<Time>,
    mut falls: Query<(Entity, &mut Fall, &mut Transform)>,
) {
    let dt = if paused.0 { 0. } else { time.delta_secs() };
    for (entity, mut fall, mut pose) in &mut falls {
        if let Some(next) = fall.step(session.layout, dt) {
            *pose = next;
        } else {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fall(height: f32) -> Fall {
        Fall {
            layout: 4,
            start: Transform::from_xyz(2., height, -3.).with_rotation(Quat::from_rotation_y(0.7)),
            radius: 0.8,
            direction: Vec3::X,
            twist: 0.4,
            age: 0.,
        }
    }

    #[test]
    fn tumble_keeps_the_pose_then_lands_from_either_height() {
        for height in [0., 1.2] {
            let f = fall(height);
            assert_eq!(f.pose(0.), f.start);
            let peak = f.pose(0.36);
            assert!(peak.translation.y > 0.);
            let landed = f.pose(0.95);
            assert!(landed.translation.y < peak.translation.y);
            assert!(landed.translation.x > f.start.translation.x);
            assert!(landed.scale.x < peak.scale.x);
        }
    }

    #[test]
    fn pause_holds_the_fall_but_a_new_room_or_elapsed_lifetime_ends_it() {
        let mut f = fall(0.);
        let mid = f.step(4, 0.12).unwrap();
        assert_eq!(f.step(4, 0.), Some(mid));
        assert!(f.step(5, 0.).is_none());
        assert!(f.step(4, 0.5).is_none());
    }
}
