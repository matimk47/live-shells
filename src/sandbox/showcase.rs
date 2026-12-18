//! Miniature pedestals on the sandbox floor, each running its item's `demo_behavior` for real.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use sim::pedestal::{Pedestal, STAGE_HALF};
use sim::shell::ShellState;

use super::Sandbox;
use crate::GameContent;
use crate::entities::draw_mark;
use crate::style::{Style, color};

/// Stage metres to room metres.
const SCALE: f32 = 0.36;

/// Which pedestals are on show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Off,
    /// The shell and mod the menu is showing.
    Selected,
    All,
}

impl Show {
    pub fn turned(self, step: isize) -> Self {
        const ORDER: [Show; 3] = [Show::Off, Show::Selected, Show::All];
        let at = ORDER.iter().position(|&s| s == self).unwrap_or(0);
        ORDER[super::wrap(at, step, ORDER.len())]
    }
}

struct Plinth {
    pedestal: Pedestal,
    at: Vec2,
}

/// The running pedestals, and what they were built for.
#[derive(Resource, Default)]
struct Showcase {
    plinths: Vec<Plinth>,
    built: Option<(Show, usize, usize)>,
}

/// The dark disc under a pedestal.
#[derive(Component)]
struct Base;

pub fn plugin(app: &mut App) {
    app.init_resource::<Showcase>()
        .add_systems(Update, (arrange, draw).chain())
        .add_systems(FixedUpdate, step);
}

fn arrange(
    mut commands: Commands,
    sandbox: Res<Sandbox>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut showcase: ResMut<Showcase>,
    mut meshes: ResMut<Assets<Mesh>>,
    bases: Query<Entity, With<Base>>,
) {
    let show = if sandbox.active {
        sandbox.show
    } else {
        Show::Off
    };
    let (shell, fitting) = match show {
        Show::Selected => (sandbox.shell, sandbox.fitting),
        _ => (0, 0),
    };
    if showcase.built == Some((show, shell, fitting)) {
        return;
    }
    showcase.built = Some((show, shell, fitting));
    showcase.plinths.clear();
    for base in &bases {
        commands.entity(base).despawn();
    }
    let catalog = &content.0;
    let c = &catalog.content;
    let mut wanted: Vec<(Option<Pedestal>, Vec2)> = Vec::new();
    match show {
        Show::Off => {}
        Show::Selected => {
            if let Some(def) = c.shells.get(shell) {
                wanted.push((Pedestal::shell(catalog, &def.id), Vec2::new(-4.0, -8.5)));
            }
            if let Some(def) = c.mods.get(fitting) {
                wanted.push((Pedestal::modifier(catalog, &def.id), Vec2::new(4.0, -8.5)));
            }
        }
        Show::All => {
            let row = |count: usize, i: usize, z: f32| {
                Vec2::new((i as f32 - (count as f32 - 1.0) / 2.0) * 3.9, z)
            };
            for (i, def) in c.shells.iter().enumerate() {
                let at = row(c.shells.len(), i, -8.8);
                wanted.push((Pedestal::shell(catalog, &def.id), at));
            }
            for (i, def) in c.mods.iter().enumerate() {
                let at = row(c.mods.len(), i, 6.0);
                wanted.push((Pedestal::modifier(catalog, &def.id), at));
            }
        }
    }
    for (pedestal, at) in wanted {
        let Some(pedestal) = pedestal else { continue };
        commands.spawn((
            Base,
            Mesh3d(meshes.add(Circle::new(STAGE_HALF * SCALE * 1.15))),
            MeshMaterial3d(style.ink.clone()),
            Transform::from_xyz(at.x, 0.03, at.y).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ));
        showcase.plinths.push(Plinth { pedestal, at });
    }
}

fn step(time: Res<Time>, mut showcase: ResMut<Showcase>) {
    for plinth in &mut showcase.plinths {
        plinth.pedestal.step(time.delta_secs());
    }
}

/// Each stage is drawn as a hovering diagram in lines.
fn draw(showcase: Res<Showcase>, style: Res<Style>, mut gizmos: Gizmos) {
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    for Plinth { pedestal, at } in &showcase.plinths {
        let game = pedestal.game();
        let place = |p: Vec2, height: f32| {
            let p = *at + p * SCALE;
            Vec3::new(p.x, 0.25 + height, p.y)
        };
        for [a, b] in game.arena.edges() {
            gizmos.line(place(a, 0.0), place(b, 0.0), style.recall_color);
        }
        // Nested rings read as a filled spot.
        let mut ring = |p: Vec2, height: f32, radius: f32, tint: Color| {
            for part in [1.0, 0.66, 0.33] {
                gizmos.circle(
                    Isometry3d::new(place(p, height), flat),
                    radius * part * SCALE,
                    tint,
                );
            }
        };
        ring(game.player.pos, 0.1, 0.6, Color::WHITE);
        if game.player.boost > 0.0 {
            ring(game.player.pos, 0.1, 1.1, style.recall_color);
        }
        for body in game.world.bodies() {
            let tint = body.color.map_or(style.telegraph_color, color);
            ring(body.pos, 0.1, body.radius, tint);
        }
        for (shell, kit) in game.shells.iter().zip(&game.kits) {
            if matches!(shell.state, ShellState::Idle) {
                continue;
            }
            let tint = if shell.supercharged || shell.overdrive || shell.heat > 0.0 {
                Color::srgb(1.0, 0.82, 0.4)
            } else {
                kit.color.map_or(style.shell_color, color)
            };
            // Drawn large enough to follow.
            ring(shell.pos, 0.2, 0.6, tint);
        }
        for shard in &game.world.shards {
            ring(shard.pos, 0.2, 0.25, Color::WHITE);
        }
        // Flying shells leave a short tail.
        for shell in game.shells.iter().filter(|s| s.is_out()) {
            let tail = shell.pos - shell.vel * 0.06;
            gizmos.line(place(shell.pos, 0.2), place(tail, 0.2), style.shell_color);
        }
        for mark in game.marks() {
            draw_mark(&mut gizmos, mark, &style, SCALE, |p, height| {
                place(p, height)
            });
        }
    }
}
