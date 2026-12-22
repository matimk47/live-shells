//! Shell views: the orbiting clip, shells in the arena, contact shadows and recall preview.
//! Each kind of shell has its own colour, size and silhouette.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::prelude::*;
use sim::shell::{MAX_WILL, ShellState};
use sim::tuning::shell as tune;

use crate::GameContent;
use crate::mesh::{arc, profile};
use crate::session::{Session, gate_sink};
use crate::shading::{EditionKind, EditionMat, make_edition_mat};
use crate::style::Style;
use crate::vfx::Glows;

/// Visual size is a little generous for reading from a couch.
const VISUAL_RADIUS: f32 = tune::RADIUS;
const HOVER: f32 = 0.6;
const ORBIT_RADIUS: f32 = 1.15;
const ORBIT_RATE: f32 = 1.8;
const MUZZLE_DISTANCE: f32 = 0.92;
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

/// The same cuts and frames are used in hand, in flight and above a door.
/// Keep a generous coloured centre even when the frame is seen edge-on.
pub(crate) fn model(behavior: &str, radius: f32) -> (Mesh, Mesh) {
    use std::f32::consts::PI;
    let ball = || {
        profile(
            10,
            &[
                (-0.94, 0.28),
                (-0.62, 0.76),
                (0.0, 1.0),
                (0.62, 0.76),
                (0.94, 0.28),
            ],
        )
    };
    let (core, rim) = match behavior {
        "heavy_slug" => (
            profile(8, &[(-0.81, 0.69), (-0.53, 1.0), (0.53, 1.0), (0.81, 0.69)]),
            arc(8, PI, 0.81, 1.08, 0.44),
        ),
        "prism" => (
            profile(3, &[(-0.92, 0.0), (-0.28, 1.27), (0.29, 1.27), (0.96, 0.0)]),
            arc(3, PI, 1.14, 1.43, 0.19),
        ),
        "arc" => (
            profile(12, &[(-0.51, 0.45), (0.0, 1.24), (0.51, 0.45)]),
            arc(12, PI, 0.91, 1.28, 0.15),
        ),
        "tether" => {
            let mut cuffs = arc(8, PI, 0.78, 1.13, 0.19).translated_by(Vec3::Y * 0.39);
            cuffs
                .merge(&arc(8, PI, 0.78, 1.13, 0.19).translated_by(Vec3::NEG_Y * 0.39))
                .unwrap();
            (
                profile(
                    8,
                    &[(-0.96, 0.28), (-0.51, 0.98), (0.51, 0.98), (0.96, 0.28)],
                ),
                cuffs.rotated_by(Quat::from_rotation_z(1.05)),
            )
        }
        "vortex" => (
            profile(8, &[(-0.86, 0.0), (0.0, 0.86), (0.86, 0.0)]),
            arc(12, PI, 1.08, 1.48, 0.21).rotated_by(Quat::from_rotation_z(0.55)),
        ),
        "curved_recall" => (
            ball().scaled_by(Vec3::splat(0.82)),
            arc(10, PI * 0.71, 0.96, 1.36, 0.29),
        ),
        _ => (
            ball(),
            arc(10, PI, 0.91, 1.06, 0.165).rotated_by(Quat::from_rotation_z(-0.62)),
        ),
    };
    (
        core.scaled_by(Vec3::splat(radius)),
        rim.scaled_by(Vec3::splat(radius)),
    )
}

pub(crate) fn edition_for_behavior(behavior: &str) -> (EditionKind, f32) {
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
    mut meshes: ResMut<Assets<Mesh>>,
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
        let (core, rim) = model(behavior, VISUAL_RADIUS);
        let size = visual_scale(shell.stats.mass);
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
        commands
            .entity(view)
            .with_child((Mesh3d(meshes.add(rim)), MeshMaterial3d(style.brass.clone())));
        commands.spawn((
            ContactShadow { index },
            Mesh3d(disc.clone()),
            MeshMaterial3d(style.contact_shadow.clone()),
            Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ));
    }
}

pub(crate) fn visual_scale(mass: f32) -> f32 {
    mass.clamp(0.5, 4.0).powf(0.22)
}

/// The primed shell and the skater's open palms rise together.
pub(crate) fn suspension(time: f32) -> f32 {
    0.115 + (time * 2.7).sin() * 0.09
}

fn animate(
    skater_time: Res<Time<crate::player::SkaterClock>>,
    mirror: crate::ui::Mirror,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    day_cycle: Res<crate::style::DayCycle>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut views: Query<(&mut ShellView, &mut Transform), Without<ContactShadow>>,
    mut shadows: Query<(&ContactShadow, &mut Transform), Without<ShellView>>,
    mut lights: Query<&mut PointLight>,
    mut glows: ResMut<Glows>,
    mut placed: Local<Vec<Vec2>>,
) {
    let game = &session.game;
    let alpha = fixed.overstep_fraction();
    let player = game.player.prev_pos.lerp(game.player.pos, alpha);
    let next = game.up_next();
    let elapsed = time.elapsed_secs();
    let ease = 1.0 - (-ORBIT_EASE * time.delta_secs()).exp();
    let night_boost = 1.0 + (1.0 - day_cycle.daylight) * 0.95;
    // The clip goes into a courtyard door with the skater.
    let held = if mirror.open(&session) {
        0.
    } else {
        (1.0 - gate_sink(session.run.transition) * 1.6).max(0.0)
    };

    placed.clear();
    placed.resize(game.shells.len(), Vec2::ZERO);
    for (mut view, mut transform) in &mut views {
        let Some(shell) = game.shells.get(view.index) else {
            continue;
        };
        let is_next = next == Some(view.index);
        // The telepathic style has one shell at a time; the rest are what it will turn into.
        let held = if game.tunables.telepathy && !is_next && !shell.is_out() {
            0.0
        } else {
            held
        };
        let scale;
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
                // Swells with every well-timed order.
                scale = 1.0 + 0.16 * shell.will.min(MAX_WILL) as f32;
                let out = shell.prev_pos.lerp(shell.pos, alpha);
                view.offset = (out - player).clamp_length_max(ORBIT_RADIUS);
                out
            }
        };
        let height = match shell.state {
            ShellState::Idle if is_next => HOVER + suspension(skater_time.elapsed_secs()),
            ShellState::Sitting => HOVER + (elapsed * 3.0 + view.index as f32).sin() * 0.08,
            _ => HOVER,
        };
        transform.translation = Vec3::new(position.x, height, position.y);
        transform.scale = Vec3::splat(scale * view.size * held);
        transform.rotation =
            Quat::from_rotation_y(elapsed * 1.65 + view.index as f32) * Quat::from_rotation_x(0.35);
        placed[view.index] = position;

        let (tint, strength) = if shell.is_hot() {
            (LinearRgba::from(Color::srgb(1.0, 0.72, 0.22)), 1.5)
        } else if matches!(shell.state, ShellState::Recalling) {
            (LinearRgba::from(Color::srgb(1.0, 0.45, 0.22)), 1.3)
        } else if shell.is_out() || is_next {
            (LinearRgba::from(view.base_color), 1.0)
        } else {
            (LinearRgba::from(view.base_color), 0.5)
        };
        let reach = scale * view.size * held;
        glows.air(transform.translation, 1.15 * reach, tint, 0.5 * strength);
        glows.floor(position, 2.0 * reach, tint, 0.14 * strength);

        let (emissive, kind, intensity) = if shell.is_hot() {
            (
                LinearRgba::new(1.8, 1.35, 0.35, 1.0)
                    * (1.0 + 0.3 * shell.will.min(MAX_WILL) as f32),
                EditionKind::Polychrome.index(),
                1.75,
            )
        } else if matches!(shell.state, ShellState::Recalling) {
            (
                LinearRgba::new(1.6, 0.65, 0.35, 1.0),
                EditionKind::Holographic.index(),
                1.55,
            )
        } else {
            (
                LinearRgba::from(view.base_color) * if is_next { 0.9 } else { 0.5 },
                view.base_kind.index(),
                if is_next {
                    view.base_intensity * 1.4
                } else {
                    view.base_intensity
                },
            )
        };
        let mat_dirty = editions.get(&view.edition).is_some_and(|m| {
            m.base.emissive != emissive
                || m.extension.data.params.x != kind
                || m.extension.data.params.y != intensity
        });
        if mat_dirty && let Some(mut mat) = editions.get_mut(&view.edition) {
            mat.base.emissive = emissive;
            mat.extension.data.params.x = kind;
            mat.extension.data.params.y = intensity;
        }
        if let Ok(mut light) = lights.get_mut(view.light) {
            let (col, base_lm, range) = if shell.is_hot() {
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
            let wanted_lm = base_lm * night_boost * held;
            if light.color != col {
                light.color = col;
            }
            if (light.intensity - wanted_lm).abs() > 25.0
                || (wanted_lm == 0.0 && light.intensity != 0.0)
            {
                light.intensity = wanted_lm;
            }
            if light.range != range {
                light.range = range;
            }
        }
    }
    for (shadow, mut transform) in &mut shadows {
        if let Some(position) = placed.get(shadow.index) {
            transform.translation = Vec3::new(position.x, 0.02, position.y);
            transform.scale = Vec3::splat(held);
        }
    }
}
