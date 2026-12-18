//! Static clearing geometry: floor, stacked rim blocks, free-standing walls, pillars, the rocks
//! around them and the sun. Every upright face sits exactly where the sim collides.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::collision::{point_in_polygon, triangulate};

use crate::GameContent;
use crate::entities::rock;
use crate::mesh::{block, scatter};
use crate::session::Session;
use crate::shading::{Floor, PONDS, Surface};
use crate::style::Style;

pub const WALL_HEIGHT: f32 = 1.4;
/// Walls on the viewer's side stay low so they do not hide shells behind them.
const NEAR_WALL_HEIGHT: f32 = 0.26;
const FREE_WALL_HEIGHT: f32 = 1.0;
const PILLAR_HEIGHT: f32 = 1.8;
const RIM_THICKNESS: f32 = 0.9;
/// Depth of the cut along every top edge.
const BEVEL: f32 = 0.16;
/// Rim walls are stacked from blocks of about this length.
const BLOCK_LENGTH: f32 = 2.6;

#[derive(Component)]
struct ArenaPart;

#[derive(Component)]
struct Sun;

pub fn plugin(app: &mut App) {
    app.insert_resource(DirectionalLightShadowMap { size: 4096 })
        .add_systems(Startup, spawn_sun)
        .add_systems(Update, (rebuild, aim_sun));
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Sun,
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        // The camera sits about 34 m out, so the first cascade reaches past the clearing.
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 42.0,
            maximum_distance: 75.0,
            ..default()
        }
        .build(),
    ));
}

fn aim_sun(
    session: Res<Session>,
    content: Res<GameContent>,
    mut sun: Single<&mut Transform, With<Sun>>,
) {
    if let Some(region) = content.0.content.regions.get(session.region) {
        let env = &region.environment;
        sun.rotation = Quat::from_euler(
            EulerRot::YXZ,
            env.sun_azimuth_deg.to_radians(),
            -env.sun_elevation_deg.to_radians(),
            0.0,
        );
    }
}

fn floor_mesh(arena: &Arena) -> Mesh {
    let positions: Vec<[f32; 3]> = arena.boundary.iter().map(|p| [p.x, 0.0, p.y]).collect();
    // `triangulate` winds for the (x, z) plane, which is mirrored when seen from above.
    let indices = triangulate(&arena.boundary)
        .into_iter()
        .flat_map(|[a, b, c]| [a, c, b])
        .map(|i| i as u32)
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; positions.len()],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

struct Builder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
}

impl Builder<'_, '_, '_> {
    fn add(&mut self, mesh: Mesh, material: &Handle<Surface>, transform: Transform) {
        self.commands.spawn((
            ArenaPart,
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            transform,
        ));
    }

    /// A bevelled block: sides in one colour, the cut edges and top in another.
    fn block(
        &mut self,
        footprint: &[Vec2],
        height: f32,
        bevel: f32,
        side: &Handle<Surface>,
        crown: &Handle<Surface>,
    ) {
        let (sides, top) = block(footprint, height, bevel);
        self.add(sides, side, Transform::IDENTITY);
        self.add(top, crown, Transform::IDENTITY);
    }

    /// A loose stone resting on the ground.
    fn stone(&mut self, at: Vec3, size: f32, seed: u32, material: &Handle<Surface>) {
        let squash = 0.55 + scatter(seed + 7) * 0.6;
        let turn = Quat::from_rotation_y(scatter(seed + 11) * TAU);
        self.add(
            rock(size, seed),
            material,
            Transform::from_translation(at + Vec3::Y * size * squash * 0.45)
                .with_rotation(turn)
                .with_scale(Vec3::new(1.0, squash, 0.85)),
        );
    }
}

/// The direction out of the clearing across the edge from `a` to `b`.
fn outward(arena: &Arena, a: Vec2, b: Vec2) -> Vec2 {
    let out = (b - a).normalize_or_zero().perp();
    if point_in_polygon((a + b) / 2.0 + out * 0.05, &arena.boundary) {
        -out
    } else {
        out
    }
}

/// The rim, stacked from blocks. Its inner face is the collision surface.
fn rim(build: &mut Builder, arena: &Arena, style: &Style) {
    let points = &arena.boundary;
    let count = points.len();
    let normals: Vec<Vec2> = (0..count)
        .map(|i| outward(arena, points[i], points[(i + 1) % count]))
        .collect();
    // Where the outer faces of two neighbouring edges meet.
    let corner = |i: usize| {
        let (before, after) = (normals[(i + count - 1) % count], normals[i]);
        points[i] + (before + after) / (1.0 + before.dot(after)).max(0.3) * RIM_THICKNESS
    };
    let mut seed = 0;
    for i in 0..count {
        let (a, b, out) = (points[i], points[(i + 1) % count], normals[i]);
        let near = out.y > 0.5;
        let blocks = (a.distance(b) / BLOCK_LENGTH).round().max(1.0) as usize;
        for j in 0..blocks {
            seed += 1;
            let from = a.lerp(b, j as f32 / blocks as f32);
            let to = a.lerp(b, (j + 1) as f32 / blocks as f32);
            let depth = RIM_THICKNESS * (0.85 + scatter(seed) * 0.45);
            let back_from = if j == 0 {
                corner(i)
            } else {
                from + out * depth
            };
            let back_to = if j + 1 == blocks {
                corner((i + 1) % count)
            } else {
                to + out * depth
            };
            let height = if near {
                NEAR_WALL_HEIGHT * (0.85 + scatter(seed + 3) * 0.35)
            } else {
                WALL_HEIGHT * (0.86 + scatter(seed + 3) * 0.34)
            };
            let side = if seed % 2 == 0 {
                &style.wall
            } else {
                &style.wall_alt
            };
            build.block(
                &[from, to, back_to, back_from],
                height,
                BEVEL,
                side,
                &style.wall_top,
            );
            // Rubble heaped on the taller blocks, well behind the face shells bounce off.
            if !near && scatter(seed + 5) > 0.55 {
                let at = from.lerp(to, 0.2 + scatter(seed + 6) * 0.6) + out * depth * 0.75;
                let size = 0.25 + scatter(seed + 8) * 0.3;
                build.stone(Vec3::new(at.x, height - 0.1, at.y), size, seed * 13, side);
            }
        }
        // Boulders beyond the rim.
        let spots = (a.distance(b) / 1.7) as usize;
        for j in 0..spots {
            seed += 1;
            if scatter(seed) < 0.3 {
                continue;
            }
            let along = a.lerp(b, (j as f32 + scatter(seed + 1)) / spots as f32);
            let at = along + out * (RIM_THICKNESS + 0.5 + scatter(seed + 2) * 2.6);
            let size = if near {
                0.18 + scatter(seed + 4) * 0.28
            } else {
                0.45 + scatter(seed + 4) * 0.95
            };
            let material = if seed % 3 == 0 {
                &style.wall_top
            } else {
                &style.wall
            };
            build.stone(Vec3::new(at.x, 0.0, at.y), size, seed * 17, material);
        }
    }
}

/// The footprint of a wall segment with rounded ends.
fn capsule([a, b]: [Vec2; 2], radius: f32) -> Vec<Vec2> {
    const STEPS: usize = 5;
    let along = (b - a).normalize_or(Vec2::X);
    let cap = |center: Vec2, start: f32| {
        (0..=STEPS).map(move |i| {
            let angle = start + PI * i as f32 / STEPS as f32;
            center + Vec2::from_angle(angle).rotate(along) * radius
        })
    };
    cap(b, -FRAC_PI_2).chain(cap(a, FRAC_PI_2)).collect()
}

fn pillar(center: Vec2, radius: f32) -> Vec<Vec2> {
    const SIDES: usize = 14;
    // Halfway between touching the circle and enclosing it.
    let radius = radius * 1.012;
    (0..SIDES)
        .map(|i| center + Vec2::from_angle(i as f32 / SIDES as f32 * TAU) * radius)
        .collect()
}

fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut floors: ResMut<Assets<Floor>>,
    parts: Query<Entity, With<ArenaPart>>,
    mut built: Local<Option<u32>>,
) {
    if *built == Some(session.layout) {
        return;
    }
    *built = Some(session.layout);
    for part in &parts {
        commands.entity(part).despawn();
    }
    if let Some(mut floor) = floors.get_mut(&style.ground) {
        let uniform = &mut floor.extension.floor;
        uniform.ponds = [Vec4::ZERO; PONDS];
        for (slot, &(center, radius)) in uniform.ponds.iter_mut().zip(&session.water) {
            *slot = Vec4::new(center.x, center.y, radius, 0.0);
        }
        uniform.marks.z = session.water.len().min(PONDS) as f32;
    }
    let arena = &session.game.arena;
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(floor_mesh(arena))),
        MeshMaterial3d(style.ground.clone()),
    ));
    // The canyon floor the clearing is cut into.
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(120.0)))),
        MeshMaterial3d(style.beyond.clone()),
        Transform::from_xyz(0.0, -0.03, 0.0),
        NotShadowCaster,
    ));

    let mut build = Builder {
        commands: &mut commands,
        meshes: &mut meshes,
    };
    rim(&mut build, arena, &style);
    for &wall in &arena.walls {
        build.block(
            &capsule(wall, WALL_HALF_THICKNESS),
            FREE_WALL_HEIGHT,
            BEVEL * 0.8,
            &style.wall,
            &style.wall_top,
        );
    }
    for &(center, radius) in &arena.pillars {
        build.block(
            &pillar(center, radius),
            PILLAR_HEIGHT,
            BEVEL * 1.3,
            &style.wall,
            &style.wall_top,
        );
    }
    // Pale pebbles around the ponds, too small to look like obstacles.
    for (p, &(center, radius)) in session.water.iter().enumerate() {
        for i in 0..9 {
            let seed = 900 + p as u32 * 31 + i;
            let angle = (i as f32 + scatter(seed)) / 9.0 * TAU;
            let at = center + Vec2::from_angle(angle) * (radius + 0.35 + scatter(seed + 1) * 0.4);
            if point_in_polygon(at, &arena.boundary) {
                let size = 0.08 + scatter(seed + 2) * 0.1;
                build.stone(Vec3::new(at.x, 0.0, at.y), size, seed, &style.pale);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_footprint_reaches_exactly_as_far_as_the_wall_collides() {
        let wall = [Vec2::new(-1.0, 2.0), Vec2::new(3.0, 5.0)];
        for p in capsule(wall, 0.3) {
            let [a, b] = wall;
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            assert!((p.distance(a.lerp(b, t)) - 0.3).abs() < 1e-5, "{p}");
        }
    }
}
