//! Views of the Phase 1 dummy targets. Enemy and warden behaviours arrive in Phases 2 and 5.

use bevy::prelude::*;
use sim::game::Event;

use crate::session::{Session, SimEvent};
use crate::style::Style;

const FLASH_SECS: f32 = 0.1;

#[derive(Component)]
struct TargetView {
    index: usize,
    flash_left: f32,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (match_count, animate).chain());
}

fn match_count(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    views: Query<Entity, With<TargetView>>,
    mut built: Local<Option<(u32, usize)>>,
) {
    let wanted = (session.layout, session.game.targets.len());
    if *built == Some(wanted) {
        return;
    }
    *built = Some(wanted);
    for view in &views {
        commands.entity(view).despawn();
    }
    for (index, target) in session.game.targets.iter().enumerate() {
        commands.spawn((
            TargetView {
                index,
                flash_left: 0.0,
            },
            Mesh3d(meshes.add(Sphere::new(target.radius))),
            MeshMaterial3d(style.target.clone()),
            Transform::from_xyz(target.pos.x, target.radius, target.pos.y),
        ));
    }
}

fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut events: MessageReader<SimEvent>,
    mut views: Query<(
        &mut TargetView,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let struck: Vec<usize> = events
        .read()
        .filter_map(|e| match e.0 {
            Event::TargetHit { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    for (mut view, mut transform, mut visibility, mut material) in &mut views {
        let Some(target) = session.game.targets.get(view.index) else {
            continue;
        };
        view.flash_left = if struck.contains(&view.index) {
            FLASH_SECS
        } else {
            (view.flash_left - time.delta_secs()).max(0.0)
        };
        let pos = target.prev_pos.lerp(target.pos, fixed.overstep_fraction());
        transform.translation = Vec3::new(pos.x, target.radius, pos.y);
        // A wounded dummy sags.
        let wounded = target.health < target.max_health;
        transform.scale = Vec3::new(1.0, if wounded { 0.7 } else { 1.0 }, 1.0);
        *visibility = if target.alive() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        material.0 = if view.flash_left > 0.0 {
            style.flash.clone()
        } else {
            style.target.clone()
        };
    }
}
