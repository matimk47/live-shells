//! Exit archway beacons, floating reward emblems, and popped-shell ground pickups.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::worldgen::ArchReward;

use crate::GameContent;
use crate::session::Session;
use crate::shading::Surface;
use crate::style::Style;

#[derive(Component)]
struct ArchView;

#[derive(Component)]
struct RewardOrb(f32);

#[derive(Component)]
struct DroppedView;

#[derive(Default)]
struct ArchState {
    layout: Option<u32>,
    open: bool,
    had_drop: bool,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (rebuild, animate));
}

fn hex_to_color(rgb: [u8; 3]) -> Color {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
}

fn reward_color(content: &GameContent, reward: &ArchReward, fallback: Color) -> Color {
    let hex = match reward {
        ArchReward::Shell(id) => content
            .0
            .shell_def(id)
            .and_then(|d| d.color.as_deref())
            .and_then(sim::content::parse_hex),
        ArchReward::Mod(id) => content
            .0
            .mod_def(id)
            .and_then(|d| d.color.as_deref())
            .and_then(sim::content::parse_hex),
    };
    hex.map(hex_to_color).unwrap_or(fallback)
}

fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    old_arch: Query<Entity, With<ArchView>>,
    old_drop: Query<Entity, With<DroppedView>>,
    mut state: Local<ArchState>,
) {
    let open = session.game.world.cleared && !session.run.archways.is_empty();
    let has_drop = session.run.dropped_shell.is_some();

    if state.layout != Some(session.layout) || state.open != open {
        for entity in &old_arch {
            commands.entity(entity).despawn();
        }
        state.layout = Some(session.layout);
        state.open = open;

        let pillar_mesh = meshes.add(Cuboid::new(0.65, 3.6, 0.75));
        let lintel_mesh = meshes.add(Cuboid::new(4.2, 0.55, 0.85));
        let portal_mesh = meshes.add(Cuboid::new(2.9, 3.0, 0.14));
        let orb_mesh = meshes.add(Sphere::new(0.45).mesh().ico(0).unwrap());

        for (i, arch) in session.run.archways.iter().enumerate() {
            let root = commands
                .spawn((
                    ArchView,
                    Transform::from_xyz(arch.pos.x, 0.0, arch.pos.y - 0.35),
                    Visibility::default(),
                ))
                .id();
            // Framing monolith columns + lintel (always visible so exits read architecturally).
            for sx in [-1.75_f32, 1.75] {
                commands.entity(root).with_child((
                    Mesh3d(pillar_mesh.clone()),
                    MeshMaterial3d(style.wall.clone()),
                    Transform::from_xyz(sx, 1.8, 0.0),
                ));
            }
            commands.entity(root).with_child((
                Mesh3d(lintel_mesh.clone()),
                MeshMaterial3d(style.wall_top.clone()),
                Transform::from_xyz(0.0, 3.85, 0.0),
            ));

            if open {
                let portal_color = if arch.risky {
                    Color::srgb(1.0, 0.62, 0.24)
                } else {
                    Color::srgb(0.24, 0.90, 0.84)
                };
                let portal_mat = surfaces.add(StandardMaterial {
                    base_color: portal_color.with_alpha(0.32),
                    emissive: LinearRgba::from(portal_color) * 2.2,
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    cull_mode: None,
                    ..default()
                });
                commands.entity(root).with_child((
                    Mesh3d(portal_mesh.clone()),
                    MeshMaterial3d(portal_mat),
                    Transform::from_xyz(0.0, 1.65, 0.0),
                    NotShadowCaster,
                ));

                let orb_col = reward_color(&content, &arch.reward, portal_color);
                let orb_mat = surfaces.add(StandardMaterial {
                    base_color: orb_col,
                    emissive: LinearRgba::from(orb_col) * 1.8,
                    perceptual_roughness: 0.22,
                    metallic: 0.35,
                    ..default()
                });
                commands.entity(root).with_child((
                    RewardOrb(i as f32 * 1.7),
                    Mesh3d(orb_mesh.clone()),
                    MeshMaterial3d(orb_mat),
                    Transform::from_xyz(0.0, 1.85, 1.15),
                ));
            }
        }
    }

    if state.had_drop != has_drop {
        for entity in &old_drop {
            commands.entity(entity).despawn();
        }
        state.had_drop = has_drop;
        if let Some((ref id, pos)) = session.run.dropped_shell {
            let col = content
                .0
                .shell_def(id)
                .and_then(|d| d.color.as_deref())
                .and_then(sim::content::parse_hex)
                .map(hex_to_color)
                .unwrap_or(style.shell_color);
            let mat = surfaces.add(StandardMaterial {
                base_color: col,
                emissive: LinearRgba::from(col) * 1.4,
                perceptual_roughness: 0.25,
                metallic: 0.35,
                ..default()
            });
            commands.spawn((
                DroppedView,
                RewardOrb(0.4),
                Mesh3d(meshes.add(Sphere::new(0.42).mesh().ico(0).unwrap())),
                MeshMaterial3d(mat),
                Transform::from_xyz(pos.x, 0.85, pos.y),
            ));
        }
    }
}

fn animate(time: Res<Time>, mut orbs: Query<(&RewardOrb, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (orb, mut at) in &mut orbs {
        let base_y = if at.translation.y < 1.2 { 0.85 } else { 1.85 };
        at.translation.y = base_y + (t * 2.2 + orb.0).sin() * 0.16;
        at.rotation = Quat::from_rotation_y(t * 1.6 + orb.0) * Quat::from_rotation_x(0.35);
    }
}
