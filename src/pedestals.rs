//! The live miniature above each open door: the item's own demonstration, run by the real
//! game, so a door shows what it gives without any text.

use std::collections::VecDeque;
use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use sim::content::Tag;
use sim::game::Event;
use sim::pedestal::{Pedestal, STAGE_HALF};
use sim::shell::{Shell, ShellState};

use crate::GameContent;
use crate::archways::{
    INSIDE_OFFSET_Z, STAGE_AT, STAGE_SECS, gate_wait, pop, reward_color, theme_color,
};
use crate::entities::draw_mark;
use crate::session::Session;
use crate::shading::OnTopMat;
use crate::style::Style;

/// Stage metres to room metres, so that a stage is about as wide as its gate.
const SCALE: f32 = 0.45;
/// Height of a stage floor, clear of the lintel.
const HEIGHT: f32 = 2.9;
/// How far north of the gate a stage hangs, so it never covers the doorway or the skater.
const NORTH: f32 = 1.7;
/// Fixed steps of flight kept as a tail.
const TAIL: usize = 36;
const FLASH_SECS: f32 = 0.35;

/// An expanding ring where something happened on a stage.
struct Flash {
    at: Vec2,
    radius: f32,
    age: f32,
    color: Color,
}

struct Stage {
    pedestal: Pedestal,
    centre: Vec3,
    color: Color,
    rim: Color,
    shell: Handle<OnTopMat>,
    tails: Vec<VecDeque<Vec2>>,
    flashes: Vec<Flash>,
    /// Seconds since the stage began to unfold: negative while it waits its turn.
    age: f32,
}

impl Stage {
    /// How far unfolded it is, 1 once it is all there.
    fn grow(&self) -> f32 {
        pop(self.age / STAGE_SECS)
    }

    /// Where a point of the stage is in the room.
    fn place(&self, p: Vec2, height: f32) -> Vec3 {
        self.centre + Vec3::new(p.x * SCALE, height, p.y * SCALE) * self.grow()
    }
}

#[derive(Resource, Default)]
struct Stages(Vec<Stage>);

/// Meshes and materials every stage shares.
struct Kit {
    ball: Handle<Mesh>,
    stone: Handle<Mesh>,
    post: Handle<Mesh>,
    cloak: Handle<Mesh>,
    ivory: Handle<OnTopMat>,
    slate: Handle<OnTopMat>,
    target: Handle<OnTopMat>,
    rock: Handle<OnTopMat>,
    hot: Handle<OnTopMat>,
}

/// The lines of the stages, which like the rest of them show over pillars and walls.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct StageLines;

/// The fixed scenery of a stage, by the stage's place in the list.
#[derive(Component)]
struct Backdrop(usize);

/// One moving thing on a stage. Pieces are reused from frame to frame.
#[derive(Component)]
struct Piece;

pub fn plugin(app: &mut App) {
    app.init_resource::<Stages>()
        .insert_gizmo_config(
            StageLines,
            GizmoConfig {
                depth_bias: -1.0,
                ..default()
            },
        )
        .add_systems(Update, (match_line_width, arrange, draw).chain())
        .add_systems(FixedUpdate, step);
}

/// Keeps the stages' lines as wide as the rest, which 8-bit mode thins.
fn match_line_width(mut store: ResMut<GizmoConfigStore>) {
    let width = store.config::<DefaultGizmoConfigGroup>().0.line.width;
    if store.config::<StageLines>().0.line.width != width {
        store.config_mut::<StageLines>().0.line.width = width;
    }
}

fn flat(color: Color) -> OnTopMat {
    OnTopMat {
        color: color.to_linear(),
    }
}

/// Puts a stage over every open door, and takes them down when the clearing changes.
#[allow(clippy::too_many_arguments)]
fn arrange(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut stages: ResMut<Stages>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<OnTopMat>>,
    backdrops: Query<Entity, With<Backdrop>>,
    mut built: Local<Option<(u32, bool)>>,
) {
    let open = session.game.world.cleared && !session.run.archways.is_empty();
    if *built == Some((session.layout, open)) {
        return;
    }
    // Only stages opening before the player's eyes unfold, not ones found open.
    let lighting = open && *built == Some((session.layout, false));
    *built = Some((session.layout, open));
    for entity in &backdrops {
        commands.entity(entity).despawn();
    }
    stages.0.clear();
    if !open {
        return;
    }

    let radius = STAGE_HALF * SCALE * 1.1;
    // Eight cut edges, like the pillars.
    let disc = meshes.add(Cylinder::new(radius, 0.06).mesh().resolution(8).build());
    let rim_mesh = meshes.add(
        Torus::new(radius - 0.05, radius + 0.05)
            .mesh()
            .major_resolution(8)
            .minor_resolution(4)
            .build(),
    );
    // Solid, so that the lines drawn over it are never sorted underneath.
    let backing = surfaces.add(flat(Color::srgb_u8(0x1C, 0x1F, 0x36)));
    for (door, arch) in session.run.archways.iter().enumerate() {
        if arch.shell.is_empty() {
            continue;
        }
        let catalog = &content.0;
        let pedestal = if arch.is_mod {
            Pedestal::modifier(catalog, &arch.shell)
        } else {
            Pedestal::shell(catalog, &arch.shell)
        };
        let Some(pedestal) = pedestal else {
            continue;
        };
        let centre = Vec3::new(arch.pos.x, HEIGHT, arch.pos.y + INSIDE_OFFSET_Z - NORTH);
        let color = reward_color(&content, &arch.shell, style.shell_color);
        let rim = theme_color(arch.risky);
        let age = if lighting {
            -(gate_wait(door) + STAGE_AT)
        } else {
            f32::INFINITY
        };
        // Folded away until its turn.
        let hidden = if lighting {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        commands.spawn((
            Backdrop(stages.0.len()),
            hidden,
            Mesh3d(disc.clone()),
            MeshMaterial3d(backing.clone()),
            Transform::from_translation(centre - Vec3::Y * 0.08),
        ));
        commands.spawn((
            Backdrop(stages.0.len()),
            hidden,
            Mesh3d(rim_mesh.clone()),
            MeshMaterial3d(surfaces.add(flat(rim))),
            Transform::from_translation(centre),
        ));
        stages.0.push(Stage {
            tails: vec![VecDeque::new(); pedestal.game().shells.len()],
            flashes: Vec::new(),
            shell: surfaces.add(flat(color)),
            pedestal,
            centre,
            color,
            rim,
            age,
        });
    }
}

/// Runs the demonstrations. Pausing the game stops the fixed clock, and so these too.
fn step(time: Res<Time>, mut stages: ResMut<Stages>) {
    let dt = time.delta_secs();
    for stage in &mut stages.0 {
        stage.pedestal.step(dt);
        for flash in &mut stage.flashes {
            flash.age += dt;
        }
        stage.flashes.retain(|flash| flash.age < FLASH_SECS);

        let game = stage.pedestal.game();
        let skater = game.player.pos;
        for event in stage.pedestal.events() {
            let (at, radius, color) = match *event {
                Event::Bounced { pos, .. } => (pos, 0.8, stage.color),
                Event::Destroyed { pos, .. } | Event::Smash { pos } => (pos, 1.6, Color::WHITE),
                Event::Blast { pos, radius } => (pos, radius, stage.color),
                Event::PerfectCatch { .. } => (skater, 2.0, Color::srgb(1.0, 0.86, 0.35)),
                _ => continue,
            };
            stage.flashes.push(Flash {
                at,
                radius,
                age: 0.0,
                color,
            });
        }
        for (tail, shell) in stage.tails.iter_mut().zip(&game.shells) {
            if shell.state == ShellState::Idle {
                tail.clear();
                continue;
            }
            tail.push_back(shell.pos);
            if tail.len() > TAIL {
                tail.pop_front();
            }
        }
    }
}

fn boosted(shell: &Shell) -> bool {
    shell.supercharged || shell.overdrive || shell.heat > 0.0
}

/// Draws every stage: solid pieces for the things on it, lines for tails and effects.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    time: Res<Time>,
    mut stages: ResMut<Stages>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<OnTopMat>>,
    mut pieces: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<OnTopMat>,
            &mut Transform,
            &mut Visibility,
        ),
        With<Piece>,
    >,
    mut backdrops: Query<(&Backdrop, &mut Transform, &mut Visibility), Without<Piece>>,
    mut pool: Local<Vec<Entity>>,
    mut kit: Local<Option<Kit>>,
    mut gizmos: Gizmos<StageLines>,
) {
    let kit = kit.get_or_insert_with(|| Kit {
        ball: meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()),
        stone: meshes.add(Sphere::new(1.0).mesh().ico(0).unwrap()),
        post: meshes.add(Cylinder::new(1.0, 1.0)),
        cloak: meshes.add(Cone::new(1.0, 1.0)),
        ivory: surfaces.add(flat(Color::srgb_u8(0xFA, 0xF7, 0xF0))),
        slate: surfaces.add(flat(Color::srgb_u8(0x6E, 0x76, 0xA6))),
        target: surfaces.add(flat(Color::srgb_u8(0xF2, 0x6C, 0x6C))),
        rock: surfaces.add(flat(Color::srgb_u8(0xA9, 0xAD, 0xC4))),
        hot: surfaces.add(flat(Color::srgb(1.0, 0.94, 0.62))),
    });

    let lie = Quat::from_rotation_x(FRAC_PI_2);
    let mut wanted: Vec<(Handle<Mesh>, Handle<OnTopMat>, Transform)> = Vec::new();
    for stage in &mut stages.0 {
        stage.age += time.delta_secs();
    }
    for (backdrop, mut at, mut visibility) in &mut backdrops {
        let Some(grow) = stages.0.get(backdrop.0).map(Stage::grow) else {
            continue;
        };
        if grow > 0.0 {
            at.scale = Vec3::splat(grow);
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
    for stage in &stages.0 {
        let grow = stage.grow();
        if grow <= 0.0 {
            continue;
        }
        let game = stage.pedestal.game();
        let mut piece = |mesh: &Handle<Mesh>, material: &Handle<OnTopMat>, at: Vec3, size: Vec3| {
            wanted.push((
                mesh.clone(),
                material.clone(),
                Transform::from_translation(at).with_scale(size * grow),
            ));
        };

        for [a, b] in game.arena.edges() {
            gizmos.line(
                stage.place(a, 0.02),
                stage.place(b, 0.02),
                stage.rim.with_alpha(0.5),
            );
        }

        // The skater: slate cloak, ivory head and a coral scarf trailing the aim.
        let player = &game.player;
        piece(
            &kit.cloak,
            &kit.slate,
            stage.place(player.pos, 0.22),
            Vec3::new(0.29, 0.42, 0.29),
        );
        piece(
            &kit.ball,
            &kit.ivory,
            stage.place(player.pos, 0.5),
            Vec3::splat(0.14),
        );
        gizmos.line(
            stage.place(player.pos - player.aim * 0.3, 0.42),
            stage.place(player.pos - player.aim * 1.5, 0.2),
            style.recall_color,
        );
        if player.boost > 0.0 {
            gizmos.circle(
                Isometry3d::new(stage.place(player.pos, 0.05), lie),
                1.1 * SCALE * grow,
                stage.color,
            );
        }

        for body in game.world.bodies() {
            let size = body.radius * SCALE;
            if body.tags.has(Tag::Breakable) {
                let height = size * 2.0;
                piece(
                    &kit.post,
                    &kit.target,
                    stage.place(body.pos, height * 0.5),
                    Vec3::new(size, height, size),
                );
            } else {
                piece(
                    &kit.stone,
                    &kit.rock,
                    stage.place(body.pos, size),
                    Vec3::splat(size),
                );
            }
        }

        let loaded = game
            .shells
            .iter()
            .filter(|s| s.state == ShellState::Idle)
            .count();
        let mut orbit = 0;
        for shell in &game.shells {
            let (at, size) = if shell.state == ShellState::Idle {
                // Loaded shells circle the skater.
                let turn = time.elapsed_secs() * 2.0
                    + orbit as f32 / loaded.max(1) as f32 * std::f32::consts::TAU;
                orbit += 1;
                (player.pos + Vec2::from_angle(turn) * 1.05, 0.11)
            } else {
                (shell.pos, 0.2)
            };
            let (material, grow) = if boosted(shell) {
                (&kit.hot, 1.35)
            } else {
                (&stage.shell, 1.0)
            };
            piece(
                &kit.ball,
                material,
                stage.place(at, 0.25),
                Vec3::splat(size * grow),
            );
        }

        for shard in &game.world.shards {
            piece(
                &kit.ball,
                &stage.shell,
                stage.place(shard.pos, 0.25),
                Vec3::splat(0.11),
            );
        }

        for tail in &stage.tails {
            let count = tail.len().max(2) - 1;
            gizmos.linestrip_gradient(tail.iter().enumerate().map(|(i, &p)| {
                let alpha = i as f32 / count as f32;
                (stage.place(p, 0.24), stage.color.with_alpha(alpha))
            }));
        }
        for flash in &stage.flashes {
            let t = flash.age / FLASH_SECS;
            gizmos.circle(
                Isometry3d::new(stage.place(flash.at, 0.2), lie),
                flash.radius * SCALE * grow * (0.35 + 0.65 * t),
                flash.color.with_alpha(1.0 - t),
            );
        }
        for mark in game.marks() {
            draw_mark(&mut gizmos, mark, &style, SCALE * grow, |p, height| {
                stage.place(p, height)
            });
        }
    }

    let mut wanted = wanted.into_iter();
    for &entity in pool.iter() {
        let Ok((mut mesh, mut material, mut transform, mut visibility)) = pieces.get_mut(entity)
        else {
            continue;
        };
        match wanted.next() {
            Some((next_mesh, next_material, next_transform)) => {
                if mesh.0 != next_mesh {
                    mesh.0 = next_mesh;
                }
                if material.0 != next_material {
                    material.0 = next_material;
                }
                *transform = next_transform;
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (mesh, material, transform) in wanted {
        pool.push(
            commands
                .spawn((
                    Piece,
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    transform,
                    Visibility::default(),
                ))
                .id(),
        );
    }
}
