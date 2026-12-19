//! Shell views: the orbiting clip, shells in the arena, contact shadows and recall preview.
//! Each kind of shell has its own colour, size and silhouette.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::prelude::*;
use sim::shell::ShellState;
use sim::tuning::shell as tune;

use crate::GameContent;
use crate::entities::rock;
use crate::session::Session;
use crate::shading::{EditionKind, EditionMat, Surface, make_edition_mat};
use crate::style::{Style, Tints};
use crate::vfx::Glows;

/// Visual size is a little generous for reading from a couch.
const VISUAL_RADIUS: f32 = tune::RADIUS;
const HOVER: f32 = 0.6;
const ORBIT_RADIUS: f32 = 1.15;
const ORBIT_RATE: f32 = 1.8;
const MUZZLE_DISTANCE: f32 = 1.05;
/// How quickly an orbiting shell eases to its slot.
const ORBIT_EASE: f32 = 18.0;

#[derive(Component)]
struct ShellView {
    index: usize,
    /// Position relative to the skater, eased while the shell orbits.
    offset: Vec2,
    /// Size from the shell's mass.
    size: f32,
    /// Base intensity for the Balatro edition shader.
    base_intensity: f32,
    /// Base edition variant.
    base_kind: EditionKind,
    /// Edition shader material animated smoothly on idle / next-to-fire / supercharged.
    edition: Handle<EditionMat>,
    /// Own dynamic point light so flying/resting shells illuminate nearby stone and walls.
    light: Entity,
    base_color: Color,
}

#[derive(Component)]
struct ContactShadow {
    index: usize,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, configure_lines)
        .add_systems(Update, (match_clip, animate).chain());
}

fn configure_lines(mut store: ResMut<GizmoConfigStore>) {
    // Hairlines vanish from couch distance on a high-resolution screen.
    store.config_mut::<DefaultGizmoConfigGroup>().0.line.width = 3.0;
}

fn edition_for_behavior(behavior: &str) -> (EditionKind, f32) {
    match behavior {
        "prism" => (EditionKind::Polychrome, 1.05),
        "arc" => (EditionKind::Polychrome, 0.85),
        "tether" => (EditionKind::Holographic, 1.05),
        "vortex" => (EditionKind::Negative, 1.10),
        "heavy_slug" => (EditionKind::Foil, 0.90),
        _ => (EditionKind::Foil, 0.72),
    }
}

#[allow(clippy::too_many_arguments)]
fn match_clip(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    views: Query<Entity, Or<(With<ShellView>, With<ContactShadow>)>>,
    mut built: Local<Vec<Arc<str>>>,
) {
    let kits = &session.game.kits;
    if built.iter().eq(kits.iter().map(|k| &k.id)) {
        return;
    }
    *built = kits.iter().map(|k| k.id.clone()).collect();
    for view in &views {
        commands.entity(view).despawn();
    }
    let disc = meshes.add(Circle::new(VISUAL_RADIUS * 0.9));
    for (index, (kit, shell)) in kits.iter().zip(&session.game.shells).enumerate() {
        let normal = kit.color.map_or_else(
            || style.shell.clone(),
            |rgb| tints.get(&mut materials, rgb, 7),
        );
        let behavior = content
            .0
            .shell_def(&kit.id)
            .map_or("", |def| def.behavior_id.as_str());
        let (kind, base_intensity) = edition_for_behavior(behavior);
        let base_col = kit
            .color
            .map(|rgb| Color::srgb_u8(rgb[0], rgb[1], rgb[2]))
            .unwrap_or(style.shell_color);
        let edition = editions.add(make_edition_mat(
            base_col,
            LinearRgba::from(base_col) * 0.85,
            0.16,
            0.55,
            kind,
            base_intensity,
            index as f32 * 0.28,
        ));
        // Few enough faces that each one reads as a cut.
        let ball = Sphere::new(VISUAL_RADIUS)
            .mesh()
            .ico(1)
            .expect("one subdivision is well within limits");
        let core = match behavior {
            "heavy_slug" => rock(VISUAL_RADIUS, 7),
            // A cut gem.
            "prism" => Sphere::new(VISUAL_RADIUS * 1.15)
                .mesh()
                .ico(0)
                .expect("no subdivision is always valid")
                .with_duplicated_vertices()
                .with_computed_flat_normals(),
            "arc" => ball.scaled_by(Vec3::new(1.2, 0.55, 1.2)),
            _ => ball,
        };
        // A band marks the shells that act on things around them.
        let band = match behavior {
            "tether" => Some((0.0, VISUAL_RADIUS * 1.25)),
            "vortex" => Some((FRAC_PI_2 * 0.35, VISUAL_RADIUS * 1.55)),
            _ => None,
        };
        let size = shell.stats.mass.clamp(0.5, 4.0).powf(0.22);
        let light = commands
            .spawn((
                PointLight {
                    color: base_col,
                    intensity: 42_000.0,
                    range: 8.5,
                    radius: 0.25,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::default(),
            ))
            .id();
        let view = commands
            .spawn((
                ShellView {
                    index,
                    offset: Vec2::ZERO,
                    size,
                    base_intensity,
                    base_kind: kind,
                    edition: edition.clone(),
                    light,
                    base_color: base_col,
                },
                Mesh3d(meshes.add(core)),
                MeshMaterial3d(edition),
                Transform::default(),
            ))
            .add_child(light)
            .id();
        // Sleek fine brass collar around every precision shell.
        if behavior != "tether" && behavior != "vortex" {
            let collar = commands
                .spawn((
                    Mesh3d(meshes.add(Torus::new(VISUAL_RADIUS * 0.96, VISUAL_RADIUS * 1.07))),
                    MeshMaterial3d(style.brass.clone()),
                ))
                .id();
            commands.entity(view).add_child(collar);
        }
        if let Some((tilt, radius)) = band {
            let ring = commands
                .spawn((
                    Mesh3d(meshes.add(Torus::new(radius - 0.05, radius + 0.03))),
                    MeshMaterial3d(normal.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(tilt)),
                ))
                .id();
            commands.entity(view).add_child(ring);
        }
        commands.spawn((
            ContactShadow { index },
            Mesh3d(disc.clone()),
            MeshMaterial3d(style.contact_shadow.clone()),
            Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ));
    }
}

fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    day_cycle: Res<crate::style::DayCycle>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut views: Query<(&mut ShellView, &mut Transform), Without<ContactShadow>>,
    mut shadows: Query<(&ContactShadow, &mut Transform), Without<ShellView>>,
    mut lights: Query<&mut PointLight>,
    mut glows: ResMut<Glows>,
) {
    let game = &session.game;
    let alpha = fixed.overstep_fraction();
    let player = game.player.prev_pos.lerp(game.player.pos, alpha);
    let next = game.next_shell();
    let elapsed = time.elapsed_secs();
    let ease = 1.0 - (-ORBIT_EASE * time.delta_secs()).exp();
    let night_boost = 1.0 + (1.0 - day_cycle.daylight) * 0.95;

    let mut placed = vec![Vec2::ZERO; game.shells.len()];
    for (mut view, mut transform) in &mut views {
        let Some(shell) = game.shells.get(view.index) else {
            continue;
        };
        let is_next = next == Some(view.index);
        let mut scale = 1.0;
        let position = match shell.state {
            ShellState::Idle | ShellState::Caught => {
                let goal = if is_next {
                    game.player.aim * MUZZLE_DISTANCE
                } else {
                    let turn = view.index as f32 / game.shells.len() as f32;
                    Vec2::from_angle(elapsed * ORBIT_RATE + turn * std::f32::consts::TAU)
                        * ORBIT_RADIUS
                };
                scale = if shell.state == ShellState::Caught {
                    1.35
                } else if is_next {
                    1.0
                } else {
                    0.7
                };
                // Eased relative to the skater, so the clip never trails behind.
                view.offset = view.offset.lerp(goal, ease);
                player + view.offset
            }
            _ => {
                let out = shell.prev_pos.lerp(shell.pos, alpha);
                view.offset = (out - player).clamp_length_max(ORBIT_RADIUS);
                out
            }
        };
        let height = match shell.state {
            ShellState::Sitting => HOVER + (elapsed * 3.0 + view.index as f32).sin() * 0.08,
            _ => HOVER,
        };
        transform.translation = Vec3::new(position.x, height, position.y);
        transform.scale = Vec3::splat(scale * view.size);
        placed[view.index] = position;

        let (tint, strength) = if shell.supercharged || shell.overdrive || shell.heat > 0.0 {
            (LinearRgba::from(Color::srgb(1.0, 0.72, 0.22)), 1.5)
        } else if matches!(shell.state, ShellState::Recalling) {
            (LinearRgba::from(Color::srgb(1.0, 0.45, 0.22)), 1.3)
        } else if shell.is_out() || is_next {
            (LinearRgba::from(view.base_color), 1.0)
        } else {
            (LinearRgba::from(view.base_color), 0.5)
        };
        let reach = scale * view.size;
        glows.air(transform.translation, 1.15 * reach, tint, 0.5 * strength);
        glows.floor(position, 2.0 * reach, tint, 0.14 * strength);

        if let Some(mut mat) = editions.get_mut(&view.edition) {
            if shell.supercharged || shell.overdrive || shell.heat > 0.0 {
                // Supercharged shells blaze golden Polychrome iridescent!
                mat.base.emissive = LinearRgba::new(1.8, 1.35, 0.35, 1.0);
                mat.extension.data.params.x = EditionKind::Polychrome.index();
                mat.extension.data.params.y = 1.75;
            } else if matches!(shell.state, ShellState::Recalling) {
                mat.base.emissive = LinearRgba::new(1.6, 0.65, 0.35, 1.0);
                mat.extension.data.params.x = EditionKind::Holographic.index();
                mat.extension.data.params.y = 1.55;
            } else {
                mat.base.emissive =
                    LinearRgba::from(mat.base.base_color) * if is_next { 0.9 } else { 0.5 };
                mat.extension.data.params.x = view.base_kind.index();
                mat.extension.data.params.y = if is_next {
                    view.base_intensity * 1.4
                } else {
                    view.base_intensity
                };
            }
        }
        if let Ok(mut light) = lights.get_mut(view.light) {
            let (col, base_lm, range) = if shell.supercharged || shell.overdrive || shell.heat > 0.0
            {
                (Color::srgb(1.0, 0.78, 0.28), 115_000.0, 10.5)
            } else if matches!(shell.state, ShellState::Recalling) {
                (Color::srgb(1.0, 0.48, 0.26), 95_000.0, 9.5)
            } else if shell.is_out() {
                (view.base_color, 72_000.0, 8.8)
            } else if is_next {
                (view.base_color, 62_000.0, 8.0)
            } else {
                (view.base_color, 34_000.0, 6.5)
            };
            light.color = col;
            light.intensity = base_lm * night_boost;
            light.range = range;
        }
    }
    for (shadow, mut transform) in &mut shadows {
        if let Some(position) = placed.get(shadow.index) {
            transform.translation = Vec3::new(position.x, 0.02, position.y);
        }
    }
}
