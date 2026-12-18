//! The skater's view: body, aim pointer, dash cooldown ring. Shield petals arrive in Phase 5.

use std::sync::Arc;

use bevy::prelude::*;
use sim::tuning::player as tune;

use crate::session::Session;
use crate::shading::Surface;
use crate::style::{Style, Tints};

/// Height of the aim dashes: the level shells fly at and the mouse points at.
const AIM_HEIGHT: f32 = 0.6;

#[derive(Component)]
struct PlayerView;

/// A coloured bead on the frame for each fitted mod.
#[derive(Component)]
struct ModStud;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_systems(Update, (follow, ground_marks, studs));
}

fn spawn(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    commands.spawn((
        PlayerView,
        Transform::default(),
        Visibility::default(),
        children![
            (
                Mesh3d(meshes.add(Cylinder::new(tune::RADIUS * 0.9, 0.45))),
                MeshMaterial3d(style.player.clone()),
                Transform::from_xyz(0.0, 0.35, 0.0),
            ),
            (
                Mesh3d(meshes.add(Sphere::new(0.34))),
                MeshMaterial3d(style.player.clone()),
                Transform::from_xyz(0.0, 0.85, 0.0),
            ),
            (
                // Points along local -Z, which `looking_to` turns towards the aim.
                Mesh3d(meshes.add(Cuboid::new(0.18, 0.14, 0.5))),
                MeshMaterial3d(style.shell.clone()),
                Transform::from_xyz(0.0, 0.62, -0.55),
            ),
        ],
    ));
}

fn follow(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    view: Single<(&mut Transform, &mut Visibility), With<PlayerView>>,
) {
    let (mut transform, mut visibility) = view.into_inner();
    let player = &session.game.player;
    let pos = player.prev_pos.lerp(player.pos, fixed.overstep_fraction());
    transform.translation = Vec3::new(pos.x, 0.0, pos.y);
    transform.look_to(Vec3::new(player.aim.x, 0.0, player.aim.y), Vec3::Y);
    // Blinks while recovering from a hit; a shimmer shows its own ring instead.
    let hidden =
        player.invuln > 0.0 && player.shimmer <= 0.0 && (time.elapsed_secs() * 12.0).sin() < -0.3;
    visibility.set_if_neq(if hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
}

fn studs(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
    view: Single<Entity, With<PlayerView>>,
    shown: Query<Entity, With<ModStud>>,
    mut built: Local<Vec<Arc<str>>>,
) {
    let mods = &session.game.mods;
    if built.iter().eq(mods.iter().map(|m| &m.id)) {
        return;
    }
    *built = mods.iter().map(|m| m.id.clone()).collect();
    for stud in &shown {
        commands.entity(stud).despawn();
    }
    for (i, kit) in mods.iter().enumerate() {
        let material = kit.color.map_or_else(
            || style.gold.clone(),
            |rgb| tints.get(&mut materials, rgb, 12),
        );
        // Across the back of the frame, away from the aim.
        let angle = (i as f32 - (mods.len() - 1) as f32 / 2.0) * 0.7;
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * tune::RADIUS;
        let stud = commands
            .spawn((
                ModStud,
                Mesh3d(meshes.add(Sphere::new(0.14))),
                MeshMaterial3d(material),
                Transform::from_translation(at + Vec3::Y * 0.62),
            ))
            .id();
        commands.entity(*view).add_child(stud);
    }
}

fn ground_marks(
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut gizmos: Gizmos,
) {
    const HEIGHT: f32 = 0.04;
    let game = &session.game;
    let pos = game
        .player
        .prev_pos
        .lerp(game.player.pos, fixed.overstep_fraction());
    let at = |offset: Vec2| Vec3::new(pos.x + offset.x, HEIGHT, pos.y + offset.y);

    // Faint dashes along the assisted shot line.
    let dir = game.shot_direction();
    let faint = style.shell_color.with_alpha(0.8);
    for dash in 0..4 {
        let start = 1.7 + dash as f32 * 0.8;
        let raise = Vec3::Y * (AIM_HEIGHT - HEIGHT);
        gizmos.line(
            at(dir * start) + raise,
            at(dir * (start + 0.35)) + raise,
            faint,
        );
    }

    // A raised gold halo while a shimmer protects.
    if game.player.shimmer > 0.0 {
        for height in [0.5, 1.0] {
            gizmos.circle(
                Isometry3d::new(
                    at(Vec2::ZERO) + Vec3::Y * height,
                    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                ),
                tune::RADIUS + 0.3,
                Color::srgb(1.0, 0.95, 0.7),
            );
        }
    }

    // A second ring while a catch's burst of speed lasts.
    if game.player.boost > 0.0 {
        gizmos.circle(
            Isometry3d::new(
                at(Vec2::ZERO),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            tune::RADIUS + 0.4,
            style.recall_color,
        );
    }

    // The ring refills as the dash recharges and vanishes when ready.
    if game.player.cooldown_left > 0.0 {
        let ready = 1.0 - game.player.cooldown_left / tune::DASH_COOLDOWN_SECS;
        let segments = (ready * 32.0).ceil().max(1.0) as usize;
        gizmos.linestrip(
            (0..=segments).map(|i| {
                let angle = i as f32 / segments as f32 * ready * std::f32::consts::TAU;
                at(Vec2::from_angle(angle) * (tune::RADIUS + 0.2))
            }),
            Color::WHITE.with_alpha(0.8),
        );
    }
}
