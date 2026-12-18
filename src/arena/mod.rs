//! Static clearing geometry: floor, rim walls, free-standing walls, pillars and the sun.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::collision::{point_in_polygon, triangulate};

use crate::GameContent;
use crate::session::Session;
use crate::style::Style;

pub const WALL_HEIGHT: f32 = 1.4;
/// Walls on the viewer's side stay low so they do not hide shells behind them.
const NEAR_WALL_HEIGHT: f32 = 0.22;
const FREE_WALL_HEIGHT: f32 = 1.0;
const PILLAR_HEIGHT: f32 = 1.8;
const RIM_THICKNESS: f32 = 0.8;
const CAP_HEIGHT: f32 = 0.08;

#[derive(Component)]
struct ArenaPart;

#[derive(Component)]
struct Sun;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_sun)
        .add_systems(Update, (rebuild, aim_sun));
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Sun,
        DirectionalLight {
            illuminance: 8_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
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

/// A box from `a` to `b` with a lighter cap standing in for a bevel rim.
fn spawn_wall(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    style: &Style,
    [a, b]: [Vec2; 2],
    thickness: f32,
    height: f32,
) {
    let along = (b - a).normalize_or_zero();
    let length = a.distance(b) + thickness;
    let mid = (a + b) / 2.0;
    let rotation = Quat::from_rotation_y((-along.y).atan2(along.x));
    let body = height - CAP_HEIGHT;
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(Cuboid::new(length, body, thickness))),
        MeshMaterial3d(style.wall.clone()),
        Transform::from_xyz(mid.x, body / 2.0, mid.y).with_rotation(rotation),
    ));
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(Cuboid::new(length, CAP_HEIGHT, thickness))),
        MeshMaterial3d(style.wall_top.clone()),
        Transform::from_xyz(mid.x, body + CAP_HEIGHT / 2.0, mid.y).with_rotation(rotation),
    ));
}

fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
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
    let arena = &session.game.arena;
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(floor_mesh(arena))),
        MeshMaterial3d(style.ground.clone()),
    ));
    for [a, b] in arena.edges() {
        let mut outward = (b - a).normalize_or_zero().perp();
        if point_in_polygon((a + b) / 2.0 + outward * 0.05, &arena.boundary) {
            outward = -outward;
        }
        // The rim sits outside the outline so its inner face is the collision surface.
        let shift = outward * RIM_THICKNESS / 2.0;
        let height = if outward.y > 0.5 {
            NEAR_WALL_HEIGHT
        } else {
            WALL_HEIGHT
        };
        spawn_wall(
            &mut commands,
            &mut meshes,
            &style,
            [a + shift, b + shift],
            RIM_THICKNESS,
            height,
        );
    }
    for &wall in &arena.walls {
        spawn_wall(
            &mut commands,
            &mut meshes,
            &style,
            wall,
            WALL_HALF_THICKNESS * 2.0,
            FREE_WALL_HEIGHT,
        );
    }
    for &(center, radius) in &arena.pillars {
        let body = PILLAR_HEIGHT - CAP_HEIGHT;
        commands.spawn((
            ArenaPart,
            Mesh3d(meshes.add(Cylinder::new(radius, body))),
            MeshMaterial3d(style.wall.clone()),
            Transform::from_xyz(center.x, body / 2.0, center.y),
        ));
        commands.spawn((
            ArenaPart,
            Mesh3d(meshes.add(Cylinder::new(radius, CAP_HEIGHT))),
            MeshMaterial3d(style.wall_top.clone()),
            Transform::from_xyz(center.x, body + CAP_HEIGHT / 2.0, center.y),
        ));
    }
}
