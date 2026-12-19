//! Architectural sunlit courtyard: floor, deeply detailed monolith plinth with buttresses,
//! ledges and hanging vines, tall carved ruin colonnades with hanging banners and bronze
//! lanterns, free-standing fluted pillars, urns, stepping stones, and distant stepped aqueduct
//! ruins emerging from horizon mist. Every upright collision face sits exactly where the sim
//! collides.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::arena::{Arena, SPIKE_ARM_SECS, SpikePhase, WALL_HALF_THICKNESS};
use sim::collision::{point_in_polygon, triangulate};
use sim::content::{PatchKind, WallKind};

use crate::GameContent;
use crate::entities::rock;
use crate::mesh::{block, scatter};
use crate::session::Session;
use crate::shading::{
    EditionKind, EditionMat, Floor, PONDS, PatchMat, PatchUniform, StoneMat, Surface,
    make_edition_mat,
};
use crate::style::Style;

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

pub fn plugin(app: &mut App) {
    app.insert_resource(DirectionalLightShadowMap { size: 2048 })
        .add_systems(Startup, spawn_sun)
        .add_systems(
            Update,
            (rebuild, aim_sun, update_arena_lights, animate_patches),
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
            first_cascade_far_bound: 45.0,
            maximum_distance: 90.0,
            ..default()
        }
        .build(),
    ));
}

fn aim_sun(
    session: Res<Session>,
    content: Res<GameContent>,
    day_cycle: Res<crate::style::DayCycle>,
    sun: Single<(&mut Transform, &mut DirectionalLight), With<Sun>>,
) {
    let (mut transform, mut light) = sun.into_inner();
    let base_az = content
        .0
        .content
        .regions
        .get(session.region)
        .map_or(135.0, |r| r.environment.sun_azimuth_deg);
    let az = base_az + day_cycle.azimuth_offset_deg;
    let elev = day_cycle.elevation_deg.clamp(20.0, 56.0);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, az.to_radians(), -elev.to_radians(), 0.0);
    light.color = Color::from(day_cycle.sun_color);
    light.illuminance = day_cycle.sun_illuminance;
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

    fn add_stone(&mut self, mesh: Mesh, material: &Handle<StoneMat>, transform: Transform) {
        self.commands.spawn((
            ArenaPart,
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            transform,
        ));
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

    fn add_no_shadow(&mut self, mesh: Mesh, material: &Handle<Surface>, transform: Transform) {
        self.commands.spawn((
            ArenaPart,
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            transform,
            NotShadowCaster,
        ));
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

    /// A stepped ruin aqueduct / paired monolith arch rising out of the distant canyon haze.
    fn distant_arch(
        &mut self,
        center: Vec2,
        yaw: f32,
        span: f32,
        top_y: f32,
        style: &Style,
        with_lower_tier: bool,
    ) {
        let turn = Quat::from_rotation_y(yaw);
        let right = Vec2::from_angle(-yaw);
        let h = top_y + PLINTH_DEPTH + 10.0;
        for side in [-1.0, 1.0] {
            let p = center + right * (side * span * 0.5);
            self.add_no_shadow(
                Cuboid::new(2.2, h, 2.2).into(),
                &style.cliff,
                Transform::from_xyz(p.x, top_y - h * 0.5, p.y).with_rotation(turn),
            );
            self.add_no_shadow(
                Cuboid::new(2.45, 0.42, 2.45).into(),
                &style.wall_top,
                Transform::from_xyz(p.x, top_y + 0.21, p.y).with_rotation(turn),
            );
        }
        self.add_no_shadow(
            Cuboid::new(span + 2.8, 1.05, 2.0).into(),
            &style.wall_alt,
            Transform::from_xyz(center.x, top_y - 0.52, center.y).with_rotation(turn),
        );
        self.add_no_shadow(
            Cuboid::new(span + 3.1, 0.28, 2.3).into(),
            &style.wall_top,
            Transform::from_xyz(center.x, top_y + 0.14, center.y).with_rotation(turn),
        );
        if with_lower_tier {
            self.add_no_shadow(
                Cuboid::new(span + 1.8, 0.72, 1.65).into(),
                &style.cliff,
                Transform::from_xyz(center.x, top_y - 6.2, center.y).with_rotation(turn),
            );
        }
    }

    /// A slender stone causeway bridge with side parapets stretching outward from the courtyard
    /// into the surrounding cloud sea and canyon walls.
    fn causeway(&mut self, from: Vec2, dir: Vec2, length: f32, y: f32, style: &Style) {
        let mid = from + dir * (length * 0.5);
        let yaw = -dir.to_angle();
        let turn = Quat::from_rotation_y(yaw);
        let side = dir.perp();
        self.add_no_shadow(
            Cuboid::new(length, 1.2, 4.4).into(),
            &style.wall_alt,
            Transform::from_xyz(mid.x, y - 0.6, mid.y).with_rotation(turn),
        );
        self.add_no_shadow(
            Cuboid::new(length, 0.16, 4.6).into(),
            &style.wall_top,
            Transform::from_xyz(mid.x, y + 0.08, mid.y).with_rotation(turn),
        );
        // Parapet curb walls and brass center runner stripe.
        self.add_no_shadow(
            Cuboid::new(length, 0.18, 0.24).into(),
            &style.brass,
            Transform::from_xyz(mid.x, y + 0.09, mid.y).with_rotation(turn),
        );
        for s in [-1.0, 1.0] {
            let p = mid + side * (s * 2.05);
            self.add_no_shadow(
                Cuboid::new(length, 0.65, 0.42).into(),
                &style.wall,
                Transform::from_xyz(p.x, y + 0.40, p.y).with_rotation(turn),
            );
        }
        // Support piers descending through the cloud bank.
        for t in [0.35, 0.72] {
            let pier = from + dir * (length * t);
            let h = PLINTH_DEPTH + y;
            self.add_no_shadow(
                Cuboid::new(1.4, h, 3.4).into(),
                &style.cliff,
                Transform::from_xyz(pier.x, y - h * 0.5, pier.y).with_rotation(turn),
            );
        }
    }

    /// A massive enclosing canyon wall segment wrapping around the outer amphitheatre perimeter.
    fn canyon_wall(
        &mut self,
        center: Vec2,
        yaw: f32,
        width: f32,
        top_y: f32,
        depth: f32,
        style: &Style,
        lit_windows: bool,
    ) {
        let turn = Quat::from_rotation_y(yaw);
        let h = top_y + PLINTH_DEPTH + 10.0;
        self.add_no_shadow(
            Cuboid::new(width, h, depth).into(),
            &style.cliff,
            Transform::from_xyz(center.x, top_y - h * 0.5, center.y).with_rotation(turn),
        );
        // Sunlit top mesa rim.
        self.add_no_shadow(
            Cuboid::new(width * 1.02, 0.65, depth * 1.06).into(),
            &style.wall_top,
            Transform::from_xyz(center.x, top_y + 0.32, center.y).with_rotation(turn),
        );
        // Horizontal stone strata terrace band.
        self.add_no_shadow(
            Cuboid::new(width * 1.03, 1.35, depth * 1.12).into(),
            &style.wall_alt,
            Transform::from_xyz(center.x, top_y - 4.8, center.y).with_rotation(turn),
        );
        if lit_windows {
            // Subtle warm amber sanctuary beacon slits nestled far into the cliff face.
            let right = Vec2::from_angle(-yaw);
            for offset in [-0.28, 0.0, 0.28] {
                let p = center + right * (width * offset);
                self.add_no_shadow(
                    Cuboid::new(0.45, 1.25, depth * 1.04).into(),
                    &style.gold,
                    Transform::from_xyz(p.x, top_y - 2.6, p.y).with_rotation(turn),
                );
            }
        }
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
/// banners and glowing braziers, urns, vines and distant aqueduct ruins.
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

    // Distant multi-tiered aqueducts, causeway bridges and enclosing canyon amphitheatre walls.
    let center = arena.center();
    let max_r = arena
        .boundary
        .iter()
        .map(|p| p.distance(center))
        .fold(14.0, f32::max);

    // Causeway bridges radiating outward from the courtyard into the surrounding cloud sea.
    for (angle, length, y) in [
        (-PI * 0.5, 22.0, -0.4),
        (-PI, 20.0, -1.6),
        (0.0, 20.0, -1.6),
        (PI * 0.76, 16.0, -3.4),
        (PI * 0.24, 16.0, -3.4),
    ] {
        let dir = Vec2::from_angle(angle);
        let start = center + dir * (max_r - 2.0);
        build.causeway(start, dir, length, y, style);
    }

    for (angle, dist, span, top_y, tiered) in [
        (-PI * 0.5, max_r + 12.5, 9.5, 4.2, true),
        (-PI * 0.82, max_r + 13.0, 7.2, 2.4, false),
        (-PI * 0.18, max_r + 13.5, 7.8, 3.0, true),
    ] {
        let pos = center + Vec2::from_angle(angle) * dist;
        build.distant_arch(pos, -(angle + FRAC_PI_2), span, top_y, style, tiered);
    }

    // Sweeping ring of stepped outer canyon citadel walls enclosing the left, back and right
    // horizons (with a lower shelf in the foreground so sightlines stay wide open).
    const WALL_SEGMENTS: u32 = 16;
    for k in 0..WALL_SEGMENTS {
        let angle = k as f32 / WALL_SEGMENTS as f32 * TAU;
        let front = angle.sin() > 0.55;
        let dist = max_r
            + if front {
                26.0
            } else {
                22.0 + scatter(k * 19 + 3) * 11.0
            };
        let at = center + Vec2::from_angle(angle) * dist;
        let width = 18.0 + scatter(k * 23 + 5) * 8.0;
        let top_y = if front {
            -11.5 - scatter(k * 29) * 3.0
        } else {
            1.5 + scatter(k * 31 + 7) * 9.5
        };
        let depth = 7.5 + scatter(k * 37) * 4.5;
        let yaw = -(angle + FRAC_PI_2);
        let lit = !front && k % 3 == 0;
        build.canyon_wall(at, yaw, width, top_y, depth, style, lit);
    }

    for k in 0..14u32 {
        let angle = k as f32 / 14.0 * TAU + scatter(k * 13 + 7) * 0.26;
        if angle.sin() > 0.45 {
            continue;
        }
        let dist = max_r + 9.0 + scatter(k * 29 + 3) * 12.0;
        let at = center + Vec2::from_angle(angle) * dist;
        let w = 2.4 + scatter(k * 17 + 1) * 3.2;
        let d = 2.2 + scatter(k * 31 + 9) * 3.0;
        let top_y = -1.8 + scatter(k * 37 + 2) * 8.5;
        let h = top_y + PLINTH_DEPTH + 10.0;
        let yaw = scatter(k * 41) * 0.28;
        build.add_no_shadow(
            Cuboid::new(w, h, d).into(),
            if k % 2 == 0 {
                &style.cliff
            } else {
                &style.wall_alt
            },
            Transform::from_xyz(at.x, top_y - h * 0.5, at.y)
                .with_rotation(Quat::from_rotation_y(yaw)),
        );
        build.add_no_shadow(
            Cuboid::new(w * 1.08, 0.36, d * 1.08).into(),
            &style.wall_top,
            Transform::from_xyz(at.x, top_y + 0.18, at.y).with_rotation(Quat::from_rotation_y(yaw)),
        );
        if k % 4 == 0 {
            build.add_no_shadow(
                Cuboid::new(w * 0.22, 1.4, d * 1.03).into(),
                &style.brass,
                Transform::from_xyz(at.x, top_y - 1.6, at.y)
                    .with_rotation(Quat::from_rotation_y(yaw)),
            );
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
    let crack_glow = surfaces.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.62, 0.18),
        emissive: LinearRgba::new(1.8, 0.78, 0.14, 1.0),
        unlit: true,
        ..default()
    });
    let crack_dark = surfaces.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.12, 0.12),
        perceptual_roughness: 0.95,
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
                color: Vec4::new(0.6, 0.85, 0.95, 0.82),
                accent: Vec4::new(0.2, 1.0, 0.95, 0.0),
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
            let cone = meshes.add(
                Cone {
                    radius: 0.18,
                    height: 0.95,
                }
                .mesh()
                .resolution(6)
                .build(),
            );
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
            for sx in [-1.0_f32, 0.0, 1.0] {
                for sz in [-1.0_f32, 0.0, 1.0] {
                    let ox = sx * patch.half.x * 0.56;
                    let oz = sz * patch.half.y * 0.56;
                    commands.entity(root).with_child((
                        Mesh3d(cone.clone()),
                        MeshMaterial3d(style.brass.clone()),
                        Transform::from_xyz(ox, 0.45, oz),
                    ));
                }
            }
        }
    }

    let mut build = Builder {
        commands: &mut commands,
        meshes: &mut meshes,
    };
    rim(&mut build, arena, &style);
    for wall in arena.walls.iter().filter(|w| w.alive) {
        let [a, b] = wall.seg;
        let fp = capsule([a, b], WALL_HALF_THICKNESS);
        let dir = (b - a).normalize_or(Vec2::X);
        let len = a.distance(b).max(0.2);
        let mid = wall.mid();
        let yaw = -dir.y.atan2(dir.x);
        match wall.kind {
            WallKind::Stone => {
                build.stone_block(
                    &fp,
                    FREE_WALL_HEIGHT,
                    BEVEL * 0.85,
                    &style.wall_stone,
                    &style.wall_top_stone,
                );
                build.block_at(
                    &fp,
                    FREE_WALL_HEIGHT - 0.24,
                    0.05,
                    0.0,
                    &style.brass,
                    &style.brass,
                );
                build.stone_block_at(
                    &fp,
                    0.0,
                    0.14,
                    0.0,
                    &style.cliff_stone,
                    &style.wall_alt_stone,
                );
            }
            WallKind::Mirror => {
                // Shimmering Holographic crystal reflector mounted inside a sleek brass frame.
                build.block_at(&fp, 0.0, 0.22, 0.03, &style.slate, &style.brass);
                build.commands.spawn((
                    ArenaPart,
                    Mesh3d(build.meshes.add(Cuboid::new(len + 0.1, 0.92, 0.26))),
                    MeshMaterial3d(mirror_ed.clone()),
                    Transform::from_xyz(mid.x, 0.68, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                ));
                build.commands.spawn((
                    ArenaPart,
                    Mesh3d(build.meshes.add(Cuboid::new(len + 0.3, 0.11, 0.44))),
                    MeshMaterial3d(style.brass.clone()),
                    Transform::from_xyz(mid.x, 1.18, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                ));
                build.commands.spawn((
                    ArenaPart,
                    Mesh3d(build.meshes.add(Cuboid::new(len + 0.2, 0.06, 0.12))),
                    MeshMaterial3d(mirror_trim.clone()),
                    Transform::from_xyz(mid.x, 1.26, mid.y)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                    NotShadowCaster,
                ));
            }
            WallKind::Cracked => {
                // Fractured masonry with dark fissures and warm amber seams showing destructibility.
                let damaged = wall.hp < wall.max_hp;
                build.stone_block(
                    &fp,
                    FREE_WALL_HEIGHT,
                    BEVEL * 0.7,
                    &style.wall_alt_stone,
                    &style.cliff_stone,
                );
                let seam_count = ((len / 1.4).round() as usize).max(2);
                for s in 0..seam_count {
                    let frac = (s as f32 + 0.5) / seam_count as f32 - 0.5;
                    let off = dir * (frac * len);
                    let tilt = if s % 2 == 0 { 0.36 } else { -0.38 };
                    let thick = if damaged { 0.14 } else { 0.09 };
                    build.commands.spawn((
                        ArenaPart,
                        Mesh3d(
                            build
                                .meshes
                                .add(Cuboid::new(thick, FREE_WALL_HEIGHT + 0.06, 0.68)),
                        ),
                        MeshMaterial3d(if damaged || s % 2 == 0 {
                            crack_glow.clone()
                        } else {
                            crack_dark.clone()
                        }),
                        Transform::from_xyz(mid.x + off.x, FREE_WALL_HEIGHT * 0.52, mid.y + off.y)
                            .with_rotation(
                                Quat::from_rotation_y(yaw) * Quat::from_rotation_z(tilt),
                            ),
                        NotShadowCaster,
                    ));
                }
            }
            WallKind::Grate => {
                // Bronze ironwork lattice: blocks walkers, clearly open for shells and bullets!
                build.block_at(&fp, 0.0, 0.16, 0.02, &style.slate, &style.brass);
                for end in [a, b] {
                    build.commands.spawn((
                        ArenaPart,
                        Mesh3d(build.meshes.add(Cuboid::new(0.46, 1.38, 0.46))),
                        MeshMaterial3d(style.wall_alt.clone()),
                        Transform::from_xyz(end.x, 0.69, end.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    ));
                }
                for rail_y in [0.58_f32, 1.18] {
                    build.commands.spawn((
                        ArenaPart,
                        Mesh3d(build.meshes.add(Cuboid::new(len + 0.15, 0.08, 0.16))),
                        MeshMaterial3d(style.brass.clone()),
                        Transform::from_xyz(mid.x, rail_y, mid.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    ));
                }
                let bars = ((len / 0.82).floor() as usize).max(2);
                for i in 1..bars {
                    let t = i as f32 / bars as f32;
                    let p = a.lerp(b, t);
                    build.commands.spawn((
                        ArenaPart,
                        Mesh3d(build.meshes.add(Cuboid::new(0.08, 1.18, 0.08))),
                        MeshMaterial3d(style.brass.clone()),
                        Transform::from_xyz(p.x, 0.68, p.y)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                    ));
                }
            }
        }
    }
    for &(center, radius) in &arena.pillars {
        let fp = pillar(center, radius);
        build.stone_block(
            &fp,
            PILLAR_HEIGHT,
            BEVEL * 1.15,
            &style.wall_stone,
            &style.wall_top_stone,
        );
        let base_ring = pillar(center, radius * 1.035);
        build.block_at(&base_ring, 0.0, 0.24, 0.02, &style.slate, &style.brass);
        build.block_at(
            &base_ring,
            PILLAR_HEIGHT - 0.42,
            0.12,
            0.02,
            &style.brass,
            &style.brass,
        );
        // Recessed vertical fluting ribs and small corner brass accents.
        for i in 0..8 {
            let ang = i as f32 / 8.0 * TAU;
            let off = Vec2::from_angle(ang) * (radius * 0.96);
            build.add(
                Cuboid::new(0.14, PILLAR_HEIGHT - 0.85, 0.10).into(),
                &style.wall_alt,
                Transform::from_xyz(center.x + off.x, PILLAR_HEIGHT * 0.48, center.y + off.y)
                    .with_rotation(Quat::from_rotation_y(-ang + FRAC_PI_2)),
            );
        }
        // Subtle glowing brass finial perched cleanly on top of each courtyard pillar.
        build.lantern(
            Vec3::new(center.x, PILLAR_HEIGHT + 0.02, center.y),
            0.62,
            &style,
        );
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
}

fn update_arena_lights(
    time: Res<Time>,
    day_cycle: Res<crate::style::DayCycle>,
    mut lights: Query<(&ArenaLight, &mut PointLight)>,
) {
    let t = time.elapsed_secs();
    for (spec, mut light) in &mut lights {
        let on = day_cycle.lantern_factor(spec.threshold_offset);
        if on <= 0.001 {
            light.intensity = 0.0;
            continue;
        }
        // Subtle warm brazier flame breath so lit courtyards feel alive without strobing.
        let flicker =
            0.90 + 0.07 * (t * 4.3 + spec.phase).sin() + 0.03 * (t * 9.7 + spec.phase * 1.9).cos();
        light.intensity = spec.base_intensity * on * flicker;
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
        let Some(mut mat) = patch_mats.get_mut(&view.mat) else {
            continue;
        };
        mat.data.params.y = match patch.phase {
            SpikePhase::Idle => 0.0,
            SpikePhase::Armed => (1.0 - patch.timer / SPIKE_ARM_SECS).clamp(0.05, 1.0),
            SpikePhase::Active => 2.0,
            SpikePhase::Cooldown => -1.0,
            SpikePhase::Disabled => -2.0,
        };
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
