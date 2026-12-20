//! Ruined courtyard: floor, deep plinth with buttresses and vines, carved colonnades with
//! banners and lanterns, built stone walls, ground traps, and ruined islands floating in the drop
//! around it all. Every upright collision face sits exactly where the sim collides.

mod floor_bake;
mod furniture;
mod landmarks;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::arena::{Arena, SPIKE_ARM_SECS, SpikePhase, WALL_HALF_THICKNESS};
use sim::collision::{point_in_polygon, triangulate};
use sim::content::{Inlay, PatchKind, Tone, WallKind};

use crate::GameContent;
use crate::entities::rock;
use crate::mesh::{Brush, Welds, block, scatter, weld};
use crate::session::Session;
use crate::shading::{
    EditionKind, EditionMat, Floor, PONDS, POSTS, PatchMat, PatchUniform, StoneMat, Surface,
    make_edition_mat,
};
use crate::style::Style;
use crate::vfx::Glows;

pub const WALL_HEIGHT: f32 = 1.45;
/// Walls on the viewer's side stay low so they do not hide shells behind them.
const NEAR_WALL_HEIGHT: f32 = 0.24;
const FREE_WALL_HEIGHT: f32 = 1.15;
const PILLAR_HEIGHT: f32 = 2.15;
const RIM_THICKNESS: f32 = 1.05;
/// Crisp architectural chamfer along top edges.
const BEVEL: f32 = 0.12;
/// Rim walls are built from clean ashlar blocks of about this length.
const BLOCK_LENGTH: f32 = 3.2;
/// Depth of the sheer monolith plinth below the courtyard floor.
const PLINTH_DEPTH: f32 = 24.0;

#[derive(Component)]
struct ArenaPart;

#[derive(Component)]
struct PatchView {
    index: usize,
    mat: Handle<PatchMat>,
}

#[derive(Component)]
struct SpikeCluster {
    index: usize,
    base_y: f32,
}

#[derive(Component)]
struct ArenaLight {
    base_intensity: f32,
    phase: f32,
    threshold_offset: f32,
}

#[derive(Component)]
struct Sun;

/// An island riding slowly up and down in the drop.
#[derive(Component)]
struct Drift {
    height: f32,
    phase: f32,
}

/// A soft light from the viewer's side, so the faces turned to the camera are not left black.
#[derive(Component)]
struct Fill;

pub fn plugin(app: &mut App) {
    app.insert_resource(DirectionalLightShadowMap { size: 4096 })
        .add_plugins(floor_bake::plugin)
        .init_resource::<furniture::Models>()
        .add_systems(Startup, spawn_sun)
        .add_systems(
            Update,
            (
                rebuild,
                aim_sun,
                update_arena_lights,
                animate_patches,
                drift_islands,
                (
                    furniture::furnish,
                    furniture::scatter_pieces,
                    furniture::tumble,
                )
                    .chain(),
            ),
        );
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Sun,
        DirectionalLight {
            color: Color::srgb(1.0, 0.94, 0.84),
            illuminance: 16_500.0,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 42.0,
            maximum_distance: 85.0,
            ..default()
        }
        .build(),
    ));
    commands.spawn((
        Fill,
        DirectionalLight {
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.45, -0.42, 0.0)),
    ));
}

fn aim_sun(
    session: Res<Session>,
    content: Res<GameContent>,
    day_cycle: Res<crate::style::DayCycle>,
    sun: Single<(&mut Transform, &mut DirectionalLight), With<Sun>>,
    mut fill: Single<&mut DirectionalLight, (With<Fill>, Without<Sun>)>,
) {
    let fill_color = Color::from(
        day_cycle
            .ambient_color
            .mix(&day_cycle.sun_color, 0.35 * day_cycle.daylight),
    );
    let fill_illum = day_cycle.sun_illuminance * 0.3 + 500.0;
    if fill.color != fill_color {
        fill.color = fill_color;
    }
    if (fill.illuminance - fill_illum).abs() > 0.5 {
        fill.illuminance = fill_illum;
    }

    let (mut transform, mut light) = sun.into_inner();
    let base_az = content
        .0
        .content
        .regions
        .get(session.region)
        .map_or(135.0, |r| r.environment.sun_azimuth_deg);
    let az = base_az + day_cycle.azimuth_offset_deg;
    let elev = day_cycle.elevation_deg.clamp(20.0, 56.0);
    let rot = Quat::from_euler(EulerRot::YXZ, az.to_radians(), -elev.to_radians(), 0.0);
    if !transform.rotation.abs_diff_eq(rot, 1e-5) {
        transform.rotation = rot;
    }
    let sun_color = Color::from(day_cycle.sun_color);
    if light.color != sun_color {
        light.color = sun_color;
    }
    if (light.illuminance - day_cycle.sun_illuminance).abs() > 0.5 {
        light.illuminance = day_cycle.sun_illuminance;
    }
}

fn floor_mesh(arena: &Arena) -> Mesh {
    let positions: Vec<[f32; 3]> = arena.boundary.iter().map(|p| [p.x, 0.0, p.y]).collect();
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

fn faceted(mesh: Mesh) -> Mesh {
    mesh.with_duplicated_vertices().with_computed_flat_normals()
}

/// Spawns the arena. What never moves is welded into one mesh for each material, since the
/// renderer's cost each frame grows with the number of meshes.
struct Builder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    surfaces: Welds<Surface>,
    stones: Welds<StoneMat>,
}

impl Builder<'_, '_, '_> {
    fn add(&mut self, mesh: Mesh, material: &Handle<Surface>, transform: Transform) {
        weld(&mut self.surfaces, mesh, material, transform);
    }

    fn add_stone(&mut self, mesh: Mesh, material: &Handle<StoneMat>, transform: Transform) {
        weld(&mut self.stones, mesh, material, transform);
    }

    /// Spawns what was welded.
    fn finish(self) {
        for (material, mesh) in self.surfaces {
            self.commands.spawn((
                ArenaPart,
                Mesh3d(self.meshes.add(mesh)),
                MeshMaterial3d(material),
            ));
        }
        for (material, mesh) in self.stones {
            self.commands.spawn((
                ArenaPart,
                Mesh3d(self.meshes.add(mesh)),
                MeshMaterial3d(material),
            ));
        }
    }

    fn stone_block_at(
        &mut self,
        footprint: &[Vec2],
        y_base: f32,
        height: f32,
        bevel: f32,
        side: &Handle<StoneMat>,
        crown: &Handle<StoneMat>,
    ) {
        let (sides, top) = block(footprint, height, bevel);
        let at = Transform::from_xyz(0.0, y_base, 0.0);
        self.add_stone(sides, side, at);
        self.add_stone(top, crown, at);
    }

    fn stone_block(
        &mut self,
        footprint: &[Vec2],
        height: f32,
        bevel: f32,
        side: &Handle<StoneMat>,
        crown: &Handle<StoneMat>,
    ) {
        self.stone_block_at(footprint, 0.0, height, bevel, side, crown);
    }

    fn block_at(
        &mut self,
        footprint: &[Vec2],
        y_base: f32,
        height: f32,
        bevel: f32,
        side: &Handle<Surface>,
        crown: &Handle<Surface>,
    ) {
        let (sides, top) = block(footprint, height, bevel);
        let at = Transform::from_xyz(0.0, y_base, 0.0);
        self.add(sides, side, at);
        self.add(top, crown, at);
    }

    fn block(
        &mut self,
        footprint: &[Vec2],
        height: f32,
        bevel: f32,
        side: &Handle<Surface>,
        crown: &Handle<Surface>,
    ) {
        self.block_at(footprint, 0.0, height, bevel, side, crown);
    }

    fn stone(&mut self, at: Vec3, size: f32, seed: u32, material: &Handle<Surface>) {
        let squash = 0.45 + scatter(seed + 7) * 0.30;
        let turn = Quat::from_rotation_y(scatter(seed + 11) * TAU);
        self.add(
            rock(size, seed),
            material,
            Transform::from_translation(at + Vec3::Y * size * squash * 0.35)
                .with_rotation(turn)
                .with_scale(Vec3::new(1.05, squash, 0.88)),
        );
    }

    /// One floating island with whatever survives on top of it, welded into a drift group.
    fn island(
        &mut self,
        at: Vec3,
        radius: f32,
        seed: u32,
        style: &Style,
        group: &mut Welds<Surface>,
    ) {
        let (rock_mesh, crown) = island(radius, radius * 1.9 + 1.2, seed);
        let base = Transform::from_translation(at);
        let mut add = |mesh: Mesh, material: &Handle<Surface>, local: Transform| {
            weld(group, mesh, material, base * local);
        };
        add(rock_mesh, &style.wall, Transform::default());
        add(crown, &style.grass, Transform::default());
        let spot = |roll: u32, reach: f32| {
            let p = Vec2::from_angle(scatter(roll) * TAU) * radius * reach * scatter(roll + 1);
            Vec3::new(p.x, 0.0, p.y)
        };
        for i in 0..4 {
            let roll = seed + 200 + i * 5;
            let size = radius * (0.1 + scatter(roll + 2) * 0.16);
            add(
                rock(size, roll),
                &style.pale,
                Transform::from_translation(spot(roll, 0.7) + Vec3::Y * size * 0.3),
            );
        }
        // Round shrubs, clustered towards one side.
        for i in 0..5 {
            let roll = seed + 400 + i * 5;
            let size = (radius * (0.14 + scatter(roll + 2) * 0.16)).min(0.8);
            let mut p = spot(roll, 0.55) + spot(seed + 450, 0.35);
            p.y = size * 0.55;
            add(
                rock(size, roll),
                &style.grass,
                Transform::from_translation(p).with_scale(Vec3::new(1.0, 0.8, 1.0)),
            );
        }
        let fate = scatter(seed + 9);
        if fate < 0.34 {
            // Crystals that light the drop.
            for i in 0..4 {
                let roll = seed + 300 + i * 5;
                let size = 0.22 + scatter(roll + 2) * 0.24;
                let lean = Quat::from_rotation_z((scatter(roll + 3) - 0.5) * 0.7)
                    * Quat::from_rotation_x((scatter(roll + 4) - 0.5) * 0.7);
                add(
                    faceted(
                        Sphere::new(size)
                            .mesh()
                            .ico(0)
                            .expect("no subdivision is always valid"),
                    ),
                    &style.fissure,
                    Transform::from_translation(spot(roll, 0.35) + Vec3::Y * size * 1.4)
                        .with_rotation(lean)
                        .with_scale(Vec3::new(0.45, 2.2, 0.45)),
                );
            }
        } else if fate < 0.62 && radius > 1.8 {
            // A broken arch.
            let turn = Quat::from_rotation_y(scatter(seed + 13) * PI);
            let half = turn * Vec3::X * radius * 0.45;
            let tall = 1.2 + scatter(seed + 15) * 1.8;
            for (side, height) in [(-1.0, tall), (1.0, tall * (0.5 + scatter(seed + 17) * 0.5))] {
                add(
                    Cuboid::new(0.55, height, 0.55).into(),
                    &style.wall,
                    Transform::from_translation(half * side + Vec3::Y * height * 0.5)
                        .with_rotation(turn),
                );
                add(
                    Cuboid::new(0.72, 0.18, 0.72).into(),
                    &style.wall_top,
                    Transform::from_translation(half * side + Vec3::Y * height).with_rotation(turn),
                );
            }
            add(
                Cuboid::new(radius * 0.7, 0.28, 0.5).into(),
                &style.wall_top,
                Transform::from_translation(-half * 0.35 + Vec3::Y * (tall + 0.2))
                    .with_rotation(turn * Quat::from_rotation_z(-0.07)),
            );
        }
    }

    /// A loose chunk of rock drifting with a group.
    fn boulder(
        &mut self,
        at: Vec3,
        radius: f32,
        seed: u32,
        style: &Style,
        group: &mut Welds<Surface>,
    ) {
        let turn = Quat::from_euler(
            EulerRot::YXZ,
            scatter(seed + 1) * TAU,
            scatter(seed + 2) - 0.5,
            scatter(seed + 3) - 0.5,
        );
        weld(
            group,
            rock(radius, seed),
            &style.wall,
            Transform::from_translation(at).with_rotation(turn),
        );
    }

    /// A soft cushion of moss and a few pebbles resting on a stone top.
    fn moss(&mut self, at: Vec3, size: f32, seed: u32, style: &Style) {
        for i in 0..3u32 {
            let roll = seed + i * 7;
            let off = Vec2::from_angle(scatter(roll) * TAU) * size * 0.7 * scatter(roll + 1);
            let radius = size * (0.45 + scatter(roll + 2) * 0.55);
            self.add(
                rock(radius, roll),
                &style.grass,
                Transform::from_translation(at + Vec3::new(off.x, 0.0, off.y))
                    .with_scale(Vec3::new(1.0, 0.24, 0.8)),
            );
        }
    }

    /// A carved stepped sanctuary brazier with a dynamic ember core and time-of-day PointLight.
    fn lantern(&mut self, at: Vec3, scale: f32, style: &Style) {
        self.add(
            faceted(
                Cylinder::new(0.28 * scale, 0.14 * scale)
                    .mesh()
                    .resolution(6)
                    .build(),
            ),
            &style.slate,
            Transform::from_translation(at + Vec3::Y * (0.07 * scale)),
        );
        self.add(
            faceted(
                ConicalFrustum {
                    radius_top: 0.32 * scale,
                    radius_bottom: 0.18 * scale,
                    height: 0.24 * scale,
                }
                .mesh()
                .resolution(6)
                .build(),
            ),
            &style.brass,
            Transform::from_translation(at + Vec3::Y * (0.26 * scale)),
        );
        self.add(
            faceted(
                Sphere::new(0.20 * scale)
                    .mesh()
                    .ico(0)
                    .expect("no subdivision is always valid"),
            ),
            &style.lantern_ember,
            Transform::from_translation(at + Vec3::Y * (0.44 * scale))
                .with_scale(Vec3::new(0.9, 1.35, 0.9)),
        );
        // Tiny vertical bronze cage ribs around the ember.
        for i in 0..4 {
            let yaw = i as f32 * FRAC_PI_2 + 0.4;
            let off = Vec3::new(yaw.cos(), 0.0, yaw.sin()) * (0.25 * scale);
            self.add(
                Cuboid::new(0.04 * scale, 0.36 * scale, 0.04 * scale).into(),
                &style.brass,
                Transform::from_translation(at + off + Vec3::Y * (0.48 * scale)),
            );
        }
        // Dynamic warm brazier light that turns on automatically at dusk/night.
        let seed = ((at.x * 7.3 + at.z * 13.7).abs() * 100.0) as u32;
        let phase = scatter(seed) * TAU;
        let threshold_offset = (scatter(seed + 17) - 0.5) * 0.22;
        self.commands.spawn((
            ArenaPart,
            ArenaLight {
                base_intensity: 210_000.0 * scale.clamp(0.65, 1.25),
                phase,
                threshold_offset,
            },
            PointLight {
                color: Color::srgb(1.0, 0.68, 0.32),
                intensity: 0.0,
                range: 14.0 + 4.5 * scale,
                radius: 0.32 * scale,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at + Vec3::Y * (0.85 * scale)),
        ));
    }

    /// A sculpted terracotta amphora / ruin urn placed outside collision lines.
    fn urn(&mut self, at: Vec3, scale: f32, style: &Style, planted: bool) {
        self.add(
            faceted(
                ConicalFrustum {
                    radius_top: 0.30 * scale,
                    radius_bottom: 0.16 * scale,
                    height: 0.42 * scale,
                }
                .mesh()
                .resolution(8)
                .build(),
            ),
            &style.wall,
            Transform::from_translation(at + Vec3::Y * (0.21 * scale)),
        );
        self.add(
            faceted(
                ConicalFrustum {
                    radius_top: 0.19 * scale,
                    radius_bottom: 0.30 * scale,
                    height: 0.24 * scale,
                }
                .mesh()
                .resolution(8)
                .build(),
            ),
            &style.wall_alt,
            Transform::from_translation(at + Vec3::Y * (0.54 * scale)),
        );
        self.add(
            Torus::new(0.18 * scale, 0.24 * scale).into(),
            &style.brass,
            Transform::from_translation(at + Vec3::Y * (0.68 * scale)),
        );
        if planted {
            // Simple geometric olive-sage shrub cluster sitting inside the urn.
            for (ox, oy, oz, sr) in [
                (0.0, 0.88, 0.0, 0.28),
                (-0.16, 0.80, 0.12, 0.20),
                (0.17, 0.82, -0.08, 0.21),
            ] {
                self.add(
                    faceted(
                        Sphere::new(sr * scale)
                            .mesh()
                            .ico(0)
                            .expect("no subdivision is always valid"),
                    ),
                    &style.grass,
                    Transform::from_translation(at + Vec3::new(ox, oy, oz) * scale),
                );
            }
        }
    }

    /// A draped cloth banner suspended from a horizontal lintel beam.
    fn banner(
        &mut self,
        top_center: Vec3,
        yaw: f32,
        width: f32,
        length: f32,
        style: &Style,
        accent: bool,
    ) {
        let turn = Quat::from_rotation_y(yaw);
        let cloth_mat = if accent { &style.recall } else { &style.slate };
        // Brass mounting rod.
        self.add(
            Cuboid::new(width * 1.18, 0.08, 0.08).into(),
            &style.brass,
            Transform::from_translation(top_center).with_rotation(turn),
        );
        // Main draped cloth sheet.
        self.add(
            Cuboid::new(width, length, 0.05).into(),
            cloth_mat,
            Transform::from_translation(top_center - Vec3::Y * (length * 0.5 + 0.04))
                .with_rotation(turn),
        );
        // Brass embroidered trim bar near bottom.
        self.add(
            Cuboid::new(width * 0.96, 0.10, 0.07).into(),
            &style.brass,
            Transform::from_translation(top_center - Vec3::Y * (length - 0.18)).with_rotation(turn),
        );
        // Tapered pendant tip diamond.
        self.add(
            faceted(
                Sphere::new(width * 0.42)
                    .mesh()
                    .ico(0)
                    .expect("no subdivision is always valid"),
            ),
            cloth_mat,
            Transform::from_translation(top_center - Vec3::Y * (length + width * 0.25))
                .with_rotation(turn)
                .with_scale(Vec3::new(0.85, 1.25, 0.16)),
        );
    }

    /// A low cluster of stylized geometric moss/vine drapes along stone corners.
    fn vine_drape(&mut self, at: Vec3, normal_yaw: f32, height: f32, width: f32, style: &Style) {
        let turn = Quat::from_rotation_y(normal_yaw);
        self.add(
            Cuboid::new(width, height, 0.08).into(),
            &style.grass,
            Transform::from_translation(at - Vec3::Y * (height * 0.5)).with_rotation(turn),
        );
        let tip = at - Vec3::Y * (height + 0.18) + turn * Vec3::new(width * 0.18, 0.0, 0.0);
        self.add(
            Cuboid::new(width * 0.55, 0.42, 0.07).into(),
            &style.grass,
            Transform::from_translation(tip).with_rotation(turn),
        );
    }

    /// A tall stepped obelisk/colonnade pier with molded base, brass bands and cap molding.
    fn obelisk(&mut self, at: Vec2, base_y: f32, width: f32, height: f32, style: &Style) {
        let base = Vec3::new(at.x, base_y, at.y);
        // Wide stepped plinth.
        self.add(
            Cuboid::new(width * 1.32, 0.42, width * 1.32).into(),
            &style.slate,
            Transform::from_translation(base + Vec3::Y * 0.21),
        );
        self.add(
            Cuboid::new(width * 1.18, 0.34, width * 1.18).into(),
            &style.wall_alt,
            Transform::from_translation(base + Vec3::Y * 0.59),
        );
        // Main shaft with subtle vertical recess bands.
        self.add(
            Cuboid::new(width, height, width).into(),
            &style.wall,
            Transform::from_translation(base + Vec3::Y * (height * 0.5 + 0.76)),
        );
        // Lower and upper brushed-brass collar bands.
        for frac in [0.22, 0.78] {
            self.add(
                Cuboid::new(width * 1.07, 0.12, width * 1.07).into(),
                &style.brass,
                Transform::from_translation(base + Vec3::Y * (height * frac + 0.76)),
            );
        }
        // Two-tier carved cornice cap.
        self.add(
            Cuboid::new(width * 1.14, 0.18, width * 1.14).into(),
            &style.wall_alt,
            Transform::from_translation(base + Vec3::Y * (height + 0.85)),
        );
        self.add(
            Cuboid::new(width * 1.24, 0.20, width * 1.24).into(),
            &style.wall_top,
            Transform::from_translation(base + Vec3::Y * (height + 1.04)),
        );
    }

    /// A vertical buttress pilaster + horizontal belt molding carving relief into the cliff plinth.
    fn buttress(&mut self, at: Vec2, out: Vec2, style: &Style) {
        let yaw = -out.to_angle() + FRAC_PI_2;
        let turn = Quat::from_rotation_y(yaw);
        // Upper corbel bracket supporting the courtyard rim.
        self.add(
            Cuboid::new(0.76, 1.35, 0.72).into(),
            &style.wall_alt,
            Transform::from_translation(Vec3::new(at.x, -1.9, at.y)).with_rotation(turn),
        );
        self.add(
            Cuboid::new(0.84, 0.16, 0.78).into(),
            &style.brass,
            Transform::from_translation(Vec3::new(at.x, -2.62, at.y)).with_rotation(turn),
        );
        // Deep vertical pilaster rib descending into the mist.
        self.add(
            Cuboid::new(0.58, PLINTH_DEPTH - 2.6, 0.46).into(),
            &style.wall_alt,
            Transform::from_translation(Vec3::new(at.x, -2.6 - (PLINTH_DEPTH - 2.6) * 0.5, at.y))
                .with_rotation(turn),
        );
        // Thin brass vertical accent strip recessed along the center of the pilaster.
        self.add(
            Cuboid::new(0.10, 9.5, 0.50).into(),
            &style.brass,
            Transform::from_translation(Vec3::new(at.x, -7.4, at.y)).with_rotation(turn),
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

/// Clean ashlar rim walls, carved plinth buttresses and moldings, tall colonnades with hanging
/// banners and glowing braziers, urns, vines and the islands beyond.
fn rim(build: &mut Builder, arena: &Arena, style: &Style) {
    let points = &arena.boundary;
    let count = points.len();
    let normals: Vec<Vec2> = (0..count)
        .map(|i| outward(arena, points[i], points[(i + 1) % count]))
        .collect();
    let corner = |i: usize| {
        let (before, after) = (normals[(i + count - 1) % count], normals[i]);
        points[i] + (before + after) / (1.0 + before.dot(after)).max(0.3) * RIM_THICKNESS
    };
    let plinth_outer = |i: usize, depth: f32| {
        let (before, after) = (normals[(i + count - 1) % count], normals[i]);
        points[i] + (before + after) / (1.0 + before.dot(after)).max(0.3) * depth
    };

    let mut seed = 0;
    for i in 0..count {
        let (a, b, out) = (points[i], points[(i + 1) % count], normals[i]);
        let near = out.y > 0.5;
        let edge_len = a.distance(b);
        let edge_yaw = -(b - a).to_angle();
        let blocks = (edge_len / BLOCK_LENGTH).round().max(1.0) as usize;
        for j in 0..blocks {
            seed += 1;
            let from = a.lerp(b, j as f32 / blocks as f32);
            let to = a.lerp(b, (j + 1) as f32 / blocks as f32);
            let back_from = if j == 0 {
                corner(i)
            } else {
                from + out * RIM_THICKNESS
            };
            let back_to = if j + 1 == blocks {
                corner((i + 1) % count)
            } else {
                to + out * RIM_THICKNESS
            };
            let height = if near {
                NEAR_WALL_HEIGHT
            } else {
                WALL_HEIGHT * (0.94 + scatter(seed + 3) * 0.16)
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
            // Thin brass frieze along back/side wall shoulders.
            if !near {
                let trim_from = from - out * 0.02;
                let trim_to = to - out * 0.02;
                let strip = [
                    trim_from + out * 0.06,
                    trim_to + out * 0.06,
                    trim_to + out * RIM_THICKNESS * 0.35,
                    trim_from + out * RIM_THICKNESS * 0.35,
                ];
                build.block_at(&strip, height - 0.16, 0.05, 0.0, &style.brass, &style.brass);
            }
            // Occasional planted urns or vines resting strictly on the outer shoulder of far walls.
            if !near && j > 0 && j + 1 < blocks && scatter(seed + 19) > 0.62 {
                let mid = from.lerp(to, 0.5) + out * (RIM_THICKNESS * 0.72);
                build.urn(
                    Vec3::new(mid.x, height - 0.02, mid.y),
                    0.78,
                    style,
                    scatter(seed + 23) > 0.4,
                );
            }
            // Perimeter rim-wall sconces spaced rhythmically so dusk/night lights hug the walls.
            if !near && j > 0 && j.is_multiple_of(4) {
                let sconce = from.lerp(to, 0.5) + out * (RIM_THICKNESS * 0.45);
                build.lantern(Vec3::new(sconce.x, height - 0.02, sconce.y), 0.72, style);
            }
            if !near && scatter(seed + 31) > 0.68 {
                let spot =
                    from.lerp(to, 0.25 + scatter(seed + 37) * 0.5) + out * (RIM_THICKNESS + 0.04);
                build.vine_drape(
                    Vec3::new(spot.x, 0.15, spot.y),
                    edge_yaw,
                    1.2 + scatter(seed + 41) * 1.6,
                    0.55 + scatter(seed + 43) * 0.35,
                    style,
                );
            }
        }

        // Sheer cutaway cliff plinth with carved horizontal belt courses and vertical buttresses.
        let (p0, p1) = (
            plinth_outer(i, RIM_THICKNESS),
            plinth_outer((i + 1) % count, RIM_THICKNESS),
        );
        build.block_at(
            &[a, b, p1, p0],
            -1.45,
            1.45,
            0.0,
            &style.cliff,
            &style.wall_top,
        );
        build.block_at(
            &[a, b, p1, p0],
            -1.66,
            0.21,
            0.0,
            &style.brass,
            &style.brass,
        );
        build.block_at(
            &[a, b, p1, p0],
            -PLINTH_DEPTH,
            PLINTH_DEPTH - 1.66,
            0.0,
            &style.cliff,
            &style.wall_alt,
        );
        // Horizontal architectural belt courses carving horizontal rhythm across the plinth wall.
        let (b0, b1) = (
            plinth_outer(i, RIM_THICKNESS + 0.16),
            plinth_outer((i + 1) % count, RIM_THICKNESS + 0.16),
        );
        build.block_at(
            &[a, b, b1, b0],
            -5.2,
            0.55,
            0.04,
            &style.wall_alt,
            &style.wall,
        );
        build.block_at(
            &[a, b, b1, b0],
            -5.36,
            0.16,
            0.0,
            &style.brass,
            &style.brass,
        );
        build.block_at(
            &[a, b, b1, b0],
            -9.8,
            0.65,
            0.04,
            &style.slate,
            &style.wall_alt,
        );

        // Vertical carved buttress pilasters along every edge of the plinth.
        let ribs = (edge_len / 5.2).round().max(1.0) as usize;
        for r in 0..ribs {
            let t = (r as f32 + 0.5) / ribs as f32;
            let spot = a.lerp(b, t) + out * (RIM_THICKNESS + 0.14);
            build.buttress(spot, out, style);
        }

        // Trailing vines cascading cleanly off the foreground plinth lip.
        if near && edge_len > 6.0 {
            for t in [0.18, 0.42, 0.78] {
                let spot = a.lerp(b, t) + out * (RIM_THICKNESS + 0.05);
                build.vine_drape(
                    Vec3::new(spot.x, 0.0, spot.y),
                    edge_yaw,
                    1.8 + scatter(i as u32 * 17 + (t * 100.0) as u32) * 2.2,
                    0.72,
                    style,
                );
            }
        }

        // Tall sculptural obelisks, braziers and ruined colonnade spans with banners.
        if !near {
            let corner_pos = corner(i) + out * 0.45;
            let tall = if out.y < -0.4 {
                3.6 + scatter(i as u32 * 19 + 5) * 2.0
            } else {
                2.6 + scatter(i as u32 * 23 + 11) * 1.6
            };
            build.obelisk(corner_pos, -0.4, 1.32, tall, style);
            // Warm glowing sanctuary brazier crowning every corner obelisk.
            build.lantern(
                Vec3::new(corner_pos.x, tall + 0.74, corner_pos.y),
                0.92,
                style,
            );

            // Ruined lintel span with stepped entablature and hanging banners on far edges.
            if out.y < -0.7 && edge_len > 8.0 {
                let left = a.lerp(b, 0.27) + out * (RIM_THICKNESS + 0.5);
                let right = a.lerp(b, 0.73) + out * (RIM_THICKNESS + 0.5);
                let span_h = 4.6;
                build.obelisk(left, -0.4, 1.12, span_h, style);
                build.obelisk(right, -0.4, 1.12, span_h, style);
                let mid = (left + right) * 0.5;
                let span_len = left.distance(right) + 2.0;
                let yaw = -(right - left).to_angle();
                // Lower architrave + brass molding + upper cornice slab.
                build.add(
                    Cuboid::new(span_len * 0.96, 0.26, 1.16).into(),
                    &style.wall_alt,
                    Transform::from_xyz(mid.x, span_h + 0.68, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
                build.add(
                    Cuboid::new(span_len * 0.98, 0.12, 1.32).into(),
                    &style.brass,
                    Transform::from_xyz(mid.x, span_h + 0.87, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
                build.add(
                    Cuboid::new(span_len + 0.35, 0.58, 1.34).into(),
                    &style.wall_top,
                    Transform::from_xyz(mid.x, span_h + 1.22, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
                // Flanking sanctuary banners suspended under the lintel beam.
                let inwards = -out * 0.56;
                for (t, accent) in [(0.38, true), (0.62, false)] {
                    let b_pos = a.lerp(b, t) + out * (RIM_THICKNESS + 0.5) + inwards;
                    build.banner(
                        Vec3::new(b_pos.x, span_h + 0.52, b_pos.y),
                        yaw,
                        0.72,
                        2.35,
                        style,
                        accent,
                    );
                }
                // Warm sanctuary lantern hanging centered from the arch soffit.
                build.lantern(Vec3::new(mid.x, span_h - 0.15, mid.y), 0.82, style);
                // Flanking planted amphorae outside the colonnade bases.
                for t in [0.16, 0.84] {
                    let urn_p = a.lerp(b, t) + out * (RIM_THICKNESS + 0.35);
                    build.urn(Vec3::new(urn_p.x, -0.02, urn_p.y), 0.95, style, true);
                }
            }
        }
    }

    // Add grounded stepped stone buttress terraces flanking the bottom corners of the plinth.
    for (i, &out) in normals.iter().enumerate() {
        if out.y > 0.25 && out.x.abs() > 0.45 {
            let p = corner(i) + out * 0.9;
            for step in 0..3u32 {
                let s = step as f32;
                let sp = p + out * (s * 0.72);
                let top_y = -2.2 - s * 1.15;
                let h = top_y + PLINTH_DEPTH;
                build.add(
                    Cuboid::new(2.0, h, 1.5).into(),
                    if step % 2 == 0 {
                        &style.wall_alt
                    } else {
                        &style.cliff
                    },
                    Transform::from_xyz(sp.x, top_y - h * 0.5, sp.y)
                        .with_rotation(Quat::from_rotation_y(-out.to_angle())),
                );
                build.add(
                    Cuboid::new(2.08, 0.16, 1.58).into(),
                    &style.wall_top,
                    Transform::from_xyz(sp.x, top_y + 0.08, sp.y)
                        .with_rotation(Quat::from_rotation_y(-out.to_angle())),
                );
            }
        }
    }

    islands(build, arena, style);
}

/// Distance from `p` to the nearest edge of the clearing.
fn clearance(arena: &Arena, p: Vec2) -> f32 {
    let points = &arena.boundary;
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-4)).clamp(0.0, 1.0);
            p.distance(a.lerp(b, t))
        })
        .fold(f32::MAX, f32::min)
}

/// A rough lump of rock, flat on top and tapering to a point. Returns the rock, then its crown.
fn island(radius: f32, depth: f32, seed: u32) -> (Mesh, Mesh) {
    const SIDES: u32 = 9;
    let ring = |level: u32, y: f32, scale: f32| {
        (0..SIDES)
            .map(|i| {
                let roll = seed + level * 101 + i * 7;
                let angle = (i as f32 + (scatter(roll) - 0.5) * 0.6) / SIDES as f32 * TAU;
                let r = radius * scale * (0.78 + scatter(roll + 1) * 0.44);
                let lift = if level == 0 {
                    0.0
                } else {
                    scatter(roll + 2) - 0.5
                };
                Vec3::new(angle.cos() * r, y + lift * depth * 0.12, angle.sin() * r)
            })
            .collect::<Vec<_>>()
    };
    let rings = [
        ring(0, 0.0, 1.0),
        ring(1, -depth * 0.2, 0.9),
        ring(2, -depth * 0.55, 0.52),
    ];
    let tip = Vec3::new(
        (scatter(seed + 3) - 0.5) * radius * 0.5,
        -depth,
        (scatter(seed + 4) - 0.5) * radius * 0.5,
    );
    let (mut rock, mut crown) = (Vec::new(), Vec::new());
    for i in 0..SIDES as usize {
        let j = (i + 1) % SIDES as usize;
        for pair in rings.windows(2) {
            let (upper, lower) = (&pair[0], &pair[1]);
            rock.extend([upper[i], upper[j], lower[j], upper[i], lower[j], lower[i]]);
        }
        rock.extend([rings[2][i], rings[2][j], tip]);
        crown.extend([Vec3::Y * 0.18, rings[0][j], rings[0][i]]);
    }
    let mesh = |points: Vec<Vec3>| {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            points.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        )
        .with_computed_flat_normals()
    };
    (mesh(rock), mesh(crown))
}

/// Ruined islands hanging in the drop all round the clearing, welded into a few drift groups
/// so dozens of distant rocks share a handful of draw calls and transform updates.
fn islands(build: &mut Builder, arena: &Arena, style: &Style) {
    const SPACING: f32 = 6.5;
    const GROUPS: usize = 4;
    let mut groups: [Welds<Surface>; GROUPS] = std::array::from_fn(|_| Welds::new());
    let points = &arena.boundary;
    let mut seed = 4000;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let out = outward(arena, a, b);
        let count = (a.distance(b) / SPACING).ceil().max(1.0) as u32;
        for j in 0..count {
            // A ledge-sized island close by, a big one behind it, then loose boulders.
            for (tier, size, gap, depth) in [
                (0, 1.3, 1.2, 0.8),
                (1, 2.9, 7.5, 2.4),
                (2, 0.35, 0.6, 0.0),
                (3, 0.45, 4.0, 1.0),
            ] {
                seed += 37;
                let t = (j as f32 + scatter(seed)) / count as f32;
                let radius = size * (0.65 + scatter(seed + 1) * 0.8);
                let gap = gap + scatter(seed + 2) * 4.0;
                let p = a.lerp(b, t) + out * (RIM_THICKNESS + radius + gap);
                if point_in_polygon(p, points) || clearance(arena, p) < radius + 1.8 {
                    continue;
                }
                let y = -0.6 - depth - scatter(seed + 5) * 2.6;
                let at = Vec3::new(p.x, y, p.y);
                let bucket = ((scatter(seed + 21) * GROUPS as f32) as usize).min(GROUPS - 1);
                if tier < 2 {
                    build.island(at, radius, seed, style, &mut groups[bucket]);
                } else {
                    build.boulder(at, radius, seed, style, &mut groups[bucket]);
                }
            }
        }
    }
    for (bucket, welded) in groups.into_iter().enumerate() {
        if welded.is_empty() {
            continue;
        }
        let root = build
            .commands
            .spawn((
                ArenaPart,
                Drift {
                    height: 0.0,
                    phase: bucket as f32 * TAU / GROUPS as f32,
                },
                Transform::IDENTITY,
                Visibility::default(),
            ))
            .id();
        for (material, mesh) in welded {
            build.commands.spawn((
                ChildOf(root),
                Mesh3d(build.meshes.add(mesh)),
                MeshMaterial3d(material),
                NotShadowCaster,
            ));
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

/// The same footprint as [`capsule`], cut across into blocks about `length` long.
fn courses([a, b]: [Vec2; 2], radius: f32, length: f32) -> Vec<Vec<Vec2>> {
    const STEPS: usize = 5;
    let along = (b - a).normalize_or(Vec2::X);
    let side = along.perp() * radius;
    let cap = |center: Vec2, start: f32| {
        (0..=STEPS).map(move |i| {
            let angle = start + PI * i as f32 / STEPS as f32;
            center + Vec2::from_angle(angle).rotate(along) * radius
        })
    };
    let count = (a.distance(b) / length).round().max(1.0) as usize;
    (0..count)
        .map(|i| {
            let from = a.lerp(b, i as f32 / count as f32);
            let to = a.lerp(b, (i + 1) as f32 / count as f32);
            let mut outline = Vec::new();
            if i + 1 == count {
                outline.extend(cap(to, -FRAC_PI_2));
            } else {
                outline.extend([to - side, to + side]);
            }
            if i == 0 {
                outline.extend(cap(from, FRAC_PI_2));
            } else {
                outline.extend([from + side, from - side]);
            }
            outline
        })
        .collect()
}

/// A jagged glowing fissure running along the top of a wall and dropping down both faces.
fn fissures([a, b]: [Vec2; 2], radius: f32, heights: &[f32], seed: u32, width: f32) -> Mesh {
    let mut brush = Brush::default();
    let along = (b - a).normalize_or(Vec2::X);
    let side = along.perp();
    let white = [LinearRgba::WHITE; 4];
    let len = a.distance(b).max(0.2);
    let height_at = |t: f32| heights[((t * heights.len() as f32) as usize).min(heights.len() - 1)];
    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);

    // Across the crown, block by block, so it follows each block's height.
    let steps = (len / 0.34).ceil().max(2.0) as u32;
    let mut last: Option<Vec2> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let jag = (scatter(seed + i * 3) - 0.5) * radius * 0.9;
        let p = a.lerp(b, 0.04 + t * 0.92) + side * jag;
        if let Some(q) = last {
            let y = height_at((t - 0.5 / steps as f32).clamp(0.0, 0.999)) + 0.012;
            let across = (p - q).normalize_or_zero().perp() * width / 2.0;
            brush.quad(
                [
                    at(q - across, y),
                    at(p - across, y),
                    at(p + across, y),
                    at(q + across, y),
                ],
                white,
            );
        }
        last = Some(p);
    }
    // Down the faces.
    let drops = (len / 1.25).round().max(1.0) as u32;
    for i in 0..drops {
        let t = (i as f32 + 0.3 + scatter(seed + 71 + i) * 0.4) / drops as f32;
        let top = height_at(t);
        for face in [-1.0, 1.0] {
            let base = a.lerp(b, t) + side * face * (radius + 0.012);
            let mut q = (base, top - 0.02);
            for k in 1..=3u32 {
                let slip = (scatter(seed + i * 11 + k + (face > 0.0) as u32 * 29) - 0.5) * 0.5;
                let next = (base + along * slip, top * (1.0 - k as f32 * 0.27));
                let half = along * width * 0.5 * (1.0 - k as f32 * 0.22);
                brush.quad(
                    [
                        at(q.0 - half, q.1),
                        at(q.0 + half, q.1),
                        at(next.0 + half * 0.6, next.1),
                        at(next.0 - half * 0.6, next.1),
                    ],
                    white,
                );
                q = next;
            }
        }
    }
    brush.mesh()
}

fn pillar(center: Vec2, radius: f32) -> Vec<Vec2> {
    const SIDES: usize = 8;
    let radius = radius * 1.02;
    (0..SIDES)
        .map(|i| center + Vec2::from_angle(i as f32 / SIDES as f32 * TAU + PI / 8.0) * radius)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut floors: ResMut<Assets<Floor>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut patch_mats: ResMut<Assets<PatchMat>>,
    parts: Query<Entity, With<ArenaPart>>,
    mut built: Local<Option<(u32, u32)>>,
) {
    let key = (session.layout, session.game.arena.version);
    if *built == Some(key) {
        return;
    }
    *built = Some(key);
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

        // Pack once per room. The floor shades these cuts on its own stones.
        let count = session.inlays.len().min(uniform.designs.len());
        if count < session.inlays.len() {
            warn!("Floor inlay budget exceeded, drawing the first {count}");
        }
        uniform.counts.z = count as f32;
        uniform.counts.w = f32::from(session.in_hub());
        for (i, design) in session.inlays.iter().take(count).enumerate() {
            let (shape, axis, ring, tone) = match *design {
                Inlay::Strip {
                    center: (x, z),
                    half: (w, h),
                    rotation_deg,
                    tone,
                } => (
                    Vec4::new(x, z, w, h),
                    Vec2::from_angle(rotation_deg.to_radians()),
                    0.,
                    tone,
                ),
                Inlay::Ring {
                    center: (x, z),
                    radius,
                    width,
                    tone,
                } => (Vec4::new(x, z, radius, width * 0.5), Vec2::ZERO, 1., tone),
            };
            let finish = match tone {
                Tone::Paving => 0.,
                Tone::Dark => 1.,
                Tone::Brass => 2.,
            };
            uniform.designs[i] = shape;
            uniform.cuts[i] = Vec4::new(axis.x, axis.y, ring, finish);
        }

        // What the floor gathers shade and growth against.
        let arena = &session.game.arena;
        let standing = arena.walls.iter().filter(|w| w.alive).map(|w| w.seg);
        let mut count = 0;
        for (slot, [a, b]) in uniform.edges.iter_mut().zip(arena.edges().chain(standing)) {
            *slot = Vec4::new(a.x, a.y, b.x, b.y);
            count += 1;
        }
        uniform.counts.x = count as f32;
        for (slot, &(center, radius)) in uniform.posts.iter_mut().zip(&arena.pillars) {
            *slot = Vec4::new(center.x, center.y, radius, 0.0);
        }
        uniform.counts.y = arena.pillars.len().min(POSTS) as f32;
    }
    let arena = &session.game.arena;
    commands.spawn((
        ArenaPart,
        Mesh3d(meshes.add(floor_mesh(arena))),
        MeshMaterial3d(style.ground.clone()),
    ));

    // Shared materials for the 3 special wall classes.
    let mirror_ed = editions.add(make_edition_mat(
        Color::srgb(0.45, 0.92, 0.98),
        LinearRgba::new(0.25, 0.95, 1.15, 1.0),
        0.08,
        0.85,
        EditionKind::Holographic,
        1.25,
        0.15,
    ));
    let mirror_trim = surfaces.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.96, 1.0),
        emissive: LinearRgba::new(0.35, 1.5, 1.8, 1.0),
        unlit: true,
        ..default()
    });
    // Ground patches & floor traps rendered with `patch.wesl`.
    for (index, patch) in arena.patches.iter().enumerate() {
        let mode = match patch.kind {
            PatchKind::Ice => 0.0,
            PatchKind::Tar => 1.0,
            PatchKind::Boost => 2.0,
            PatchKind::Spike => 3.0,
        };
        let aspect = (patch.half.x / patch.half.y.max(0.1)).max(0.25);
        let mat = patch_mats.add(PatchMat {
            data: PatchUniform {
                half: Vec4::new(patch.half.x, patch.half.y, 0.0, 0.0),
                accent: style.glow_color.to_linear().to_vec3().extend(0.0),
                params: Vec4::new(mode, 0.0, aspect, index as f32 * 1.7),
            },
        });
        let yaw = if patch.kind == PatchKind::Boost {
            -patch.dir.y.atan2(patch.dir.x) - FRAC_PI_2
        } else {
            -patch.rot_rad
        };
        let mesh = meshes.add(Rectangle::new(patch.half.x * 2.0, patch.half.y * 2.0));
        commands.spawn((
            ArenaPart,
            PatchView {
                index,
                mat: mat.clone(),
            },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_xyz(patch.center.x, 0.032, patch.center.y)
                .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-FRAC_PI_2)),
            NotShadowCaster,
        ));
        if patch.kind == PatchKind::Spike {
            let cone = Cone {
                radius: 0.18,
                height: 0.95,
            }
            .mesh()
            .resolution(6)
            .build();
            let mut spikes = Welds::new();
            for sx in [-1.0_f32, 0.0, 1.0] {
                for sz in [-1.0_f32, 0.0, 1.0] {
                    let ox = sx * patch.half.x * 0.56;
                    let oz = sz * patch.half.y * 0.56;
                    weld(
                        &mut spikes,
                        cone.clone(),
                        &style.brass,
                        Transform::from_xyz(ox, 0.45, oz),
                    );
                }
            }
            let root = commands
                .spawn((
                    ArenaPart,
                    SpikeCluster {
                        index,
                        base_y: -0.58,
                    },
                    Transform::from_xyz(patch.center.x, -0.58, patch.center.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                    Visibility::default(),
                ))
                .id();
            for (material, mesh) in spikes {
                commands
                    .entity(root)
                    .with_child((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material)));
            }
        }
    }

    let mut build = Builder {
        commands: &mut commands,
        meshes: &mut meshes,
        surfaces: Welds::new(),
        stones: Welds::new(),
    };
    let mut mirror_panes = Welds::new();
    let mut unshadowed = Welds::new();
    rim(&mut build, arena, &style);
    for wall in arena.walls.iter().filter(|w| w.alive) {
        let [a, b] = wall.seg;
        let fp = capsule([a, b], WALL_HALF_THICKNESS);
        let dir = (b - a).normalize_or(Vec2::X);
        let len = a.distance(b).max(0.2);
        let mid = wall.mid();
        let yaw = -dir.y.atan2(dir.x);
        let seed = ((a.x * 31.7 + a.y * 57.3 + b.x * 11.1).abs() * 7.0) as u32;
        match wall.kind {
            WallKind::Stone if landmarks::wall(&mut build, wall.seg, wall.look, &style) => {}
            WallKind::Stone => {
                for (i, block_fp) in courses([a, b], WALL_HALF_THICKNESS, 1.5)
                    .into_iter()
                    .enumerate()
                {
                    let roll = seed + i as u32 * 13;
                    let height = FREE_WALL_HEIGHT * (0.9 + scatter(roll) * 0.16);
                    let side = if i % 2 == 0 {
                        &style.wall_stone
                    } else {
                        &style.wall_alt_stone
                    };
                    build.stone_block(&block_fp, height, 0.16, side, &style.wall_top_stone);
                    if scatter(roll + 5) > 0.55 {
                        let t = (i as f32 + 0.5) * 1.5 / len.max(1.5);
                        let at = a.lerp(b, t.min(0.95));
                        build.moss(Vec3::new(at.x, height, at.y), 0.3, roll, &style);
                    }
                }
            }
            WallKind::Mirror => {
                // Shimmering Holographic crystal reflector mounted inside a sleek brass frame.
                build.block_at(&fp, 0.0, 0.22, 0.03, &style.slate, &style.brass);
                // Panes set a little askew, so each catches the light on its own.
                let panes = (len / 0.7).round().max(1.0) as usize;
                let wide = (len + 0.1) / panes as f32;
                for i in 0..panes {
                    let at = a.lerp(b, (i as f32 + 0.5) / panes as f32);
                    let askew = if i % 2 == 0 { 0.09 } else { -0.09 };
                    weld(
                        &mut mirror_panes,
                        Cuboid::new(wide, 0.92, 0.2).into(),
                        &mirror_ed,
                        Transform::from_xyz(at.x, 0.68, at.y)
                            .with_rotation(Quat::from_rotation_y(yaw + askew)),
                    );
                }
                build.add(
                    Cuboid::new(len + 0.3, 0.11, 0.44).into(),
                    &style.brass,
                    Transform::from_xyz(mid.x, 1.18, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
                weld(
                    &mut unshadowed,
                    Cuboid::new(len + 0.2, 0.06, 0.12).into(),
                    &mirror_trim,
                    Transform::from_xyz(mid.x, 1.26, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
            }
            WallKind::Cracked => {
                // Loose, uneven rubble split by ember-bright fissures: this one can be broken.
                let damaged = wall.hp < wall.max_hp;
                let mut heights = Vec::new();
                for (i, block_fp) in courses([a, b], WALL_HALF_THICKNESS, 0.85)
                    .into_iter()
                    .enumerate()
                {
                    let roll = seed + i as u32 * 17;
                    let mut height = FREE_WALL_HEIGHT * (0.72 + scatter(roll) * 0.3);
                    if damaged {
                        height *= 0.82;
                    }
                    heights.push(height);
                    build.stone_block(
                        &block_fp,
                        height,
                        0.13,
                        &style.wall_stone,
                        &style.wall_top_stone,
                    );
                }
                let width = if damaged { 0.15 } else { 0.085 };
                weld(
                    &mut unshadowed,
                    fissures([a, b], WALL_HALF_THICKNESS, &heights, seed, width),
                    &style.fissure,
                    Transform::IDENTITY,
                );
            }
            WallKind::Grate => {
                // Bronze ironwork lattice: blocks walkers, clearly open for shells and bullets!
                build.block_at(&fp, 0.0, 0.16, 0.02, &style.slate, &style.brass);
                for end in [a, b] {
                    build.add(
                        Cuboid::new(0.46, 1.38, 0.46).into(),
                        &style.wall_alt,
                        Transform::from_xyz(end.x, 0.69, end.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    );
                }
                for rail_y in [0.58_f32, 1.18] {
                    build.add(
                        Cuboid::new(len + 0.15, 0.08, 0.16).into(),
                        &style.brass,
                        Transform::from_xyz(mid.x, rail_y, mid.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    );
                }
                let bars = ((len / 0.82).floor() as usize).max(2);
                for i in 1..bars {
                    let t = i as f32 / bars as f32;
                    let p = a.lerp(b, t);
                    build.add(
                        Cuboid::new(0.08, 1.18, 0.08).into(),
                        &style.brass,
                        Transform::from_xyz(p.x, 0.68, p.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    );
                }
            }
        }
    }
    for (index, &(center, radius)) in arena.pillars.iter().enumerate() {
        let look = arena.pillar_looks.get(index).copied().unwrap_or_default();
        landmarks::landmark(&mut build, look, center, radius, &style);
    }

    // Flat stepping stones and bronze drain rims around every shallow basin.
    for (p, &(center, radius)) in session.water.iter().enumerate() {
        for i in 0..9 {
            let seed = 900 + p as u32 * 31 + i;
            let angle = (i as f32 + scatter(seed) * 0.7) / 9.0 * TAU;
            let dist = radius + 0.34 + scatter(seed + 1) * 0.45;
            let at = center + Vec2::from_angle(angle) * dist;
            if point_in_polygon(at, &arena.boundary) {
                let size = 0.09 + scatter(seed + 2) * 0.14;
                let mat = if i % 3 == 0 {
                    &style.slate
                } else {
                    &style.pale
                };
                build.stone(Vec3::new(at.x, 0.0, at.y), size, seed, mat);
            }
        }
        // Small carved stone spillway block on the bank edge.
        let spout_dir = Vec2::from_angle(p as f32 * 2.1 + 0.8);
        let spout = center + spout_dir * (radius + 0.25);
        if point_in_polygon(spout, &arena.boundary) {
            build.add(
                Cuboid::new(0.46, 0.08, 0.34).into(),
                &style.brass,
                Transform::from_xyz(spout.x, 0.04, spout.y)
                    .with_rotation(Quat::from_rotation_y(-spout_dir.to_angle() + FRAC_PI_2)),
            );
        }
    }
    for (material, mesh) in mirror_panes {
        build.commands.spawn((
            ArenaPart,
            Mesh3d(build.meshes.add(mesh)),
            MeshMaterial3d(material),
        ));
    }
    for (material, mesh) in unshadowed {
        build.commands.spawn((
            ArenaPart,
            Mesh3d(build.meshes.add(mesh)),
            MeshMaterial3d(material),
            NotShadowCaster,
        ));
    }
    build.finish();
}

fn drift_islands(time: Res<Time>, mut islands: Query<(&Drift, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (drift, mut transform) in &mut islands {
        transform.translation.y = drift.height + (t * 0.45 + drift.phase).sin() * 0.22;
    }
}

fn update_arena_lights(
    time: Res<Time>,
    day_cycle: Res<crate::style::DayCycle>,
    mut lights: Query<(
        &ArenaLight,
        &mut PointLight,
        &Transform,
        Option<&mut Visibility>,
    )>,
    mut glows: ResMut<Glows>,
) {
    let t = time.elapsed_secs();
    let flame = LinearRgba::from(Color::srgb(1.0, 0.58, 0.2));
    for (spec, mut light, at, vis) in &mut lights {
        let on = day_cycle.lantern_factor(spec.threshold_offset);
        if on <= 0.001 {
            if light.intensity != 0.0 {
                light.intensity = 0.0;
            }
            if let Some(mut v) = vis {
                v.set_if_neq(Visibility::Hidden);
            }
            continue;
        }
        if let Some(mut v) = vis {
            v.set_if_neq(Visibility::Inherited);
        }
        // Subtle warm brazier flame breath so lit courtyards feel alive without strobing.
        let flicker =
            0.90 + 0.07 * (t * 4.3 + spec.phase).sin() + 0.03 * (t * 9.7 + spec.phase * 1.9).cos();
        let wanted = spec.base_intensity * on * flicker;
        if (light.intensity - wanted).abs() > 25.0 {
            light.intensity = wanted;
        }
        // A candle cluster gets a smaller halo than a brazier.
        let halo = (spec.base_intensity / 160_000.0).clamp(0.35, 1.0);
        glows.air(
            at.translation - Vec3::Y * 0.3,
            1.3 * halo,
            flame,
            0.32 * halo * on * flicker,
        );
    }
}

fn animate_patches(
    time: Res<Time>,
    session: Res<Session>,
    mut patch_mats: ResMut<Assets<PatchMat>>,
    patches: Query<&PatchView>,
    mut spikes: Query<(&SpikeCluster, &mut Transform)>,
) {
    let arena = &session.game.arena;
    for view in &patches {
        let Some(patch) = arena.patches.get(view.index) else {
            continue;
        };
        if patch.kind != PatchKind::Spike {
            continue;
        }
        let wanted = match patch.phase {
            SpikePhase::Idle => 0.0,
            SpikePhase::Armed => (1.0 - patch.timer / SPIKE_ARM_SECS).clamp(0.05, 1.0),
            SpikePhase::Active => 2.0,
            SpikePhase::Cooldown => -1.0,
            SpikePhase::Disabled => -2.0,
        };
        let dirty = patch_mats
            .get(&view.mat)
            .is_some_and(|m| (m.data.params.y - wanted).abs() > 1e-3);
        if dirty && let Some(mut mat) = patch_mats.get_mut(&view.mat) {
            mat.data.params.y = wanted;
        }
    }
    let dt = time.delta_secs().min(0.05);
    for (cluster, mut transform) in &mut spikes {
        let Some(patch) = arena.patches.get(cluster.index) else {
            continue;
        };
        let target_y = match patch.phase {
            SpikePhase::Active => 0.04,
            SpikePhase::Armed => -0.34,
            SpikePhase::Idle | SpikePhase::Cooldown | SpikePhase::Disabled => cluster.base_y,
        };
        let rate = if patch.phase == SpikePhase::Active {
            28.0
        } else {
            9.0
        };
        transform.translation.y +=
            (target_y - transform.translation.y) * (1.0 - (-rate * dt).exp());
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
