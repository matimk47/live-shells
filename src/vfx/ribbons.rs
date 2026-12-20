//! Tapered glowing ribbon trails behind shells and crisp ground-plane recall preview ribbons.

use std::collections::VecDeque;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::shell::ShellState;

use crate::mesh::Brush;
use crate::session::Session;
use crate::style::{Style, color};

/// Height of flying shell trails.
const TRAIL_HEIGHT: f32 = 0.6;
/// Height of recall preview ribbons just above the sand.
const PREVIEW_HEIGHT: f32 = 0.065;
/// Seconds a shell trail point stays visible.
const TRAIL_LIFE: f32 = 0.34;
const RECALL_TRAIL_LIFE: f32 = 0.42;
const MAX_SAMPLES: usize = 48;
/// Minimum world distance before pushing a fresh trail node.
const SAMPLE_STEP: f32 = 0.10;

#[derive(Clone, Copy)]
struct Sample {
    pos: Vec2,
    age: f32,
}

#[derive(Default)]
struct Trail {
    samples: VecDeque<Sample>,
    color: LinearRgba,
    recalling: bool,
    hot: bool,
}

#[derive(Resource, Default)]
struct Trails {
    shells: Vec<Trail>,
    last_layout: Option<u32>,
}

#[derive(Component)]
struct RibbonMesh;

#[derive(Component)]
struct GlowRibbonMesh;

#[derive(Resource)]
struct RibbonTargets {
    paint: Handle<Mesh>,
    glow: Handle<Mesh>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Trails>()
        .add_systems(Startup, setup)
        .add_systems(Update, draw);
}

fn setup(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let paint = meshes.add(Brush::default().mesh());
    let glow = meshes.add(Brush::default().mesh());
    commands.spawn((
        RibbonMesh,
        Mesh3d(paint.clone()),
        MeshMaterial3d(style.paint.clone()),
        NotShadowCaster,
    ));
    commands.spawn((
        GlowRibbonMesh,
        Mesh3d(glow.clone()),
        MeshMaterial3d(style.glow.clone()),
        NotShadowCaster,
    ));
    commands.insert_resource(RibbonTargets { paint, glow });
}

fn hdr(base: LinearRgba, gain: f32, alpha: f32) -> LinearRgba {
    LinearRgba::new(base.red * gain, base.green * gain, base.blue * gain, alpha)
}

fn draw(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    targets: Res<RibbonTargets>,
    mut trails: ResMut<Trails>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paint_brush: Local<Brush>,
    mut glow_brush: Local<Brush>,
    mut empty: Local<(bool, bool)>,
    mut outer: Local<Vec<(Vec3, f32, LinearRgba)>>,
    mut core: Local<Vec<(Vec3, f32, LinearRgba)>>,
) {
    let game = &session.game;
    let dt = time.delta_secs();
    let alpha = fixed.overstep_fraction();
    let elapsed = time.elapsed_secs();

    if trails.last_layout != Some(session.layout) || trails.shells.len() != game.shells.len() {
        trails.last_layout = Some(session.layout);
        trails.shells.clear();
        trails.shells.resize_with(game.shells.len(), Trail::default);
    }

    paint_brush.clear();
    glow_brush.clear();

    let gold = LinearRgba::from(Color::srgb(1.0, 0.82, 0.36));
    let recall_col = LinearRgba::from(style.recall_color);
    let default_shell = LinearRgba::from(style.shell_color);
    let white = LinearRgba::WHITE;

    for (i, (shell, kit)) in game.shells.iter().zip(&game.kits).enumerate() {
        let trail = &mut trails.shells[i];
        let life = if trail.recalling {
            RECALL_TRAIL_LIFE
        } else {
            TRAIL_LIFE
        };
        for sample in &mut trail.samples {
            sample.age += dt;
        }
        while trail.samples.front().is_some_and(|s| s.age >= life) {
            trail.samples.pop_front();
        }

        let flying = matches!(shell.state, ShellState::Flying | ShellState::Recalling);
        if flying {
            let pos = shell.prev_pos.lerp(shell.pos, alpha);
            let push = trail
                .samples
                .back()
                .is_none_or(|last| last.pos.distance(pos) >= SAMPLE_STEP);
            if push {
                if trail.samples.len() == MAX_SAMPLES {
                    trail.samples.pop_front();
                }
                trail.samples.push_back(Sample { pos, age: 0.0 });
            }
            trail.recalling = shell.state == ShellState::Recalling;
            trail.hot = shell.supercharged || shell.overdrive || shell.heat > 0.0;
            trail.color = if trail.hot {
                gold
            } else if trail.recalling {
                recall_col
            } else {
                kit.color
                    .map_or(default_shell, |rgb| color(rgb).to_linear())
            };
        }

        if trail.samples.len() >= 2 {
            let life = if trail.recalling {
                RECALL_TRAIL_LIFE
            } else {
                TRAIL_LIFE
            };
            let head_width = if trail.recalling {
                0.62
            } else if trail.hot {
                0.60
            } else {
                0.48
            };
            outer.clear();
            core.clear();
            for sample in &trail.samples {
                let fresh = (1.0 - sample.age / life).clamp(0.0, 1.0);
                let taper = fresh * fresh;
                let p = Vec3::new(sample.pos.x, TRAIL_HEIGHT, sample.pos.y);
                outer.push((
                    p,
                    head_width * 1.5 * taper,
                    trail.color.with_alpha(fresh * 0.55),
                ));
                core.push((
                    p + Vec3::Y * 0.02,
                    head_width * 0.34 * taper,
                    hdr(trail.color.mix(&white, 0.6), 2.2 * fresh + 0.4, fresh),
                ));
            }
            // Pin tip smoothly to the live interpolated shell position.
            if flying {
                let tip = shell.prev_pos.lerp(shell.pos, alpha);
                let p = Vec3::new(tip.x, TRAIL_HEIGHT, tip.y);
                outer.push((p, head_width * 1.5, trail.color.with_alpha(0.62)));
                core.push((
                    p + Vec3::Y * 0.02,
                    head_width * 0.36,
                    hdr(trail.color.mix(&white, 0.6), 2.6, 1.0),
                ));
            }
            glow_brush.ribbon(&outer);
            glow_brush.ribbon(&core);
        }
    }

    // Ground-plane recall preview ribbons.
    if game.recall_held {
        let player = game.player.prev_pos.lerp(game.player.pos, alpha);
        let pulse = 0.9 + 0.1 * (elapsed * 10.0).sin();
        let hot_col = recall_col.mix(&LinearRgba::new(0.95, 0.16, 0.06, 1.0), 0.35);
        for mut line in game.recall_preview() {
            if let Some(end) = line.path.last_mut() {
                *end = player;
            }
            if line.path.len() < 2 {
                continue;
            }
            if line.hot {
                let halo: Vec<_> = line
                    .path
                    .iter()
                    .map(|p| {
                        (
                            Vec3::new(p.x, PREVIEW_HEIGHT, p.y),
                            0.44 * pulse,
                            hot_col.with_alpha(0.88),
                        )
                    })
                    .collect();
                let core: Vec<_> = line
                    .path
                    .iter()
                    .map(|p| {
                        (
                            Vec3::new(p.x, PREVIEW_HEIGHT + 0.015, p.y),
                            0.14 * pulse,
                            white.with_alpha(0.95),
                        )
                    })
                    .collect();
                let bloom_core: Vec<_> = line
                    .path
                    .iter()
                    .map(|p| {
                        (
                            Vec3::new(p.x, PREVIEW_HEIGHT + 0.02, p.y),
                            0.20 * pulse,
                            hdr(recall_col.mix(&white, 0.5), 1.4, 0.85),
                        )
                    })
                    .collect();
                paint_brush.ribbon(&halo);
                paint_brush.ribbon(&core);
                glow_brush.ribbon(&bloom_core);
                draw_flow_chevrons(
                    &mut paint_brush,
                    &line.path,
                    elapsed,
                    hot_col.with_alpha(0.95),
                );
            } else {
                let faint: Vec<_> = line
                    .path
                    .iter()
                    .map(|p| {
                        (
                            Vec3::new(p.x, PREVIEW_HEIGHT, p.y),
                            0.13,
                            recall_col.with_alpha(0.55),
                        )
                    })
                    .collect();
                paint_brush.ribbon(&faint);
            }
        }
    }

    if !(paint_brush.is_empty() && empty.0)
        && let Some(mut mesh) = meshes.get_mut(&targets.paint)
    {
        empty.0 = paint_brush.swap_into(&mut mesh);
    }
    if !(glow_brush.is_empty() && empty.1)
        && let Some(mut mesh) = meshes.get_mut(&targets.glow)
    {
        empty.1 = glow_brush.swap_into(&mut mesh);
    }
}

/// Animated chevrons sliding along a hot recall preview path toward the skater.
fn draw_flow_chevrons(brush: &mut Brush, path: &[Vec2], elapsed: f32, color: LinearRgba) {
    let spacing = 2.4;
    let speed = 5.5;
    let mut travelled = 0.0;
    for leg in path.windows(2) {
        let a = leg[0];
        let b = leg[1];
        let delta = b - a;
        let len = delta.length();
        if len < 0.05 {
            continue;
        }
        let dir = delta / len;
        let side = dir.perp();
        let phase = (elapsed * speed) % spacing;
        let first = ((travelled / spacing).floor() * spacing + phase).max(travelled);
        let mut d = first;
        while d < travelled + len {
            let t = (d - travelled) / len;
            let p = a.lerp(b, t);
            let tip = p + dir * 0.42;
            let back = p - dir * 0.22;
            let arm = 0.44;
            let y = PREVIEW_HEIGHT + 0.025;
            let left = back + side * arm;
            let right = back - side * arm;
            brush.quad(
                [
                    Vec3::new(left.x, y, left.y),
                    Vec3::new(tip.x, y, tip.y),
                    Vec3::new(tip.x - dir.x * 0.16, y, tip.y - dir.y * 0.16),
                    Vec3::new(left.x - dir.x * 0.16, y, left.y - dir.y * 0.16),
                ],
                [color; 4],
            );
            brush.quad(
                [
                    Vec3::new(right.x, y, right.y),
                    Vec3::new(tip.x, y, tip.y),
                    Vec3::new(tip.x - dir.x * 0.16, y, tip.y - dir.y * 0.16),
                    Vec3::new(right.x - dir.x * 0.16, y, right.y - dir.y * 0.16),
                ],
                [color; 4],
            );
            d += spacing;
        }
        travelled += len;
    }
}
