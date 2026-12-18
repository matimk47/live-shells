//! The skater's view: body, aim pointer, dash cooldown ring. Shield petals arrive in Phase 5.

use bevy::prelude::*;
use sim::tuning::player as tune;

use crate::session::Session;
use crate::style::Style;

/// Height of the aim dashes: the level shells fly at and the mouse points at.
const AIM_HEIGHT: f32 = 0.6;

#[derive(Component)]
struct PlayerView;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_systems(Update, (follow, ground_marks));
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
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    mut view: Single<&mut Transform, With<PlayerView>>,
) {
    let player = &session.game.player;
    let pos = player.prev_pos.lerp(player.pos, fixed.overstep_fraction());
    view.translation = Vec3::new(pos.x, 0.0, pos.y);
    view.look_to(Vec3::new(player.aim.x, 0.0, player.aim.y), Vec3::Y);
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
