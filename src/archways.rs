//! Exit archway gates, glowing floor threshold runners, floating reward emblems,
//! and popped-shell ground pickups. Gates stay low and sit inside the north wall line
//! so they read unmistakably from the tilted 54° camera.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::worldgen::ArchReward;

use crate::GameContent;
use crate::session::Session;
use crate::shading::{
    EditionKind, EditionMat, FxMat, FxMode, Surface, make_edition_mat, make_fx_mat,
};
use crate::style::Style;

/// Gate height stays compact above the 1.45 m rim wall so it never blends into colonnades.
const POST_HEIGHT: f32 = 1.85;
const LINTEL_Y: f32 = 1.98;
const ORB_BASE_Y: f32 = 1.05;
const DROP_BASE_Y: f32 = 0.85;
/// Pull the gate forward inside the north wall face so the whole silhouette is visible.
pub const INSIDE_OFFSET_Z: f32 = 0.55;

#[derive(Component)]
struct ArchView;

/// A bobbing emblem: its phase and the height it bobs around.
#[derive(Component)]
struct RewardOrb(f32, f32);

#[derive(Component)]
struct RewardHalo(f32);

#[derive(Component)]
struct ArchLight {
    open: bool,
    phase: f32,
}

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

pub fn reward_color(content: &GameContent, reward: &ArchReward, fallback: Color) -> Color {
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

/// Turquoise for a chill way on, amber for a risky one.
pub fn theme_color(risky: bool) -> Color {
    if risky {
        Color::srgb(1.0, 0.62, 0.22)
    } else {
        Color::srgb(0.22, 0.90, 0.84)
    }
}

fn reward_edition(content: &GameContent, reward: &ArchReward) -> EditionKind {
    match reward {
        ArchReward::Mod(_) => EditionKind::Polychrome,
        ArchReward::Shell(id) => match content
            .0
            .shell_def(id)
            .map_or("", |d| d.behavior_id.as_str())
        {
            "prism" | "arc" => EditionKind::Polychrome,
            "tether" => EditionKind::Holographic,
            "vortex" => EditionKind::Negative,
            _ => EditionKind::Foil,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    old_arch: Query<Entity, With<ArchView>>,
    old_drop: Query<Entity, With<DroppedView>>,
    mut state: Local<ArchState>,
) {
    let open = session.game.world.cleared && !session.run.archways.is_empty();
    let has_drop = session.run.dropped_shell.is_some();

    // Another clearing can drop another shell without there ever being none.
    let moved = state.layout != Some(session.layout);
    if moved || state.open != open {
        for entity in &old_arch {
            commands.entity(entity).despawn();
        }
        state.layout = Some(session.layout);
        state.open = open;

        let post_mesh = meshes.add(Cuboid::new(0.56, POST_HEIGHT, 0.68));
        let plinth_mesh = meshes.add(Cuboid::new(0.84, 0.22, 0.96));
        let lintel_mesh = meshes.add(Cuboid::new(4.35, 0.30, 0.78));
        let inlay_mesh = meshes.add(Cuboid::new(3.6, 0.10, 0.10));
        let portal_mesh = meshes.add(Rectangle::new(3.18, 1.72));
        let runner_mesh = meshes.add(Cuboid::new(3.1, 0.04, 2.35));
        let chevron_mesh = meshes.add(Cuboid::new(1.55, 0.05, 0.24));
        let orb_mesh = meshes.add(Sphere::new(0.46).mesh().ico(0).unwrap());
        let halo_mesh = meshes.add(
            Torus::new(0.56, 0.62)
                .mesh()
                .major_resolution(8)
                .minor_resolution(4)
                .build(),
        );

        for (i, arch) in session.run.archways.iter().enumerate() {
            let phase = i as f32 * 1.7;
            let theme_color = theme_color(arch.risky);
            let root = commands
                .spawn((
                    ArchView,
                    Transform::from_xyz(arch.pos.x, 0.0, arch.pos.y + INSIDE_OFFSET_Z),
                    Visibility::default(),
                ))
                .id();

            // Low squat sanctuary gateposts + plinth feet clearly inside the wall line.
            for sx in [-1.85_f32, 1.85] {
                commands.entity(root).with_child((
                    Mesh3d(post_mesh.clone()),
                    MeshMaterial3d(style.wall.clone()),
                    Transform::from_xyz(sx, POST_HEIGHT * 0.5, 0.0),
                ));
                commands.entity(root).with_child((
                    Mesh3d(plinth_mesh.clone()),
                    MeshMaterial3d(style.wall_top.clone()),
                    Transform::from_xyz(sx, 0.11, 0.08),
                ));
            }
            // Compact low cap lintel.
            commands.entity(root).with_child((
                Mesh3d(lintel_mesh.clone()),
                MeshMaterial3d(style.wall_top.clone()),
                Transform::from_xyz(0.0, LINTEL_Y, 0.0),
            ));

            // Glowing front inlay strip along the lintel face (dim while locked, bright when open).
            let inlay_strength = if open { 2.4 } else { 0.45 };
            let inlay_mat = surfaces.add(StandardMaterial {
                base_color: if open {
                    theme_color
                } else {
                    Color::srgb(0.55, 0.52, 0.46)
                },
                emissive: LinearRgba::from(theme_color) * inlay_strength,
                unlit: true,
                ..default()
            });
            commands.entity(root).with_child((
                Mesh3d(inlay_mesh.clone()),
                MeshMaterial3d(inlay_mat),
                Transform::from_xyz(0.0, LINTEL_Y, 0.40),
                NotShadowCaster,
            ));

            // Ground threshold runner extending south into the playable floor.
            let runner_color = if open {
                theme_color.with_alpha(0.38)
            } else {
                theme_color.with_alpha(0.11)
            };
            let runner_mat = surfaces.add(StandardMaterial {
                base_color: runner_color,
                emissive: LinearRgba::from(theme_color) * if open { 1.35 } else { 0.18 },
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            commands.entity(root).with_child((
                Mesh3d(runner_mesh.clone()),
                MeshMaterial3d(runner_mat),
                Transform::from_xyz(0.0, 0.025, 1.25),
                NotShadowCaster,
            ));

            // Twin angled floor chevrons pointing clearly through the gate exit.
            let chev_strength = if open { 2.1 } else { 0.25 };
            let chev_mat = surfaces.add(StandardMaterial {
                base_color: theme_color.with_alpha(if open { 0.85 } else { 0.30 }),
                emissive: LinearRgba::from(theme_color) * chev_strength,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            for (sx, rot) in [(-0.56_f32, 0.52), (0.56, -0.52)] {
                commands.entity(root).with_child((
                    Mesh3d(chevron_mesh.clone()),
                    MeshMaterial3d(chev_mat.clone()),
                    Transform::from_xyz(sx, 0.032, 1.55).with_rotation(Quat::from_rotation_y(rot)),
                    NotShadowCaster,
                ));
            }

            // Orb uses matching Balatro edition shader: dimmed preview while locked, blazing when open.
            let orb_col = reward_color(&content, &arch.reward, style.shell_color);
            let orb_kind = reward_edition(&content, &arch.reward);
            let orb_intensity = if open { 1.45 } else { 0.45 };
            let orb_emissive = if open { 1.65 } else { 0.25 };
            let orb_mat = editions.add(make_edition_mat(
                if open {
                    orb_col
                } else {
                    orb_col.mix(&Color::srgb(0.45, 0.48, 0.55), 0.48)
                },
                LinearRgba::from(orb_col) * orb_emissive,
                0.15,
                0.60,
                orb_kind,
                orb_intensity,
                phase * 0.4,
            ));
            commands.entity(root).with_child((
                RewardOrb(phase, ORB_BASE_Y),
                Mesh3d(orb_mesh.clone()),
                MeshMaterial3d(orb_mat),
                Transform::from_xyz(0.0, ORB_BASE_Y, 1.05),
            ));
            commands.entity(root).with_child((
                RewardHalo(phase),
                Mesh3d(halo_mesh.clone()),
                MeshMaterial3d(style.brass.clone()),
                Transform::from_xyz(0.0, ORB_BASE_Y, 1.05),
                NotShadowCaster,
            ));
            // Dynamic exit gate beacon light (softly glows at night when locked, blazes when open).
            commands.entity(root).with_child((
                ArchLight { open, phase },
                PointLight {
                    color: theme_color,
                    intensity: 0.0,
                    range: if open { 15.0 } else { 8.0 },
                    radius: 0.45,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.45, 1.25),
            ));

            if open {
                let accent = if arch.risky {
                    Color::srgb(1.0, 0.90, 0.55)
                } else {
                    Color::srgb(0.82, 1.0, 0.98)
                };
                // Domain-warped Hades-style swirling astral vortex veil inside every open gate.
                let veil = fx_mats.add(make_fx_mat(
                    theme_color,
                    accent,
                    1.2,
                    FxMode::PortalVeil,
                    0.0,
                    phase,
                    1.15,
                ));
                commands.entity(root).with_child((
                    Mesh3d(portal_mesh.clone()),
                    MeshMaterial3d(veil),
                    Transform::from_xyz(0.0, 0.92, 0.08),
                    NotShadowCaster,
                ));
            }
        }
    }

    if moved || state.had_drop != has_drop {
        for entity in &old_drop {
            commands.entity(entity).despawn();
        }
        state.had_drop = has_drop;
        if let Some(dropped) = &session.run.dropped_shell {
            let pos = dropped.pos;
            let col = content
                .0
                .shell_def(&dropped.id)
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
                RewardOrb(0.4, DROP_BASE_Y),
                Mesh3d(meshes.add(Sphere::new(0.42).mesh().ico(0).unwrap())),
                MeshMaterial3d(mat),
                Transform::from_xyz(pos.x, DROP_BASE_Y, pos.y),
            ));
        }
    }
}

fn animate(
    time: Res<Time>,
    day_cycle: Res<crate::style::DayCycle>,
    mut orbs: Query<(&RewardOrb, &mut Transform), Without<RewardHalo>>,
    mut halos: Query<(&RewardHalo, &mut Transform), Without<RewardOrb>>,
    mut lights: Query<(&ArchLight, &mut PointLight)>,
) {
    let t = time.elapsed_secs();
    let lamp = day_cycle.lantern_factor(0.05);
    for (orb, mut at) in &mut orbs {
        at.translation.y = orb.1 + (t * 2.3 + orb.0).sin() * 0.14;
        at.rotation = Quat::from_rotation_y(t * 1.65 + orb.0) * Quat::from_rotation_x(0.35);
    }
    for (halo, mut at) in &mut halos {
        at.translation.y = ORB_BASE_Y + (t * 2.3 + halo.0).sin() * 0.14;
        at.rotation = Quat::from_rotation_z(t * 1.1 + halo.0) * Quat::from_rotation_x(1.1);
    }
    for (arch_light, mut light) in &mut lights {
        let pulse = 0.92 + 0.08 * (t * 3.1 + arch_light.phase).sin();
        light.intensity = if arch_light.open {
            (95_000.0 + 185_000.0 * lamp) * pulse
        } else {
            70_000.0 * lamp * pulse
        };
    }
}
