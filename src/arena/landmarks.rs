//! The fixed things a room is laid out around: what stands where the sim has a pillar, what a
//! wall is built as, and the paving let into the floor.
//!
//! The collision faces are the sim's, so whatever is drawn fills its circle or capsule at the
//! height shells travel.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::collision::point_in_polygon;
use sim::content::{Inlay, PillarLook, Tone, WallLook};

use super::{
    ArenaLight, ArenaPart, BEVEL, Builder, PILLAR_HEIGHT, capsule, courses, faceted,
    pillar as octagon,
};
use crate::entities::rock;
use crate::mesh::scatter;
use crate::style::Style;

/// Width of the joint left between two flags.
const JOINT: f32 = 0.08;
/// About how long a flag is.
const FLAG: f32 = 1.15;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn frustum(below: f32, above: f32, height: f32, sides: u32) -> Mesh {
    faceted(
        ConicalFrustum {
            radius_top: above,
            radius_bottom: below,
            height,
        }
        .mesh()
        .resolution(sides)
        .build(),
    )
}

fn drum(radius: f32, height: f32, sides: u32) -> Mesh {
    faceted(
        Cylinder::new(radius, height)
            .mesh()
            .resolution(sides)
            .build(),
    )
}

fn gem(radius: f32) -> Mesh {
    faceted(
        Sphere::new(radius)
            .mesh()
            .ico(0)
            .expect("no subdivision is always valid"),
    )
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}

impl Builder<'_, '_, '_> {
    /// Stands a shape on `base`.
    fn stand(&mut self, mesh: Mesh, height: f32, material: &Handle<StandardMaterial>, base: Vec3) {
        self.add(
            mesh,
            material,
            Transform::from_translation(base + Vec3::Y * height / 2.0),
        );
    }

    /// A square bar from one point to another.
    fn strut(&mut self, from: Vec3, to: Vec3, thick: f32, material: &Handle<StandardMaterial>) {
        let along = to - from;
        self.add(
            Cuboid::new(thick, along.length(), thick).into(),
            material,
            Transform::from_translation((from + to) / 2.0).with_rotation(Quat::from_rotation_arc(
                Vec3::Y,
                along.normalize_or(Vec3::Y),
            )),
        );
    }

    /// A warm light that comes up at dusk.
    fn hearth(&mut self, position: Vec3, strength: f32) {
        let seed = ((position.x * 7.3 + position.z * 13.7).abs() * 100.0) as u32;
        self.commands.spawn((
            ArenaPart,
            ArenaLight {
                base_intensity: 210_000.0 * strength,
                phase: scatter(seed) * TAU,
                threshold_offset: (scatter(seed + 17) - 0.5) * 0.22,
            },
            PointLight {
                color: Color::srgb(1.0, 0.6, 0.26),
                intensity: 0.0,
                range: 12.0 + 6.0 * strength,
                radius: 0.4,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(position),
        ));
    }
}

/// Draws whatever stands on one of the sim's pillars.
pub(super) fn landmark(
    build: &mut Builder,
    look: PillarLook,
    center: Vec2,
    radius: f32,
    style: &Style,
) {
    let seed = ((center.x * 41.3 + center.y * 17.9).abs() * 10.0) as u32;
    match look {
        PillarLook::Column => column(build, center, radius, style),
        PillarLook::Statue => statue(build, center, radius, style),
        PillarLook::Tree => tree(build, center, radius, seed, style),
        PillarLook::Furnace => furnace(build, center, radius, style),
        PillarLook::Stack => stack(build, center, radius, seed, style),
        PillarLook::Well => well(build, center, radius, style),
        PillarLook::Rock => boulder(build, center, radius, seed, style),
    }
}

fn column(build: &mut Builder, center: Vec2, radius: f32, style: &Style) {
    build.stone_block(
        &octagon(center, radius),
        PILLAR_HEIGHT,
        BEVEL * 1.15,
        &style.wall_stone,
        &style.wall_top_stone,
    );
    let base_ring = octagon(center, radius * 1.035);
    build.block_at(&base_ring, 0.0, 0.24, 0.02, &style.slate, &style.brass);
    build.block_at(
        &base_ring,
        PILLAR_HEIGHT - 0.42,
        0.12,
        0.02,
        &style.brass,
        &style.brass,
    );
    // Recessed vertical fluting ribs.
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
    // Subtle glowing brass finial perched cleanly on top.
    build.lantern(
        Vec3::new(center.x, PILLAR_HEIGHT + 0.02, center.y),
        0.62,
        style,
    );
}

/// A robed guardian with a spear, on a two-step plinth.
fn statue(build: &mut Builder, center: Vec2, radius: f32, style: &Style) {
    build.stone_block(
        &octagon(center, radius),
        0.85,
        BEVEL,
        &style.wall_stone,
        &style.wall_top_stone,
    );
    build.block_at(
        &octagon(center, radius * 1.035),
        0.0,
        0.2,
        0.02,
        &style.slate,
        &style.brass,
    );
    build.stone_block_at(
        &octagon(center, radius * 0.68),
        0.85,
        0.34,
        BEVEL,
        &style.wall_alt_stone,
        &style.wall_top_stone,
    );
    let s = radius.clamp(1.1, 1.8);
    let foot = v(center.x, 1.19, center.y);
    let up = |y: f32| foot + Vec3::Y * y;
    build.stand(
        frustum(s * 0.42, s * 0.24, 1.25, 7),
        1.25,
        &style.pale,
        foot,
    );
    build.stand(drum(s * 0.30, 0.12, 7), 0.12, &style.brass, up(0.62));
    build.add(
        Cuboid::new(s * 0.74, 0.24, s * 0.40).into(),
        &style.pale,
        Transform::from_translation(up(1.32)),
    );
    build.add(
        gem(s * 0.20),
        &style.pale,
        Transform::from_translation(up(1.62)),
    );
    build.stand(
        frustum(s * 0.26, 0.02, 0.40, 7),
        0.40,
        &style.wall,
        up(1.70) - Vec3::Z * 0.04,
    );
    for side in [-1.0, 1.0] {
        build.strut(
            up(1.34) + Vec3::X * side * s * 0.34,
            up(0.92) + v(side * s * 0.46, 0.0, 0.14),
            s * 0.13,
            &style.pale,
        );
    }
    let spear = v(s * 0.50, 0.0, 0.16);
    build.strut(foot + spear, up(2.05) + spear, 0.08, &style.brass);
    build.stand(
        faceted(
            Cone {
                radius: 0.13,
                height: 0.42,
            }
            .mesh()
            .resolution(4)
            .build(),
        ),
        0.42,
        &style.brass,
        up(2.05) + spear,
    );
}

/// An old tree in a raised stone bed.
fn tree(build: &mut Builder, center: Vec2, radius: f32, seed: u32, style: &Style) {
    build.stone_block(
        &octagon(center, radius),
        0.55,
        BEVEL,
        &style.wall_stone,
        &style.wall_top_stone,
    );
    build.block_at(
        &octagon(center, radius * 0.80),
        0.55,
        0.04,
        0.0,
        &style.wood,
        &style.wood,
    );
    let soil = v(center.x, 0.58, center.y);
    let fork = soil + v(radius * 0.06, 1.25, 0.0);
    build.stand(
        frustum(radius * 0.24, radius * 0.15, 1.3, 6),
        1.3,
        &style.wood,
        soil,
    );
    for (i, lean) in [(-0.45, 0.20), (0.48, -0.10), (0.05, -0.45)]
        .into_iter()
        .enumerate()
    {
        let tip = fork + v(lean.0 * radius, 0.55 + 0.15 * i as f32, lean.1 * radius);
        build.strut(fork, tip, radius * 0.11, &style.wood);
    }
    for i in 0..3 {
        let dir = Vec2::from_angle(i as f32 / 3.0 * TAU + 0.7) * radius;
        build.strut(
            soil + v(dir.x * 0.52, 0.02, dir.y * 0.52),
            soil + v(dir.x * 0.08, 0.38, dir.y * 0.08),
            radius * 0.10,
            &style.wood,
        );
    }
    // The crown: one dark mass with sunlit clumps around it.
    let crown = v(center.x, 2.55, center.y);
    build.add(
        rock(radius * 0.60, seed),
        &style.grass,
        Transform::from_translation(crown).with_scale(v(1.0, 0.78, 1.0)),
    );
    for i in 0..5u32 {
        let dir = Vec2::from_angle(i as f32 / 5.0 * TAU + scatter(seed + i) * 0.6) * radius * 0.48;
        let lift = scatter(seed + 40 + i) * 0.7 - 0.3;
        let material = if i % 2 == 0 {
            &style.leaf
        } else {
            &style.grass
        };
        build.add(
            rock(radius * 0.40, seed + i + 1),
            material,
            Transform::from_translation(crown + v(dir.x, lift, dir.y))
                .with_scale(v(1.0, 0.72, 1.0)),
        );
    }
    for i in 0..4u32 {
        let dir = Vec2::from_angle(i as f32 / 4.0 * TAU + 0.3) * radius * 0.6;
        build.moss(soil + v(dir.x, 0.02, dir.y), 0.22, seed + 60 + i * 9, style);
    }
}

/// A domed kiln with its mouth to the viewer.
fn furnace(build: &mut Builder, center: Vec2, radius: f32, style: &Style) {
    build.stone_block(
        &octagon(center, radius),
        0.6,
        BEVEL,
        &style.wall_alt_stone,
        &style.wall_top_stone,
    );
    build.block_at(
        &octagon(center, radius * 1.035),
        0.0,
        0.16,
        0.02,
        &style.slate,
        &style.brass,
    );
    let ground = v(center.x, 0.6, center.y);
    build.stand(
        frustum(radius * 0.92, radius * 0.66, 0.95, 8),
        0.95,
        &style.cliff,
        ground,
    );
    build.stand(
        frustum(radius * 0.66, radius * 0.30, 0.45, 8),
        0.45,
        &style.wall,
        ground + Vec3::Y * 0.95,
    );
    build.stand(
        drum(radius * 0.70, 0.10, 8),
        0.10,
        &style.brass,
        ground + Vec3::Y * 0.90,
    );
    let flue = ground + v(0.0, 1.2, -radius * 0.30);
    build.stand(drum(radius * 0.19, 0.95, 6), 0.95, &style.slate, flue);
    build.stand(
        drum(radius * 0.24, 0.14, 6),
        0.14,
        &style.brass,
        flue + Vec3::Y * 0.95,
    );
    build.stand(
        drum(radius * 0.13, 0.02, 6),
        0.02,
        &style.fire,
        flue + Vec3::Y * 1.09,
    );

    let mouth = center.y + radius * 0.80;
    let wide = (radius * 0.70).min(1.4);
    build.add(
        Cuboid::new(wide + 0.22, 0.72, 0.20).into(),
        &style.ink,
        at(center.x, 0.98, mouth),
    );
    build.add(
        Cuboid::new(wide + 0.34, 0.14, 0.26).into(),
        &style.brass,
        at(center.x, 1.40, mouth),
    );
    build.add(
        Cuboid::new(wide, 0.46, 0.06).into(),
        &style.fire,
        at(center.x, 0.90, mouth + 0.09),
    );
    for i in 0..3 {
        let x = center.x + (i as f32 - 1.0) * wide * 0.28;
        build.add(
            Cuboid::new(0.07, 0.56, 0.07).into(),
            &style.ink,
            at(x, 0.94, mouth + 0.14),
        );
    }
    build.hearth(v(center.x, 1.1, center.y + radius + 0.5), 0.8);
}

/// Goods heaped on a timber loading stage.
fn stack(build: &mut Builder, center: Vec2, radius: f32, seed: u32, style: &Style) {
    let deck = octagon(center, radius);
    build.block(&deck, 0.55, 0.07, &style.wood, &style.timber);
    build.block_at(
        &octagon(center, radius * 1.02),
        0.34,
        0.09,
        0.0,
        &style.ink,
        &style.ink,
    );
    let top = v(center.x, 0.55, center.y);
    let crates = [
        (-0.34, -0.24, 0.0, 0.66, 0.15),
        (0.30, -0.36, 0.0, 0.52, -0.3),
        (-0.30, -0.20, 0.66, 0.46, 0.7),
    ];
    for (x, z, lift, size, turn) in crates {
        let size = size * radius.min(1.8) * 0.9;
        let spot = top
            + v(
                x * radius,
                lift * radius.min(1.8) * 0.9 + size / 2.0,
                z * radius,
            );
        let turn = Quat::from_rotation_y(turn);
        build.add(
            Cuboid::from_length(size).into(),
            &style.timber,
            Transform::from_translation(spot).with_rotation(turn),
        );
        for y in [-0.44, 0.44] {
            build.add(
                Cuboid::new(size * 1.06, size * 0.11, size * 1.06).into(),
                &style.wood,
                Transform::from_translation(spot + Vec3::Y * y * size).with_rotation(turn),
            );
        }
    }
    let cask = top + v(radius * 0.42, 0.0, radius * 0.14);
    build.stand(frustum(0.34, 0.44, 0.4, 9), 0.4, &style.timber, cask);
    build.stand(
        frustum(0.44, 0.34, 0.4, 9),
        0.4,
        &style.timber,
        cask + Vec3::Y * 0.4,
    );
    build.stand(drum(0.45, 0.06, 9), 0.06, &style.ink, cask + Vec3::Y * 0.37);
    for i in 0..3u32 {
        let spot = top
            + v(
                (-0.30 + i as f32 * 0.24) * radius,
                0.18,
                (0.46 - i as f32 * 0.04) * radius,
            );
        build.add(
            rock(0.30, seed + i),
            &style.burlap,
            Transform::from_translation(spot).with_scale(v(1.0, 0.68, 0.85)),
        );
    }
}

/// A round stone well with its winding beam.
fn well(build: &mut Builder, center: Vec2, radius: f32, style: &Style) {
    build.stone_block(
        &octagon(center, radius),
        0.72,
        BEVEL * 1.2,
        &style.wall_stone,
        &style.wall_top_stone,
    );
    let rim = v(center.x, 0.72, center.y);
    build.stand(drum(radius * 0.74, 0.02, 12), 0.02, &style.ink, rim);
    build.stand(
        drum(radius * 0.62, 0.025, 12),
        0.025,
        &style.deep,
        rim + Vec3::Y * 0.02,
    );
    for side in [-1.0, 1.0] {
        let post = rim + v(side * radius * 0.83, 0.0, 0.0);
        build.strut(post, post + Vec3::Y * 1.55, 0.17, &style.wood);
    }
    let beam = rim + Vec3::Y * 1.55;
    build.strut(
        beam - Vec3::X * radius * 0.98,
        beam + Vec3::X * radius * 0.98,
        0.17,
        &style.wood,
    );
    build.add(
        Torus::new(0.10, 0.17).into(),
        &style.brass,
        Transform::from_translation(beam - Vec3::Y * 0.14)
            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    build.strut(
        beam - Vec3::Y * 0.2,
        beam - Vec3::Y * 0.95,
        0.035,
        &style.ink,
    );
    build.stand(
        frustum(0.20, 0.27, 0.34, 8),
        0.34,
        &style.timber,
        beam - Vec3::Y * 1.28,
    );
}

/// Living rock the builders worked around.
fn boulder(build: &mut Builder, center: Vec2, radius: f32, seed: u32, style: &Style) {
    const SIDES: u32 = 9;
    let foot: Vec<Vec2> = (0..SIDES)
        .map(|i| {
            let angle = i as f32 / SIDES as f32 * TAU;
            center + Vec2::from_angle(angle) * radius * (0.98 + scatter(seed + i) * 0.07)
        })
        .collect();
    build.block(&foot, 0.55, 0.22, &style.wall_alt, &style.wall_alt);
    build.add(
        rock(radius * 0.93, seed),
        &style.wall,
        at(center.x, radius * 0.22 + 0.3, center.y).with_scale(v(1.0, 0.70, 1.0)),
    );
    for i in 0..3u32 {
        let dir = Vec2::from_angle(i as f32 / 3.0 * TAU + scatter(seed + 7) * TAU) * radius * 0.42;
        let size = radius * (0.34 + scatter(seed + 20 + i) * 0.18);
        let height = 0.5 + radius * 0.42 + scatter(seed + 30 + i) * radius * 0.2;
        build.add(
            rock(size, seed + 11 + i),
            &style.wall_alt,
            at(center.x + dir.x, height, center.y + dir.y).with_scale(v(1.0, 0.8, 1.0)),
        );
    }
    build.moss(
        v(center.x, 0.4 + radius * 0.82, center.y),
        radius * 0.24,
        seed + 50,
        style,
    );
}

/// Draws a stone wall built as something other than plain masonry. `false` leaves it to the caller.
pub(super) fn wall(build: &mut Builder, seg: [Vec2; 2], look: WallLook, style: &Style) -> bool {
    let seed = ((seg[0].x * 31.7 + seg[0].y * 57.3 + seg[1].x * 11.1).abs() * 7.0) as u32;
    match look {
        WallLook::Masonry => return false,
        WallLook::Hedge => hedge(build, seg, seed, style),
        WallLook::Tomb => tombs(build, seg, style),
        WallLook::Counter => counter(build, seg, seed, style),
    }
    true
}

/// Clipped greenery over a stone kerb.
fn hedge(build: &mut Builder, [a, b]: [Vec2; 2], seed: u32, style: &Style) {
    build.stone_block(
        &capsule([a, b], WALL_HALF_THICKNESS),
        0.3,
        0.05,
        &style.wall_stone,
        &style.wall_top_stone,
    );
    build.block_at(
        &capsule([a, b], WALL_HALF_THICKNESS * 0.94),
        0.3,
        0.62,
        0.2,
        &style.grass,
        &style.grass,
    );
    let side = (b - a).normalize_or(Vec2::X).perp();
    let clumps = (a.distance(b) / 0.52).ceil().max(1.0) as u32;
    for i in 0..=clumps {
        let roll = seed + i * 13;
        let along = a.lerp(b, i as f32 / clumps as f32);
        let spot = along + side * (scatter(roll) - 0.5) * 0.22;
        let material = if i % 3 == 1 {
            &style.leaf
        } else {
            &style.grass
        };
        build.add(
            rock(0.27 + scatter(roll + 1) * 0.10, roll),
            material,
            at(spot.x, 0.88 + scatter(roll + 2) * 0.14, spot.y).with_scale(v(1.0, 0.7, 1.0)),
        );
    }
}

/// A row of stone chests with brass-bound lids.
fn tombs(build: &mut Builder, [a, b]: [Vec2; 2], style: &Style) {
    let along = (b - a).normalize_or(Vec2::X);
    let side = along.perp();
    let length = a.distance(b);
    let count = (length / 1.9).round().max(1.0) as usize;
    for footprint in courses([a, b], WALL_HALF_THICKNESS, length / count as f32) {
        build.stone_block(
            &footprint,
            0.24,
            0.03,
            &style.wall_alt_stone,
            &style.wall_alt_stone,
        );
    }
    let each = length / count as f32;
    let yaw = Quat::from_rotation_y(-along.to_angle());
    for i in 0..count {
        let middle = a + along * each * (i as f32 + 0.5);
        let chest = |grow: f32, width: f32| {
            let (long, wide) = (along * (each / 2.0 + grow), side * width);
            vec![
                middle - long - wide,
                middle + long - wide,
                middle + long + wide,
                middle - long + wide,
            ]
        };
        build.stone_block_at(
            &chest(-0.10, WALL_HALF_THICKNESS * 0.92),
            0.24,
            0.48,
            0.05,
            &style.wall_stone,
            &style.wall_top_stone,
        );
        build.block_at(
            &chest(-0.05, WALL_HALF_THICKNESS * 1.04),
            0.72,
            0.16,
            0.08,
            &style.pale,
            &style.pale,
        );
        // A brass cross on the lid.
        let lid = v(middle.x, 0.90, middle.y);
        build.add(
            Cuboid::new(each * 0.52, 0.05, 0.08).into(),
            &style.brass,
            Transform::from_translation(lid).with_rotation(yaw),
        );
        build.add(
            Cuboid::new(0.08, 0.05, WALL_HALF_THICKNESS * 1.3).into(),
            &style.brass,
            Transform::from_translation(lid - yaw * Vec3::X * each * 0.10).with_rotation(yaw),
        );
        // A round-headed stone on the far side, turned to the viewer.
        let head = middle
            - Vec2::Y
                * if along.x.abs() >= along.y.abs() {
                    WALL_HALF_THICKNESS * 0.75
                } else {
                    each * 0.40
                };
        let width = WALL_HALF_THICKNESS * 2.0;
        build.add(
            Cuboid::new(width, 0.50, 0.15).into(),
            &style.wall_top,
            at(head.x, 1.11, head.y),
        );
        build.add(
            drum(width / 2.0, 0.15, 10),
            &style.wall_top,
            at(head.x, 1.36, head.y).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        );
    }
}

/// A trader's counter, still laid with wares.
fn counter(build: &mut Builder, [a, b]: [Vec2; 2], seed: u32, style: &Style) {
    build.block(
        &capsule([a, b], WALL_HALF_THICKNESS),
        0.66,
        0.03,
        &style.wood,
        &style.wood,
    );
    build.block_at(
        &capsule([a, b], WALL_HALF_THICKNESS * 1.06),
        0.66,
        0.12,
        0.03,
        &style.timber,
        &style.timber,
    );
    let along = (b - a).normalize_or(Vec2::X);
    let side = along.perp() * 0.18;
    let (from, to) = (a + along * 0.3, b - along * 0.3);
    build.block_at(
        &[from - side, to - side, to + side, from + side],
        0.78,
        0.02,
        0.0,
        &style.cloth,
        &style.cloth,
    );
    let wares = (a.distance(b) / 0.85).floor().max(1.0) as u32;
    for i in 0..wares {
        let roll = seed + i * 19;
        let spot = a.lerp(b, (i as f32 + 0.5) / wares as f32);
        match (scatter(roll) * 3.0) as u32 {
            0 => {
                build.stand(
                    frustum(0.12, 0.19, 0.22, 7),
                    0.22,
                    &style.clay,
                    v(spot.x, 0.80, spot.y),
                );
                build.stand(
                    drum(0.11, 0.07, 7),
                    0.07,
                    &style.clay,
                    v(spot.x, 1.02, spot.y),
                );
            }
            1 => {
                for j in 0..3u32 {
                    let off = Vec2::from_angle(j as f32 / 3.0 * TAU) * 0.11;
                    build.add(
                        gem(0.11),
                        &style.leaf,
                        at(spot.x + off.x, 0.88, spot.y + off.y),
                    );
                }
            }
            _ => build.add(
                Cuboid::new(0.34, 0.16, 0.26).into(),
                &style.linen,
                at(spot.x, 0.88, spot.y)
                    .with_rotation(Quat::from_rotation_y(scatter(roll + 1) * PI)),
            ),
        }
    }
}

/// Flat faces gathered into one mesh per colour.
#[derive(Default)]
struct Sheet {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Sheet {
    /// A four-cornered flag lying face up, corners given in order round it.
    fn flag(&mut self, corners: [Vec2; 4], height: f32) {
        let first = self.positions.len() as u32;
        self.positions.extend(corners.map(|p| [p.x, height, p.y]));
        // Seen from above, floor coordinates run clockwise when their winding is positive.
        let turned = (corners[1] - corners[0]).perp_dot(corners[2] - corners[0]) > 0.0;
        let order: [u32; 6] = if turned {
            [0, 2, 1, 0, 3, 2]
        } else {
            [0, 1, 2, 0, 2, 3]
        };
        self.indices.extend(order.map(|i| first + i));
    }

    fn mesh(self) -> Mesh {
        let normals = vec![[0.0, 1.0, 0.0]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Lays a room's floor designs, leaving out whatever would cover water or hang over the edge.
pub(super) fn inlays(
    build: &mut Builder,
    designs: &[Inlay],
    arena: &Arena,
    water: &[(Vec2, f32)],
    style: &Style,
) {
    let mut sheets: [Sheet; 4] = Default::default();
    let dry = |corners: &[Vec2; 4]| {
        corners.iter().all(|&p| {
            point_in_polygon(p, &arena.boundary)
                && water.iter().all(|&(c, r)| p.distance(c) > r + 0.2)
        })
    };
    for (order, design) in designs.iter().enumerate() {
        // Later designs lie a hair higher, and brass lies over stone.
        let height = |tone: Tone| {
            let tier = match tone {
                Tone::Paving => 0.006,
                Tone::Dark => 0.009,
                Tone::Brass => 0.013,
            };
            tier + order as f32 * 0.0002
        };
        let sheet = |tone: Tone, roll: u32| match tone {
            Tone::Paving => usize::from(scatter(roll) > 0.62),
            Tone::Dark => 2,
            Tone::Brass => 3,
        };
        match *design {
            Inlay::Strip {
                center,
                half,
                rotation_deg,
                tone,
            } => {
                let (center, half) = (Vec2::from(center), Vec2::from(half));
                let turn = Vec2::from_angle(rotation_deg.to_radians());
                let joint = if tone == Tone::Brass { 0.0 } else { JOINT };
                let count = (half * 2.0 / FLAG).round().max(Vec2::ONE);
                let size = half * 2.0 / count;
                for i in 0..count.x as u32 {
                    for j in 0..count.y as u32 {
                        let low = -half + size * Vec2::new(i as f32, j as f32);
                        // A brass line is narrower than any joint, so it keeps its whole width.
                        let inset = Vec2::splat(joint / 2.0).min(size * 0.2);
                        let (low, high) = (low + inset, low + size - inset);
                        let corners = [
                            low,
                            Vec2::new(high.x, low.y),
                            high,
                            Vec2::new(low.x, high.y),
                        ]
                        .map(|p| center + turn.rotate(p));
                        if dry(&corners) {
                            let roll = order as u32 * 977 + i * 61 + j * 7;
                            sheets[sheet(tone, roll)].flag(corners, height(tone));
                        }
                    }
                }
            }
            Inlay::Ring {
                center,
                radius,
                width,
                tone,
            } => {
                let center = Vec2::from(center);
                let brass = tone == Tone::Brass;
                let bands = (width / 1.0).ceil().max(1.0) as u32;
                let deep = width / bands as f32;
                for band in 0..bands {
                    let inner = radius - width / 2.0 + deep * band as f32;
                    let outer = inner + deep;
                    let step = if brass { 0.7 } else { FLAG };
                    let count = (TAU * radius / step).ceil().max(8.0) as u32;
                    let gap = if brass { 0.0 } else { JOINT / radius };
                    let inset = if brass {
                        0.0
                    } else {
                        (JOINT / 2.0).min(deep * 0.2)
                    };
                    for i in 0..count {
                        let offset = band as f32 * 0.5;
                        let from = (i as f32 + offset) / count as f32 * TAU + gap / 2.0;
                        let to = (i as f32 + 1.0 + offset) / count as f32 * TAU - gap / 2.0;
                        let point = |angle: f32, r: f32| center + Vec2::from_angle(angle) * r;
                        let corners = [
                            point(from, inner + inset),
                            point(to, inner + inset),
                            point(to, outer - inset),
                            point(from, outer - inset),
                        ];
                        if dry(&corners) {
                            let roll = order as u32 * 977 + band * 131 + i * 7;
                            sheets[sheet(tone, roll)].flag(corners, height(tone));
                        }
                    }
                }
            }
        }
    }
    let paints = [
        &style.paving,
        &style.paving_alt,
        &style.paving_dark,
        &style.brass,
    ];
    for (sheet, paint) in sheets.into_iter().zip(paints) {
        if sheet.indices.is_empty() {
            continue;
        }
        build.commands.spawn((
            ArenaPart,
            Mesh3d(build.meshes.add(sheet.mesh())),
            MeshMaterial3d(paint.clone()),
            NotShadowCaster,
        ));
    }
}
