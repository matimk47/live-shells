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
use crate::shading::Surface;
use crate::style::{Style, Tints, outline};

/// Visual size is a little generous for reading from a couch.
const VISUAL_RADIUS: f32 = tune::RADIUS * 1.15;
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
    /// Ordinary and next-to-fire looks.
    normal: Handle<Surface>,
    bright: Handle<Surface>,
}

#[derive(Component)]
struct ContactShadow {
    index: usize,
}

/// Preview rays that cross something are drawn heavier.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct HotLines;

pub fn plugin(app: &mut App) {
    app.init_gizmo_group::<HotLines>()
        .add_systems(Startup, configure_lines)
        .add_systems(Update, (match_clip, animate, preview).chain());
}

fn configure_lines(mut store: ResMut<GizmoConfigStore>) {
    // Hairlines vanish from couch distance on a high-resolution screen.
    store.config_mut::<DefaultGizmoConfigGroup>().0.line.width = 3.0;
    store.config_mut::<HotLines>().0.line.width = 7.0;
}

fn match_clip(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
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
        let bright = kit.color.map_or_else(
            || style.shell_next.clone(),
            |rgb| tints.get(&mut materials, rgb, 14),
        );
        let behavior = content
            .0
            .shell_def(&kit.id)
            .map_or("", |def| def.behavior_id.as_str());
        let ball = Mesh::from(Sphere::new(VISUAL_RADIUS));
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
        let view = commands
            .spawn((
                ShellView {
                    index,
                    offset: Vec2::ZERO,
                    size,
                    normal: normal.clone(),
                    bright,
                },
                MeshMaterial3d(normal.clone()),
                Transform::default(),
            ))
            .id();
        outline(&mut commands, &mut meshes, &style, view, &core);
        commands.entity(view).insert(Mesh3d(meshes.add(core)));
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
    style: Res<Style>,
    mut views: Query<
        (&mut ShellView, &mut Transform, &mut MeshMaterial3d<Surface>),
        Without<ContactShadow>,
    >,
    mut shadows: Query<(&ContactShadow, &mut Transform), Without<ShellView>>,
) {
    let game = &session.game;
    let alpha = fixed.overstep_fraction();
    let player = game.player.prev_pos.lerp(game.player.pos, alpha);
    let next = game.next_shell();
    let elapsed = time.elapsed_secs();
    let ease = 1.0 - (-ORBIT_EASE * time.delta_secs()).exp();

    let mut placed = vec![Vec2::ZERO; game.shells.len()];
    for (mut view, mut transform, mut material) in &mut views {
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
                    1.7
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

        material.0 = if shell.supercharged || shell.overdrive || shell.heat > 0.0 {
            style.gold.clone()
        } else if matches!(shell.state, ShellState::Recalling) {
            style.recall.clone()
        } else if is_next {
            view.bright.clone()
        } else {
            view.normal.clone()
        };
    }
    for (shadow, mut transform) in &mut shadows {
        if let Some(position) = placed.get(shadow.index) {
            transform.translation = Vec3::new(position.x, 0.02, position.y);
        }
    }
}

fn preview(
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut gizmos: Gizmos,
    mut hot: Gizmos<HotLines>,
) {
    let game = &session.game;
    if !game.recall_held {
        return;
    }
    let player = game
        .player
        .prev_pos
        .lerp(game.player.pos, fixed.overstep_fraction());
    for mut line in game.recall_preview() {
        // The far end follows the skater smoothly between steps.
        if let Some(end) = line.path.last_mut() {
            *end = player;
        }
        let points = line.path.into_iter().map(|p| Vec3::new(p.x, 0.06, p.y));
        if line.hot {
            hot.linestrip(points, style.recall_color);
        } else {
            gizmos.linestrip(points, style.recall_color.with_alpha(0.65));
        }
    }
}
