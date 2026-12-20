//! The clutter that says what a room was for, and what is left once something has gone through it.
//!
//! Each piece stands on its own floor point, long side along X and front towards +Z. The sim
//! decides when one breaks; this only swaps it for its remains and throws the pieces.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::collision::point_in_polygon;
use sim::content::{DecorKind, Material};
use sim::game::Event;
use sim::props::Prop;

use super::{ArenaLight, faceted};
use crate::entities::rock;
use crate::mesh::{profile, scatter, weld};
use crate::session::{Session, SimEvent};
use crate::style::Style;

/// Looks a kind of clutter can come in.
const VARIANTS: usize = 3;
const GRAVITY: f32 = 18.0;
/// Most pieces in the air at once; a blast in a full stall yard needs no more.
const MAX_RUBBLE: usize = 260;

/// Anything belonging to a room's clutter, cleared when the room changes.
#[derive(Component)]
pub(super) struct PropPart;

/// A welded room clutter mesh, rebuilt only when a prop breaks or the room changes.
#[derive(Component)]
pub(super) struct WeldedProp;

/// A piece's light entity, linked to its prop index so breaking it turns the light off.
#[derive(Component)]
pub(super) struct Whole(usize);

/// A broken piece still in the air.
#[derive(Component)]
pub(super) struct Chunk {
    vel: Vec3,
    spin: Vec3,
    rest: f32,
}

/// A spilt coal, shrinking to nothing.
#[derive(Component)]
pub(super) struct Ember {
    left: f32,
}

type Paint = Handle<StandardMaterial>;
/// One welded mesh for each colour a piece is painted in (kept on CPU so rooms can weld props).
type RawParts = Vec<(Paint, Mesh)>;

/// Meshes built so far, shared by every piece that looks the same.
#[derive(Resource, Default)]
pub(super) struct Models(HashMap<(DecorKind, bool, usize), RawParts>);

#[derive(Default)]
pub(super) struct Shown {
    layout: Option<u32>,
    standing: Vec<bool>,
}

/// Parts of one model while it is being put together.
struct Kit(Vec<(Mesh, Paint, Transform)>);

impl Kit {
    fn put(&mut self, mesh: impl Into<Mesh>, paint: &Paint, at: Transform) {
        self.0.push((mesh.into(), paint.clone(), at));
    }

    /// A box centred at `at`.
    fn slab(&mut self, size: Vec3, paint: &Paint, at: Vec3) {
        self.put(
            Cuboid::from_size(size),
            paint,
            Transform::from_translation(at),
        );
    }

    /// An upright faceted column standing on `y`.
    fn drum(&mut self, radius: f32, height: f32, sides: u32, paint: &Paint, at: Vec3) {
        let mesh = faceted(
            Cylinder::new(radius, height)
                .mesh()
                .resolution(sides)
                .build(),
        );
        self.put(
            mesh,
            paint,
            Transform::from_translation(at + Vec3::Y * height / 2.0),
        );
    }

    /// The same, narrowing or swelling from `below` to `above`.
    fn taper(&mut self, below: f32, above: f32, height: f32, sides: u32, paint: &Paint, at: Vec3) {
        let mesh = faceted(
            ConicalFrustum {
                radius_top: above,
                radius_bottom: below,
                height,
            }
            .mesh()
            .resolution(sides)
            .build(),
        );
        self.put(
            mesh,
            paint,
            Transform::from_translation(at + Vec3::Y * height / 2.0),
        );
    }

    /// An uneven lump, squashed by `scale`.
    fn lump(&mut self, radius: f32, seed: u32, paint: &Paint, at: Vec3, scale: Vec3) {
        self.put(
            rock(radius, seed),
            paint,
            Transform::from_translation(at).with_scale(scale),
        );
    }

    /// An eight-faced bead.
    fn gem(&mut self, radius: f32, paint: &Paint, at: Vec3, scale: Vec3) {
        let mesh = faceted(
            Sphere::new(radius)
                .mesh()
                .ico(0)
                .expect("no subdivision is always valid"),
        );
        self.put(
            mesh,
            paint,
            Transform::from_translation(at).with_scale(scale),
        );
    }

    /// A square bar from one point to another.
    fn strut(&mut self, from: Vec3, to: Vec3, thick: f32, paint: &Paint) {
        let along = to - from;
        self.put(
            Cuboid::new(thick, along.length(), thick),
            paint,
            Transform::from_translation((from + to) / 2.0).with_rotation(Quat::from_rotation_arc(
                Vec3::Y,
                along.normalize_or(Vec3::Y),
            )),
        );
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

const SIDES_OF_CENTRE: [f32; 2] = [-1.0, 1.0];

/// The piece as it stands.
fn whole(kind: DecorKind, variant: usize, style: &Style) -> Kit {
    let Style {
        clay,
        timber,
        wood,
        ink,
        linen,
        cloth,
        burlap,
        brass,
        bone,
        pale,
        grass,
        leaf,
        ..
    } = style;
    let mut k = Kit(Vec::new());
    let band = if variant == 1 { linen } else { wood };
    match kind {
        DecorKind::Amphora => {
            k.drum(0.22, 0.05, 6, ink, Vec3::ZERO);
            k.taper(0.08, 0.36, 0.45, 8, clay, v(0.0, 0.05, 0.0));
            k.taper(0.36, 0.30, 0.20, 8, clay, v(0.0, 0.50, 0.0));
            k.taper(0.30, 0.11, 0.18, 8, clay, v(0.0, 0.70, 0.0));
            k.drum(0.11, 0.22, 8, clay, v(0.0, 0.88, 0.0));
            k.taper(0.12, 0.18, 0.08, 8, clay, v(0.0, 1.10, 0.0));
            k.drum(0.125, 0.012, 8, ink, v(0.0, 1.18, 0.0));
            k.drum(0.372, 0.07, 8, band, v(0.0, 0.47, 0.0));
            for side in SIDES_OF_CENTRE {
                k.strut(
                    v(side * 0.28, 0.76, 0.0),
                    v(side * 0.23, 1.08, 0.0),
                    0.06,
                    clay,
                );
                k.strut(
                    v(side * 0.23, 1.08, 0.0),
                    v(side * 0.11, 1.07, 0.0),
                    0.06,
                    clay,
                );
            }
        }
        DecorKind::Pot => {
            k.taper(0.22, 0.37, 0.24, 8, clay, Vec3::ZERO);
            k.taper(0.37, 0.22, 0.20, 8, clay, v(0.0, 0.24, 0.0));
            k.drum(0.20, 0.07, 8, clay, v(0.0, 0.44, 0.0));
            k.drum(0.25, 0.05, 8, clay, v(0.0, 0.50, 0.0));
            k.drum(0.17, 0.02, 8, ink, v(0.0, 0.54, 0.0));
            k.drum(0.376, 0.05, 8, band, v(0.0, 0.22, 0.0));
        }
        DecorKind::Crate => {
            k.slab(Vec3::splat(0.78), timber, v(0.0, 0.40, 0.0));
            for x in SIDES_OF_CENTRE {
                for z in SIDES_OF_CENTRE {
                    k.slab(v(0.11, 0.84, 0.11), wood, v(x * 0.39, 0.42, z * 0.39));
                }
            }
            for y in [0.06, 0.78] {
                for side in SIDES_OF_CENTRE {
                    k.slab(v(0.78, 0.10, 0.06), wood, v(0.0, y, side * 0.40));
                    k.slab(v(0.06, 0.10, 0.78), wood, v(side * 0.40, y, 0.0));
                }
            }
            for side in SIDES_OF_CENTRE {
                k.put(
                    Cuboid::new(0.98, 0.09, 0.04),
                    wood,
                    Transform::from_xyz(0.0, 0.42, side * 0.405)
                        .with_rotation(Quat::from_rotation_z(side * 0.74)),
                );
            }
            for z in SIDES_OF_CENTRE {
                k.slab(v(0.66, 0.03, 0.13), wood, v(0.0, 0.80, z * 0.18));
            }
            if variant == 2 {
                k.put(
                    Cuboid::from_length(0.44),
                    timber,
                    Transform::from_xyz(0.08, 1.04, -0.06)
                        .with_rotation(Quat::from_rotation_y(0.55)),
                );
                k.put(
                    Cuboid::new(0.48, 0.07, 0.48),
                    wood,
                    Transform::from_xyz(0.08, 1.24, -0.06)
                        .with_rotation(Quat::from_rotation_y(0.55)),
                );
            }
        }
        DecorKind::Barrel => {
            k.taper(0.39, 0.49, 0.45, 10, timber, Vec3::ZERO);
            k.taper(0.49, 0.39, 0.45, 10, timber, v(0.0, 0.45, 0.0));
            for (radius, y) in [(0.425, 0.06), (0.502, 0.42), (0.425, 0.78)] {
                k.drum(radius, 0.06, 10, ink, v(0.0, y, 0.0));
            }
            k.drum(0.33, 0.02, 10, wood, v(0.0, 0.895, 0.0));
        }
        DecorKind::Sack => {
            k.lump(0.41, 3, burlap, v(0.0, 0.30, 0.0), v(1.05, 0.80, 0.95));
            k.taper(0.27, 0.10, 0.22, 6, burlap, v(0.0, 0.50, 0.0));
            k.drum(0.12, 0.05, 6, wood, v(0.0, 0.70, 0.0));
            k.taper(0.07, 0.17, 0.13, 6, burlap, v(0.0, 0.74, 0.0));
            if variant != 0 {
                k.lump(0.24, 11, linen, v(0.30, 0.15, 0.24), v(1.1, 0.72, 0.9));
            }
        }
        DecorKind::Stall => {
            let (dyed, plain) = if variant == 1 {
                (&style.slate, linen)
            } else {
                (cloth, linen)
            };
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.10, 1.95, 0.10), wood, v(side * 1.04, 0.975, -0.52));
                k.slab(v(0.09, 1.60, 0.09), wood, v(side * 1.04, 0.80, 0.14));
            }
            // A striped awning that leans over the back half, so the counter stays in view.
            let tilt = Quat::from_rotation_x(0.34);
            for i in 0..6 {
                let x = -0.985 + i as f32 * 0.394;
                let dye = if i % 2 == 0 { dyed } else { plain };
                k.put(
                    Cuboid::new(0.39, 0.05, 1.0),
                    dye,
                    Transform::from_xyz(x, 1.80, -0.20).with_rotation(tilt),
                );
                k.put(
                    Cuboid::new(0.37, 0.16, 0.04),
                    dye,
                    Transform::from_xyz(x, 1.55, 0.27),
                );
                k.gem(0.13, dye, v(x, 1.47, 0.27), v(1.25, 0.9, 0.2));
            }
            k.slab(v(2.05, 0.09, 0.74), timber, v(0.0, 0.68, 0.24));
            for side in SIDES_OF_CENTRE {
                for z in [-0.05, 0.52] {
                    k.slab(v(0.10, 0.66, 0.10), wood, v(side * 0.92, 0.33, z));
                }
            }
            k.slab(v(1.98, 0.30, 0.04), plain, v(0.0, 0.50, 0.60));
            // Three trays of wares.
            for (tray, goods) in [(-0.66, clay), (0.0, leaf), (0.66, burlap)] {
                k.slab(v(0.56, 0.09, 0.48), wood, v(tray, 0.76, 0.28));
                for i in 0..5 {
                    let roll = (i + variant * 7) as u32 + (tray * 40.0 + 60.0) as u32;
                    let x = tray - 0.18 + 0.09 * i as f32;
                    let z = 0.28 + (scatter(roll) - 0.5) * 0.26;
                    k.gem(0.10, goods, v(x, 0.87, z), Vec3::ONE);
                }
            }
        }
        DecorKind::Brazier => {
            for i in 0..3 {
                let dir = Vec2::from_angle(i as f32 / 3.0 * TAU + 0.5);
                k.strut(
                    v(dir.x * 0.40, 0.0, dir.y * 0.40),
                    v(dir.x * 0.18, 0.78, dir.y * 0.18),
                    0.08,
                    ink,
                );
            }
            k.drum(0.20, 0.05, 6, ink, v(0.0, 0.36, 0.0));
            k.taper(0.22, 0.44, 0.24, 8, ink, v(0.0, 0.70, 0.0));
            k.drum(0.47, 0.06, 8, brass, v(0.0, 0.92, 0.0));
            for i in 0..5 {
                let dir = Vec2::from_angle(i as f32 / 5.0 * TAU) * 0.22;
                k.lump(
                    0.11,
                    i + 5,
                    &style.lantern_ember,
                    v(dir.x, 0.98, dir.y),
                    v(1.0, 0.7, 1.0),
                );
            }
            k.gem(
                0.17,
                &style.lantern_ember,
                v(0.0, 1.14, 0.0),
                v(0.8, 1.7, 0.8),
            );
        }
        DecorKind::Candles => {
            k.drum(0.31, 0.025, 8, bone, Vec3::ZERO);
            for (x, z, height) in [
                (0.0, 0.0, 0.46),
                (0.16, 0.08, 0.30),
                (-0.15, 0.10, 0.23),
                (-0.08, -0.16, 0.36),
                (0.13, -0.13, 0.18),
            ] {
                let height = height * (1.0 + 0.12 * variant as f32);
                k.drum(0.055, height, 6, bone, v(x, 0.0, z));
                k.gem(0.045, &style.fire, v(x, height + 0.07, z), v(0.8, 1.7, 0.8));
            }
        }
        DecorKind::Planter => {
            k.slab(v(0.80, 0.42, 0.80), clay, v(0.0, 0.21, 0.0));
            k.slab(v(0.90, 0.09, 0.90), clay, v(0.0, 0.46, 0.0));
            k.slab(v(0.74, 0.03, 0.74), wood, v(0.0, 0.51, 0.0));
            // Two staggered whorls of folded, pointed leaves.
            for i in 0..10 {
                let yaw = i as f32 * TAU / 10.0 + variant as f32;
                let curl = scatter(variant as u32 * 10 + i) * 0.28;
                let (tilt, paint) = if i % 2 == 0 {
                    (0.83, grass)
                } else {
                    (0.23, leaf)
                };
                let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt + curl);
                k.put(
                    profile(4, &[(0.0, 0.06), (0.31, 0.18), (0.68, 0.0)]),
                    paint,
                    Transform::from_xyz(0.0, 0.5, 0.0)
                        .with_rotation(turn)
                        .with_scale(v(1.0, 1.0, 0.42)),
                );
            }
        }
        DecorKind::Rack => {
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.12, 1.15, 0.14), wood, v(side * 0.74, 0.575, 0.0));
                k.slab(v(0.14, 0.10, 0.62), wood, v(side * 0.74, 0.05, 0.0));
            }
            for y in [0.34, 1.0] {
                k.slab(v(1.62, 0.10, 0.10), timber, v(0.0, y, 0.0));
            }
            for (i, x) in [-0.50, -0.17, 0.16, 0.49].into_iter().enumerate() {
                if variant == 2 && i == 1 {
                    continue;
                }
                let foot = v(x, 0.05, 0.24);
                let head = v(x, 1.72, -0.06);
                k.strut(foot, head, 0.05, timber);
                let dir = (head - foot).normalize();
                k.put(
                    faceted(
                        Cone {
                            radius: 0.08,
                            height: 0.28,
                        }
                        .mesh()
                        .resolution(4)
                        .build(),
                    ),
                    pale,
                    Transform::from_translation(head + dir * 0.13)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
                );
            }
            if variant != 2 {
                let face = Quat::from_rotation_x(FRAC_PI_2 - 0.25);
                for (radius, paint, out) in [(0.34, brass, 0.0), (0.27, cloth, 0.035)] {
                    k.put(
                        faceted(Cylinder::new(radius, 0.06).mesh().resolution(8).build()),
                        paint,
                        Transform::from_xyz(0.50, 0.36, 0.30 + out).with_rotation(face),
                    );
                }
                k.gem(0.09, brass, v(0.50, 0.38, 0.40), Vec3::ONE);
            }
        }
        DecorKind::Bones => {
            k.lump(0.19, 4, bone, v(-0.12, 0.17, 0.06), v(1.0, 0.9, 1.05));
            k.slab(v(0.17, 0.08, 0.12), bone, v(-0.12, 0.04, 0.19));
            for x in [-0.19, -0.05] {
                k.slab(v(0.07, 0.07, 0.04), ink, v(x, 0.18, 0.25));
            }
            for (from, to) in [
                (v(0.04, 0.05, -0.32), v(0.44, 0.05, 0.02)),
                (v(-0.42, 0.05, -0.16), v(-0.04, 0.05, -0.38)),
                (v(0.10, 0.09, -0.02), v(0.42, 0.05, -0.30)),
            ] {
                k.strut(from, to, 0.07, bone);
                for end in [from, to] {
                    k.gem(0.07, bone, end, Vec3::ONE);
                }
            }
            for i in 0..3 {
                let z = 0.10 + i as f32 * 0.11;
                k.strut(v(0.12, 0.02, z), v(0.24, 0.18, z), 0.04, bone);
                k.strut(v(0.24, 0.18, z), v(0.36, 0.02, z), 0.04, bone);
            }
        }
        DecorKind::Statue => {
            k.drum(0.54, 0.16, 8, &style.wall_alt, Vec3::ZERO);
            k.drum(0.42, 0.24, 8, &style.wall_top, v(0.0, 0.16, 0.0));
            // A stone echo of the skater, with the same hood and dark face opening.
            k.put(
                profile(8, &[(0.4, 0.33), (0.96, 0.19), (1.17, 0.27)]),
                pale,
                Transform::default(),
            );
            k.taper(0.34, 0.21, 0.18, 8, &style.wall_top, v(0.0, 1.1, 0.0));
            k.put(
                profile(8, &[(1.25, 0.19), (1.45, 0.24), (1.63, 0.12)]),
                pale,
                Transform::default(),
            );
            k.gem(0.15, &style.wall_alt, v(0.0, 1.4, 0.17), v(1.0, 0.93, 0.62));
            for side in SIDES_OF_CENTRE {
                k.strut(
                    v(side * 0.24, 1.17, 0.0),
                    v(side * 0.09, 0.98, 0.28),
                    0.10,
                    pale,
                );
            }
            k.taper(0.07, 0.17, 0.08, 8, brass, v(0.0, 0.96, 0.30));
        }
        DecorKind::Bench => {
            for z in SIDES_OF_CENTRE {
                k.slab(v(1.62, 0.09, 0.21), timber, v(0.0, 0.48, z * 0.115));
            }
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.14, 0.44, 0.46), wood, v(side * 0.60, 0.22, 0.0));
            }
        }
    }
    k
}

/// What stays on the floor afterwards: low enough never to be mistaken for an obstacle.
fn remains(kind: DecorKind, variant: usize, style: &Style) -> Kit {
    let Style {
        clay,
        timber,
        wood,
        ink,
        linen,
        cloth,
        burlap,
        bone,
        pale,
        ..
    } = style;
    let mut k = Kit(Vec::new());
    match kind {
        DecorKind::Amphora => {
            k.drum(0.22, 0.05, 6, ink, Vec3::ZERO);
            k.taper(0.08, 0.24, 0.18, 8, clay, v(0.0, 0.05, 0.0));
        }
        DecorKind::Pot => k.taper(0.22, 0.31, 0.10, 8, clay, Vec3::ZERO),
        DecorKind::Crate => {
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.80, 0.06, 0.10), wood, v(0.0, 0.03, side * 0.36));
                k.slab(v(0.10, 0.06, 0.80), wood, v(side * 0.36, 0.035, 0.0));
            }
        }
        DecorKind::Barrel => {
            k.drum(0.39, 0.07, 10, wood, Vec3::ZERO);
            k.put(
                Torus::new(0.40, 0.47)
                    .mesh()
                    .minor_resolution(4)
                    .major_resolution(10)
                    .build(),
                ink,
                Transform::from_xyz(0.34, 0.04, 0.22),
            );
        }
        DecorKind::Sack => {
            k.lump(0.40, 6, burlap, v(0.0, 0.04, 0.0), v(1.2, 0.15, 1.1));
            k.drum(0.30, 0.015, 7, linen, v(0.28, 0.0, 0.22));
        }
        DecorKind::Stall => {
            let dyed = if variant == 1 { &style.slate } else { cloth };
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.10, 0.42, 0.10), wood, v(side * 1.04, 0.21, -0.52));
            }
            k.put(
                Cuboid::new(2.0, 0.08, 0.70),
                timber,
                Transform::from_xyz(0.0, 0.16, 0.18).with_rotation(Quat::from_rotation_z(0.13)),
            );
            for i in 0..6 {
                let roll = i as u32 * 7 + 3;
                let x = -0.96 + i as f32 * 0.38;
                let dye = if i % 2 == 0 { dyed } else { linen };
                k.put(
                    Cuboid::new(0.36, 0.03, 0.90),
                    dye,
                    Transform::from_xyz(x, 0.03 + 0.004 * i as f32, 0.55 + scatter(roll) * 0.2)
                        .with_rotation(Quat::from_rotation_y((scatter(roll + 1) - 0.5) * 0.5)),
                );
            }
        }
        DecorKind::Brazier => {
            k.drum(0.56, 0.012, 10, ink, Vec3::ZERO);
            k.put(
                faceted(
                    ConicalFrustum {
                        radius_top: 0.44,
                        radius_bottom: 0.22,
                        height: 0.24,
                    }
                    .mesh()
                    .resolution(8)
                    .build(),
                ),
                ink,
                Transform::from_xyz(0.30, 0.22, 0.22).with_rotation(Quat::from_rotation_x(1.95)),
            );
        }
        DecorKind::Candles => k.drum(0.31, 0.025, 8, bone, Vec3::ZERO),
        DecorKind::Planter => {
            k.slab(v(0.80, 0.14, 0.80), clay, v(0.0, 0.07, 0.0));
            k.lump(0.36, 8, wood, v(0.0, 0.14, 0.0), v(1.1, 0.35, 1.0));
        }
        DecorKind::Rack => {
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.14, 0.10, 0.62), wood, v(side * 0.74, 0.05, 0.0));
            }
            k.slab(v(0.12, 0.40, 0.14), wood, v(-0.74, 0.20, 0.0));
        }
        DecorKind::Bones => {}
        DecorKind::Statue => {
            k.drum(0.54, 0.16, 8, &style.wall_alt, Vec3::ZERO);
            k.drum(0.42, 0.20, 8, &style.wall_top, v(0.0, 0.16, 0.0));
            k.taper(0.29, 0.26, 0.12, 6, pale, v(0.0, 0.36, 0.0));
        }
        DecorKind::Bench => {
            for side in SIDES_OF_CENTRE {
                k.slab(v(0.14, 0.24, 0.46), wood, v(side * 0.60, 0.12, 0.0));
            }
        }
    }
    k
}

/// Welds a kit's parts together by colour, so a room full of clutter stays cheap to draw.
fn merged(kit: Kit) -> Vec<(Paint, Mesh)> {
    let mut welded: Vec<(Paint, Mesh)> = Vec::new();
    for (mesh, paint, at) in kit.0 {
        weld(&mut welded, mesh, &paint, at);
    }
    welded
}

fn model<'a>(
    models: &'a mut Models,
    style: &Style,
    kind: DecorKind,
    broken: bool,
    variant: usize,
) -> &'a RawParts {
    models.0.entry((kind, broken, variant)).or_insert_with(|| {
        let kit = if broken {
            remains(kind, variant, style)
        } else {
            whole(kind, variant, style)
        };
        merged(kit)
    })
}

/// The floor point and facing of a piece in the world.
fn stance(prop: &Prop) -> Transform {
    Transform::from_xyz(prop.pos.x, 0.0, prop.pos.y)
        .with_rotation(Quat::from_rotation_y(-prop.turn))
}

/// Braziers and candles light their corner of the room from dusk onwards.
fn light(commands: &mut Commands, index: usize, prop: &Prop) {
    let (strength, height) = match prop.kind {
        DecorKind::Brazier => (0.75, 1.5),
        DecorKind::Candles => (0.22, 0.8),
        _ => return,
    };
    let seed = ((prop.pos.x * 7.3 + prop.pos.y * 13.7).abs() * 100.0) as u32;
    commands.spawn((
        PropPart,
        Whole(index),
        ArenaLight {
            base_intensity: 210_000.0 * strength,
            phase: scatter(seed) * TAU,
            threshold_offset: (scatter(seed + 17) - 0.5) * 0.22,
        },
        PointLight {
            color: Color::srgb(1.0, 0.68, 0.32),
            intensity: 0.0,
            range: 9.0 + 6.0 * strength,
            radius: 0.2,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(prop.pos.x, height, prop.pos.y),
        Visibility::Hidden,
    ));
}

/// Keeps what is drawn in step with what the sim says is still standing.
/// All room props are welded into one mesh per material to minimize draw calls and entities.
#[allow(clippy::too_many_arguments)]
pub(super) fn furnish(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut models: ResMut<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
    parts: Query<Entity, With<PropPart>>,
    welded_ents: Query<Entity, With<WeldedProp>>,
    standing: Query<(Entity, &Whole)>,
    mut shown: Local<Shown>,
) {
    let props = &session.game.world.props;
    let fresh = shown.layout != Some(session.layout) || shown.standing.len() != props.len();
    let mut dirty = fresh;
    if fresh {
        for part in &parts {
            commands.entity(part).despawn();
        }
        shown.layout = Some(session.layout);
        shown.standing.clear();
        shown.standing.resize(props.len(), true);
        for (index, prop) in props.iter().enumerate() {
            shown.standing[index] = !prop.broken;
            if !prop.broken {
                light(&mut commands, index, prop);
            }
        }
    } else {
        for (index, prop) in props.iter().enumerate() {
            if shown.standing[index] && prop.broken {
                shown.standing[index] = false;
                dirty = true;
                for (entity, whole) in &standing {
                    if whole.0 == index {
                        commands.entity(entity).despawn();
                    }
                }
            }
        }
    }
    if !dirty {
        return;
    }
    if !fresh {
        for entity in &welded_ents {
            commands.entity(entity).despawn();
        }
    }
    let mut batch: Vec<(Paint, Mesh)> = Vec::new();
    for (index, prop) in props.iter().enumerate() {
        let variant = (index + session.layout as usize) % VARIANTS;
        let parts = model(&mut models, &style, prop.kind, prop.broken, variant);
        let at = stance(prop);
        for (paint, mesh) in parts {
            weld(&mut batch, mesh.clone(), paint, at);
        }
    }
    for (paint, mesh) in batch {
        commands.spawn((
            PropPart,
            WeldedProp,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(paint),
        ));
    }
}

/// The colours a piece comes apart into.
fn shades(kind: DecorKind, style: &Style) -> [&Paint; 3] {
    match kind {
        DecorKind::Amphora | DecorKind::Pot => [&style.clay, &style.clay, &style.wood],
        DecorKind::Planter => [&style.clay, &style.grass, &style.leaf],
        DecorKind::Crate | DecorKind::Rack | DecorKind::Bench => {
            [&style.timber, &style.timber, &style.wood]
        }
        DecorKind::Barrel => [&style.timber, &style.timber, &style.ink],
        DecorKind::Sack => [&style.burlap, &style.linen, &style.linen],
        DecorKind::Stall => [&style.cloth, &style.linen, &style.timber],
        DecorKind::Brazier => [&style.ink, &style.brass, &style.ink],
        DecorKind::Candles | DecorKind::Bones => [&style.bone, &style.bone, &style.bone],
        DecorKind::Statue => [&style.pale, &style.pale, &style.wall_top],
    }
}

/// Throws the pieces of whatever has just broken.
pub(super) fn scatter_pieces(
    mut commands: Commands,
    mut events: MessageReader<SimEvent>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    loose: Query<Entity, With<Chunk>>,
    mut thrown: Local<u32>,
    mut shapes: Local<Option<[Handle<Mesh>; 4]>>,
) {
    // Three stones and a block, stretched to suit: a room of rubble stays a handful of draws.
    let [rocks @ .., block] = shapes.get_or_insert_with(|| {
        [
            meshes.add(rock(1.0, 1)),
            meshes.add(rock(1.0, 2)),
            meshes.add(rock(1.0, 3)),
            meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        ]
    });
    let mut room = MAX_RUBBLE.saturating_sub(loose.iter().count());
    for event in events.read() {
        let Event::PropBroken { pos, kind, push } = event.0 else {
            continue;
        };
        let count = if kind == DecorKind::Stall { 20 } else { 9 };
        let colors = shades(kind, &style);
        for i in 0..count.min(room) {
            *thrown = thrown.wrapping_add(1);
            let seed = thrown.wrapping_mul(31);
            let roll = |n: u32| scatter(seed.wrapping_add(n));
            let size = 0.10 + roll(1) * 0.11;
            let stone = &rocks[i % rocks.len()];
            let (mesh, stretch, rest) = match kind.material() {
                Material::Clay => (stone, v(1.1, 0.34, 0.9), 0.3),
                Material::Wood => (&*block, v(3.4, 0.4, 0.7), 0.2),
                Material::Cloth if i % 3 != 2 => (&*block, v(2.4, 0.2, 1.9), 0.1),
                Material::Cloth => (stone, Vec3::splat(0.6), 0.5),
                Material::Stone => (stone, Vec3::splat(0.95), 0.6),
                Material::Metal => (&*block, v(1.8, 0.35, 1.1), 0.18),
            };
            let out = Vec2::from_angle(roll(2) * TAU) * (0.8 + roll(3) * 2.6);
            let flung = out + push * (1.5 + roll(4) * 4.0);
            let height = 0.25 + roll(5) * kind.radius();
            let spread = Vec2::from_angle(roll(6) * TAU) * kind.radius() * roll(7);
            commands.spawn((
                PropPart,
                Chunk {
                    vel: v(flung.x, 2.0 + roll(8) * 3.5, flung.y),
                    spin: v(roll(9) - 0.5, roll(10) - 0.5, roll(11) - 0.5) * 22.0,
                    rest: size * rest,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(colors[i % 3].clone()),
                Transform::from_xyz(pos.x + spread.x, height, pos.y + spread.y)
                    .with_scale(stretch * size),
            ));
        }
        room = room.saturating_sub(count);
        if matches!(kind, DecorKind::Brazier | DecorKind::Candles) {
            let coal = meshes.add(rock(0.09, 2));
            for i in 0..7u32 {
                *thrown = thrown.wrapping_add(1);
                let seed = thrown.wrapping_mul(53);
                let at = pos
                    + Vec2::from_angle(scatter(seed) * TAU) * scatter(seed + 1) * 1.1
                    + push * scatter(seed + 2) * 0.8;
                commands.spawn((
                    PropPart,
                    Ember {
                        left: 1.4 + i as f32 * 0.35,
                    },
                    Mesh3d(coal.clone()),
                    MeshMaterial3d(style.fire.clone()),
                    Transform::from_xyz(at.x, 0.05, at.y),
                    NotShadowCaster,
                ));
            }
        }
    }
}

/// Pieces fly, bounce, stay inside the walls and come to rest flat.
pub(super) fn tumble(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<Session>,
    mut chunks: Query<(Entity, &mut Chunk, &mut Transform), Without<Ember>>,
    mut embers: Query<(Entity, &mut Ember, &mut Transform), Without<Chunk>>,
) {
    let dt = time.delta_secs().min(0.05);
    let boundary = &session.game.arena.boundary;
    for (entity, mut chunk, mut at) in &mut chunks {
        chunk.vel.y -= GRAVITY * dt;
        let next = at.translation + chunk.vel * dt;
        if point_in_polygon(next.xz(), boundary) {
            at.translation = next;
        } else {
            chunk.vel.x *= -0.4;
            chunk.vel.z *= -0.4;
            at.translation.y = next.y;
        }
        at.rotate_local(Quat::from_scaled_axis(chunk.spin * dt));
        if at.translation.y > chunk.rest || chunk.vel.y > 0.0 {
            continue;
        }
        at.translation.y = chunk.rest;
        chunk.vel *= v(0.55, -0.3, 0.55);
        chunk.spin *= 0.5;
        if chunk.vel.y < 1.0 {
            let (yaw, ..) = at.rotation.to_euler(EulerRot::YXZ);
            at.rotation = Quat::from_rotation_y(yaw);
            commands.entity(entity).remove::<Chunk>();
        }
    }
    for (entity, mut ember, mut at) in &mut embers {
        ember.left -= dt;
        if ember.left <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            at.scale = Vec3::splat(ember.left.min(1.0));
        }
    }
}
