//! Shell views: the orbiting clip, shells in the arena, contact shadows and recall preview.
//! Behaviour hooks arrive in Phase 2.

use bevy::prelude::*;
use sim::shell::ShellState;
use sim::tuning::shell as tune;

use crate::session::Session;
use crate::style::Style;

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
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    views: Query<Entity, Or<(With<ShellView>, With<ContactShadow>)>>,
    mut built: Local<usize>,
) {
    let size = session.game.shells.len();
    if *built == size {
        return;
    }
    *built = size;
    for view in &views {
        commands.entity(view).despawn();
    }
    let core = meshes.add(Sphere::new(VISUAL_RADIUS));
    let disc = meshes.add(Circle::new(VISUAL_RADIUS * 0.9));
    for index in 0..size {
        commands.spawn((
            ShellView {
                index,
                offset: Vec2::ZERO,
            },
            Mesh3d(core.clone()),
            MeshMaterial3d(style.shell.clone()),
            Transform::default(),
        ));
        commands.spawn((
            ContactShadow { index },
            Mesh3d(disc.clone()),
            MeshMaterial3d(style.contact_shadow.clone()),
            Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        ));
    }
}

fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut views: Query<
        (
            &mut ShellView,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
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
        transform.scale = Vec3::splat(scale);
        placed[view.index] = position;

        material.0 = if shell.supercharged || shell.overdrive {
            style.gold.clone()
        } else if matches!(shell.state, ShellState::Recalling) {
            style.recall.clone()
        } else if is_next {
            style.shell_next.clone()
        } else {
            style.shell.clone()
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
    for line in game.recall_preview() {
        let from = Vec3::new(line.from.x, 0.06, line.from.y);
        let to = Vec3::new(player.x, 0.06, player.y);
        if line.hot {
            hot.line(from, to, style.recall_color);
        } else {
            gizmos.line(from, to, style.recall_color.with_alpha(0.65));
        }
    }
}
