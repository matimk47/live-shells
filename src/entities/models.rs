//! Rigid models share one mesh per paint. Front is -Z. Most designs use the
//! collision radius as their unit, except for panels and the trap's rigging.
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use sim::content::Look;

use super::heron;
use crate::mesh::{Model, Welds, arc, profile, scatter};
use crate::shading::Surface;
use crate::style::Style;

type Paint = Handle<Surface>;

pub struct Shape<'a> {
    pub look: Look,
    pub radius: f32,
    pub half_length: f32,
    pub seed: u32,
    pub main: Paint,
    pub style: &'a Style,
    pub shield_arc: f32,
    pub reach: f32,
}

fn faceted(mesh: Mesh) -> Mesh {
    mesh.with_duplicated_vertices().with_computed_flat_normals()
}

/// An uneven carved stone. The same seed always gives the same one.
pub fn rock(radius: f32, seed: u32) -> Mesh {
    let mut mesh = Sphere::new(radius)
        .mesh()
        .ico(1)
        .expect("one subdivision is well within limits");
    if let Some(VertexAttributeValues::Float32x3(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for point in points {
            let p = Vec3::from_array(*point);
            let key = p.dot(Vec3::new(12.9898, 78.233, 37.719)) / radius + seed as f32;
            let noise = (key.sin() * 43_758.547).fract().abs();
            *point = (p * (0.90 + noise * 0.18)).to_array();
        }
    }
    faceted(mesh)
}

fn gem(width: f32, height: f32) -> Mesh {
    profile(
        6,
        &[
            (-height * 0.5, 0.0),
            (-height * 0.08, width),
            (height * 0.12, width),
            (height * 0.5, 0.0),
        ],
    )
}

fn radial(angle: f32) -> Vec3 {
    vec3(angle.sin(), 0.0, -angle.cos())
}

pub fn build(shape: &Shape) -> Welds<Surface> {
    let mut model = Model::default();
    let p = &mut model;
    let s = shape.style;
    let main = &shape.main;
    let r = shape.radius;
    let mut unit = r;
    match shape.look {
        Look::Crab => crab(p, s, main, Some(shape.shield_arc)),
        Look::Bastion => crab(p, s, main, None),
        Look::Bell | Look::Pendulum => bell(p, s, main, shape.look == Look::Pendulum),
        Look::Weaver => weaver(p, s, main),
        Look::Turret => turret(p, s, main, r),
        Look::Lancer => lancer(p, s, main, r),
        // Drawn by its joints.
        Look::Heron => {}
        Look::Beetle => beetle(p, s, main),
        Look::Pot => pot(p, s, main, Vec3::ZERO),
        Look::Pebble => pebble(p, s, main),
        Look::Charger => charger(p, s, main),
        Look::Crystal => amber(p, s, main),
        Look::Pit => pit(p, s, shape.seed),
        Look::Vent => vent(p, s, main),
        Look::Boulder => {
            // Wide flush straps and a pair of hub stones make the roll visible.
            p.add(main, rock(0.927, shape.seed), Vec3::ZERO);
            for tilt in [0.0, FRAC_PI_2] {
                p.put(
                    &s.brass,
                    arc(18, PI, 0.82, 1.025, 0.145),
                    Transform::from_rotation(Quat::from_rotation_x(tilt)),
                );
            }
            for side in [-1.0_f32, 1.0] {
                let x = Vec3::X * side;
                p.strut(&s.ink, x * 0.85, x * 1.04, 0.34, 0.26);
                p.strut(&s.mirror, x * 1.03, x * 1.06, 0.17, 0.13);
            }
        }
        Look::Mirror => {
            unit = 1.0;
            mirror(p, s, shape.half_length, r);
        }
        Look::Knot => {
            unit = 1.0;
            trap(p, s, main, shape.reach, r);
        }
        Look::Sphere => {
            // A practice target with a bullseye visible even from directly above.
            p.stack(
                &s.slate,
                10,
                &[(0.0, 0.9), (0.18, 0.9), (0.32, 0.65), (0.6, 0.5)],
            );
            p.stack(&s.brass, 10, &[(0.48, 0.65), (0.6, 0.93), (0.8, 0.93)]);
            p.stack(main, 10, &[(0.8, 0.93), (1.2, 0.88), (1.53, 0.61)]);
            p.stack(&s.ink, 10, &[(1.53, 0.59), (1.56, 0.52)]);
            p.stack(&s.gold, 10, &[(1.56, 0.32), (1.62, 0.24)]);
        }
    }
    scaled(model, unit)
}

fn scaled(model: Model, unit: f32) -> Welds<Surface> {
    model
        .0
        .into_iter()
        .map(|(paint, mesh)| (paint, mesh.scaled_by(Vec3::splat(unit))))
        .collect()
}

/// A part that moves on its own, and where it hinges on the body.
pub fn limb(shape: &Shape) -> Option<(Vec3, Welds<Surface>)> {
    let mut model = Model::default();
    let pivot = match shape.look {
        Look::Beetle => {
            let pivot = vec3(0.0, 0.82, 0.12);
            pot(
                &mut model,
                shape.style,
                &shape.style.clay,
                vec3(0.0, 0.05, 0.42),
            );
            pivot
        }
        _ => return None,
    };
    let size = match shape.look {
        // The pot is smaller than the beetle that carries it.
        Look::Beetle => 0.55,
        _ => 1.0,
    };
    Some((pivot * shape.radius, scaled(model, shape.radius * size)))
}

/// A toothed bronze ring lying flat, the mark of the old machinery. `teeth` is its number of teeth.
fn cog(p: &mut Model, s: &Style, at: Vec3, radius: f32, teeth: usize) {
    let h = radius * 0.16;
    p.add(&s.brass, arc(teeth, PI, radius * 0.76, radius, h), at);
    for i in 0..teeth {
        let d = radial(TAU * (i as f32 + 0.5) / teeth as f32);
        let width = radius * 1.5 / teeth as f32;
        p.strut(
            &s.brass,
            at + d * radius * 0.92,
            at + d * radius * 1.15,
            width,
            width * 0.7,
        );
    }
}

/// A bronze drum across a joint, along the line it turns about.
fn hinge(p: &mut Model, s: &Style, at: Vec3, axis: Vec3, size: f32) {
    let half = axis.normalize() * size;
    p.strut(&s.brass, at - half, at + half, size * 0.85, size * 0.85);
    p.strut(
        &s.ink,
        at - half * 1.15,
        at + half * 1.15,
        size * 0.4,
        size * 0.4,
    );
}

/// A squat clay jar with a lit fuse, standing on `at`.
fn pot(p: &mut Model, s: &Style, main: &Paint, at: Vec3) {
    p.add(
        main,
        profile(
            7,
            &[
                (0.0, 0.55),
                (0.35, 0.93),
                (0.85, 0.98),
                (1.22, 0.46),
                (1.38, 0.46),
            ],
        ),
        at,
    );
    p.add(&s.brass, profile(7, &[(1.34, 0.6), (1.5, 0.6)]), at);
    p.add(&s.ink, profile(7, &[(0.5, 1.0), (0.66, 1.0)]), at);
    p.add(&s.fire, gem(0.24, 0.5), at + Vec3::Y * 1.68);
}

/// A kiln beetle with split wing cases, hooked jaws, six bent legs and a brass cradle
/// on its back.
fn beetle(p: &mut Model, s: &Style, main: &Paint) {
    p.add(
        &s.ink,
        profile(8, &[(0.24, 0.5), (0.45, 0.78), (0.6, 0.62)]).scaled_by(vec3(1.0, 1.0, 1.15)),
        Vec3::ZERO,
    );
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        // A narrow seam between the cases stays visible after dropping the pot.
        p.add(
            main,
            profile(8, &[(0.35, 0.32), (0.53, 0.43), (0.8, 0.36), (0.94, 0.18)])
                .scaled_by(vec3(0.94, 1.0, 1.76)),
            v(0.42, 0.0, 0.31),
        );
        p.strut(
            &s.brass,
            v(0.68, 0.81, -0.07),
            v(0.69, 0.75, 0.69),
            0.065,
            0.025,
        );
        for (z, sweep) in [(-0.45, -0.4), (0.1, 0.05), (0.6, 0.45)] {
            let knee = v(1.04, 0.5, z + sweep * 0.5);
            p.strut(&s.brass, v(0.6, 0.38, z), knee, 0.12, 0.09);
            p.strut(&s.brass, knee, v(1.2, 0.03, z + sweep), 0.09, 0.03);
            hinge(p, s, knee, Vec3::Z, 0.095);
        }
        let elbow = v(0.42, 0.54, -1.42);
        p.strut(&s.brass, v(0.23, 0.47, -1.05), elbow, 0.14, 0.095);
        p.strut(&s.brass, elbow, v(0.12, 0.69, -1.74), 0.095, 0.0);
        p.strut(&s.brass, elbow, v(0.19, 0.58, -1.39), 0.08, 0.0);
        // The cradle's prongs.
        p.strut(&s.brass, v(0.22, 0.75, 0.7), v(0.6, 1.25, 0.66), 0.1, 0.06);
    }
    p.add(
        &s.ink,
        profile(8, &[(0.34, 0.32), (0.56, 0.48), (0.76, 0.29)]).scaled_by(vec3(1.0, 1.0, 0.78)),
        vec3(0.0, 0.0, -0.92),
    );
    p.add(
        main,
        profile(8, &[(0.39, 0.54), (0.69, 0.67), (0.88, 0.44)]).scaled_by(vec3(1.0, 1.0, 0.57)),
        vec3(0.0, 0.0, -0.49),
    );
    // The kiln shows through the seam between the cases.
    p.strut(
        &s.gold,
        vec3(0.0, 0.76, -0.1),
        vec3(0.0, 0.76, 0.85),
        0.07,
        0.03,
    );
    for side in [-1.0_f32, 1.0] {
        p.add(&s.fire, gem(0.105, 0.21), vec3(0.29 * side, 0.66, -1.12));
    }
}

/// A part that turns about `pivot`, a point on the body, and the joint that carries it.
pub struct Joint {
    pub parent: Option<usize>,
    pub pivot: Vec3,
    pub welds: Welds<Surface>,
}

/// A tall stone wader, drawn long so that it reads from above. Its breast is +X, so that it
/// stands side on to where it faces and turns its head to sight down a shot.
pub fn heron(shape: &Shape) -> Vec<Joint> {
    let (s, main) = (shape.style, &shape.main);
    let mut joints = Vec::with_capacity(heron::JOINTS);
    let mut joint = |parent: Option<usize>, pivot: Vec3, draw: &dyn Fn(&mut Model)| {
        let mut model = Model::default();
        draw(&mut model);
        joints.push(Joint {
            parent,
            pivot: pivot * shape.radius,
            welds: model
                .0
                .into_iter()
                .map(|(paint, mesh)| {
                    let mesh = mesh.translated_by(-pivot);
                    (paint, mesh.scaled_by(Vec3::splat(shape.radius)))
                })
                .collect(),
        });
    };
    // Lying along the body from a tail to a blunt breast, flattened by `flat`.
    let lying = |p: &mut Model, paint: &Paint, rings: &[(f32, f32)], at: Vec3, yaw, flat: Vec2| {
        p.put(
            paint,
            profile(6, rings),
            Transform::from_translation(at)
                .with_rotation(
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_z(-FRAC_PI_2 - 0.16),
                )
                .with_scale(vec3(flat.x, 1.0, flat.y)),
        );
    };
    joint(None, Vec3::ZERO, &|_| {});
    joint(Some(heron::ROOT), vec3(0.0, 1.1, 0.0), &|p| {
        lying(
            p,
            &s.bone,
            &[(-0.7, 0.0), (-0.1, 0.4), (0.4, 0.42), (0.72, 0.0)],
            vec3(0.05, 1.2, 0.0),
            0.0,
            vec2(0.9, 0.8),
        );
        lying(
            p,
            &s.slate,
            &[(-1.5, 0.12), (-0.9, 0.2), (-0.2, 0.2)],
            vec3(0.0, 1.2, 0.0),
            0.0,
            vec2(0.4, 1.0),
        );
    });
    // The neck reaches out ahead of the breast in one shallow S.
    let breast = vec3(0.4, 1.12, 0.0);
    let crown = vec3(1.02, 1.98, 0.0);
    joint(Some(heron::TORSO), breast, &|p| {
        let low = vec3(0.78, 1.34, 0.0);
        let high = vec3(0.8, 1.74, 0.0);
        p.strut(&s.bone, breast, low, 0.27, 0.18);
        p.strut(&s.bone, low, high, 0.18, 0.135);
        p.strut(&s.bone, high, crown, 0.135, 0.13);
    });
    // The head, looking along -Z.
    joint(Some(heron::NECK), crown, &|p| {
        let at = |x: f32, y: f32, z: f32| crown + vec3(x, y, z);
        p.strut(&s.bone, at(0.0, 0.0, 0.2), at(0.0, 0.0, -0.3), 0.2, 0.15);
        // One long straight bill, dark along its ridge.
        p.strut(
            &s.brass,
            at(0.0, -0.02, -0.24),
            at(0.0, -0.06, -1.5),
            0.125,
            0.0,
        );
        p.strut(&s.ink, at(0.0, 0.08, -0.2), at(0.0, 0.0, -1.05), 0.06, 0.0);
        for side in [-1.0_f32, 1.0] {
            // The black stripe over the eye runs back into a plume.
            let nape = at(0.12 * side, 0.13, 0.2);
            p.strut(&s.ink, at(0.08 * side, 0.08, -0.34), nape, 0.05, 0.1);
            p.strut(&s.ink, nape, at(0.05 * side, 0.02, 0.85), 0.1, 0.0);
        }
    });
    for side in [-1.0_f32, 1.0] {
        // Folded wings: a dark edge of flight feathers under one broad plane.
        joint(Some(heron::TORSO), vec3(0.32, 1.3, 0.22 * side), &|p| {
            lying(
                p,
                &s.ink,
                &[(-1.32, 0.0), (-0.5, 0.29), (0.2, 0.2)],
                vec3(0.0, 1.2, 0.3 * side),
                0.13 * side,
                vec2(0.4, 1.0),
            );
            lying(
                p,
                main,
                &[(-1.05, 0.0), (-0.25, 0.32), (0.25, 0.3), (0.5, 0.0)],
                vec3(0.02, 1.34, 0.25 * side),
                0.13 * side,
                vec2(0.5, 1.0),
            );
        });
    }
    // Stilt legs, their joints cocked backwards.
    let hip = |side: f32| vec3(0.02, 1.05, 0.18 * side);
    let hock = |side: f32| vec3(-0.16, 0.58, 0.27 * side);
    for side in [-1.0_f32, 1.0] {
        joint(Some(heron::ROOT), hip(side), &|p| {
            p.strut(&s.slate, hip(side), hock(side), 0.1, 0.06);
        });
    }
    for (i, side) in [-1.0_f32, 1.0].into_iter().enumerate() {
        joint(Some(heron::THIGHS + i), hock(side), &|p| {
            let foot = vec3(0.1, 0.04, 0.32 * side);
            p.strut(&s.slate, hock(side), foot, 0.065, 0.05);
            for (dx, dz) in [(0.36, 0.02), (0.22, 0.24), (0.2, -0.2), (-0.2, 0.0)] {
                p.strut(&s.slate, foot, foot + vec3(dx, -0.01, dz * side), 0.05, 0.0);
            }
        });
    }
    joints
}

/// Only a guard has fixed frontal armour. The Warden's three moving plates
/// are drawn separately from the angles exposed by the sim.
/// How far ahead of the middle the Shield-Crab's plate stands, and how far out its edges are.
const SHIELD_FRONT: f32 = 1.04;
const SHIELD_REACH: f32 = 1.32;

/// The radius and half angle of a shallow plate whose outer edges lie on the blocking limit,
/// `half` either side of straight ahead.
fn shield(half: f32) -> (f32, f32) {
    let (across, ahead) = half.sin_cos();
    let (wide, sag) = (SHIELD_REACH * across, SHIELD_FRONT - SHIELD_REACH * ahead);
    let bend = (wide * wide + sag * sag) / (2.0 * sag);
    (bend, (wide / bend).asin())
}

fn crab(p: &mut Model, s: &Style, main: &Paint, guard: Option<f32>) {
    let shell = vec3(1.0, 1.0, 0.79);
    p.add(
        &s.ink,
        profile(10, &[(0.2, 0.55), (0.41, 0.84), (0.63, 0.79)]).scaled_by(shell),
        Vec3::ZERO,
    );
    p.add(
        main,
        profile(10, &[(0.59, 0.84), (0.77, 0.75), (0.98, 0.44)]).scaled_by(shell),
        Vec3::Z * 0.07,
    );
    for side in [-1.0_f32, 1.0] {
        // Three bent walking legs and one forked chela per side.
        let v = |x: f32, y, z| vec3(side * x, y, z);
        for z in [-0.14, 0.2, 0.52] {
            let knee = v(0.91 - 0.32 * z, 0.54, z);
            p.strut(&s.brass, v(0.44, 0.34, z * 0.65), knee, 0.115, 0.13);
            p.strut(
                main,
                knee,
                v(1.09 - 0.38 * z, 0.035, z * 1.23),
                0.155,
                0.046,
            );
            hinge(p, s, knee, Vec3::Z, 0.15);
        }
        let claw = v(0.58, 0.68, -0.48);
        p.strut(&s.ink, v(0.72, 0.35, -0.1), claw, 0.14, 0.18);
        p.add(main, gem(0.255, 0.52), claw);
        p.strut(
            main,
            claw + v(0.11, 0.03, 0.0),
            v(0.62, 0.98, -0.85),
            0.15,
            0.0,
        );
        p.strut(
            &s.brass,
            claw - v(0.09, 0.0, 0.0),
            v(0.43, 0.9, -0.81),
            0.11,
            0.0,
        );
        p.strut(
            &s.gold,
            v(0.05, 0.69, -0.61),
            v(0.32, 0.75, -0.53),
            0.045,
            0.056,
        );
    }
    if let Some(half) = guard {
        let (bend, sweep) = shield(half);
        let at = |y| vec3(0.0, y, bend - SHIELD_FRONT);
        for (mat, inside, outside, height, y) in [
            (&s.ink, -0.13, 0.0, 0.68, 0.44),
            (&s.brass, -0.15, 0.025, 0.11, 0.81),
            (&s.gold, -0.02, 0.01, 0.07, 0.29),
        ] {
            let plate = arc(6, sweep, bend + inside, bend + outside, height);
            p.add(mat, plate, at(y));
        }
        // A boss in the middle and a bronze stile down each edge.
        p.strut(
            &s.brass,
            vec3(0.0, 0.5, 0.02 - SHIELD_FRONT),
            vec3(0.0, 0.5, -0.07 - SHIELD_FRONT),
            0.17,
            0.11,
        );
        for side in [-1.0_f32, 1.0] {
            let edge = radial(half * side) * (SHIELD_REACH - 0.06);
            p.strut(
                &s.brass,
                edge + Vec3::Y * 0.08,
                edge + Vec3::Y * 0.84,
                0.09,
                0.09,
            );
        }
        // A winding wheel let into the back, still warm.
        let hub = vec3(0.0, 0.98, 0.07);
        cog(p, s, hub, 0.42, 10);
        p.add(&s.ink, profile(8, &[(-0.04, 0.32), (0.02, 0.3)]), hub);
        p.add(&s.gold, gem(0.13, 0.16), hub + Vec3::Y * 0.04);
    } else {
        // Fortress crown, with a bright heart surrounded by a broken parapet.
        cog(p, s, vec3(0.0, 0.89, 0.04), 0.68, 16);
        p.stack(&s.ink, 8, &[(0.86, 0.46), (1.04, 0.41)]);
        p.stack(&s.brass, 8, &[(1.04, 0.42), (1.1, 0.39)]);
        p.add(&s.recall, gem(0.29, 0.56), Vec3::Y * 1.13);
        for i in 0..6 {
            let a = TAU * i as f32 / 6.0;
            p.put(
                &s.slate,
                arc(2, 0.33, 0.41, 0.58, 0.21),
                Transform::from_xyz(0.0, 1.0, 0.0).with_rotation(Quat::from_rotation_y(a)),
            );
        }
    }
}

fn bell(p: &mut Model, s: &Style, main: &Paint, warden: bool) {
    // Flared sound bow, narrow waist and rounded shoulders.
    p.stack(
        main,
        12,
        &[
            (-0.61, 0.96),
            (-0.48, 0.84),
            (-0.22, 0.67),
            (0.39, 0.58),
            (0.62, 0.48),
            (0.73, 0.26),
        ],
    );
    p.stack(&s.ink, 12, &[(-0.74, 0.94), (-0.65, 1.0), (-0.59, 0.96)]);
    p.stack(&s.brass, 12, &[(-0.6, 0.975), (-0.51, 0.91)]);
    p.stack(&s.slate, 12, &[(0.15, 0.66), (0.39, 0.62)]);
    p.stack(&s.gold, 12, &[(0.23, 0.66), (0.31, 0.653)]);
    cog(p, s, Vec3::Y * 0.6, 0.55, 12);
    // Slits cut through the waist, lit from inside.
    for i in 0..6 {
        let d = radial(TAU * i as f32 / 6.0);
        p.strut(
            &s.gold,
            d * 0.76 - Vec3::Y * 0.36,
            d * 0.66 + Vec3::Y * 0.02,
            0.045,
            0.03,
        );
    }
    p.add(&s.gold, gem(0.24, 0.56), Vec3::NEG_Y * 0.83);
    p.put(
        &s.brass,
        arc(10, PI, 0.21, 0.33, 0.15),
        Transform::from_xyz(0.0, 0.94, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    if warden {
        // Four gold ribs, with small jade chimes suspended from their tips.
        for i in 0..4 {
            let d = radial(i as f32 * FRAC_PI_2 + PI * 0.25);
            p.strut(
                &s.brass,
                d * 0.18 + Vec3::Y * 0.68,
                d * 0.66 + Vec3::Y * 0.39,
                0.11,
                0.065,
            );
            p.strut(
                &s.brass,
                d * 0.66 + Vec3::Y * 0.39,
                d * 1.04 - Vec3::Y * 0.46,
                0.065,
                0.09,
            );
            p.add(&s.trim, gem(0.155, 0.49), d * 1.04 - Vec3::Y * 0.56);
        }
        p.add(&s.shell_next, gem(0.17, 0.48), Vec3::Y * 0.96);
        p.add(&s.brass, arc(12, PI, 0.93, 1.0, 0.07), Vec3::Y * 0.17);
    }
}

fn weaver(p: &mut Model, s: &Style, main: &Paint) {
    // A suspended cut lens threaded between four sweeping, split gold vanes.
    p.add(&s.ink, gem(0.59, 1.74), Vec3::Y * 0.55);
    p.add(
        &s.mirror,
        profile(4, &[(-0.2, 0.0), (0.72, 0.67), (1.74, 0.0)]),
        Vec3::ZERO,
    );
    p.add(
        &s.trim,
        profile(4, &[(0.72, 0.69), (0.85, 0.63), (1.32, 0.0)])
            .rotated_by(Quat::from_rotation_y(PI * 0.25)),
        Vec3::ZERO,
    );
    p.add(main, arc(8, PI, 0.53, 0.64, 0.12), Vec3::Y * 0.52);
    cog(p, s, Vec3::Y * 0.36, 0.74, 16);
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2;
        let d = radial(a);
        let across = radial(a + FRAC_PI_2);
        let joint = d * 0.87 + Vec3::Y * 0.54;
        p.strut(main, d * 0.32 - Vec3::Y * 0.05, joint, 0.05, 0.19);
        p.strut(
            main,
            joint,
            d * 0.75 + across * 0.47 + Vec3::Y * 1.38,
            0.19,
            0.0,
        );
        p.add(&s.trim, gem(0.13, 0.5), joint + Vec3::Y * 0.22);
        p.strut(
            &s.brass,
            joint,
            d * 0.56 - across * 0.48 + Vec3::Y * 0.89,
            0.09,
            0.0,
        );
    }
}

fn turret(p: &mut Model, s: &Style, main: &Paint, r: f32) {
    p.stack(
        &s.slate,
        8,
        &[(0.07, 0.84), (0.22, 0.99), (0.47, 0.93), (0.6, 0.69)],
    );
    p.stack(&s.brass, 8, &[(0.39, 0.95), (0.48, 0.92)]);
    p.stack(&s.ink, 8, &[(0.46, 0.65), (1.2, 0.69), (1.38, 0.49)]);
    p.stack(main, 8, &[(1.36, 0.51), (1.51, 0.39), (1.63, 0.18)]);
    // It vents through lit slits behind. No toothed ring: from above it would pass for a Charger.
    for (x, low) in [(-0.2, 0.78), (0.0, 0.7), (0.2, 0.78)] {
        p.strut(&s.gold, vec3(x, low, 0.65), vec3(x, 1.16, 0.65), 0.05, 0.05);
    }
    // Stone cheek blocks flank the bore. Match the launch point, including height.
    let bore = super::LINE_HEIGHT / r;
    let end = 1.0 + 0.3 / r;
    p.strut(
        &s.slate,
        vec3(0.0, bore, 0.0),
        vec3(0.0, bore, -end),
        0.32,
        0.22,
    );
    p.strut(
        &s.brass,
        vec3(0.0, bore, 0.24 - end),
        vec3(0.0, bore, -end),
        0.31,
        0.29,
    );
    p.strut(
        &s.ink,
        vec3(0.0, bore, -end),
        vec3(0.0, bore, -end - 0.02),
        0.2,
        0.2,
    );
    p.strut(
        main,
        vec3(0.0, bore, -end - 0.02),
        vec3(0.0, bore, -end - 0.04),
        0.115,
        0.115,
    );
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        p.add(
            &s.wall_top,
            profile(6, &[(0.52, 0.38), (1.18, 0.35), (1.42, 0.23)])
                .scaled_by(vec3(0.82, 1.0, 1.66)),
            v(0.54, 0.0, 0.0),
        );
        p.strut(main, v(0.53, 1.35, 0.17), v(0.53, 1.35, -0.3), 0.115, 0.105);
    }
}

fn lancer(p: &mut Model, s: &Style, main: &Paint, r: f32) {
    let y = super::BEAM_HEIGHT / r;
    let front = 1.0 + 0.18 / r;
    p.stack(
        &s.ink,
        6,
        &[(0.0, 0.78), (0.32, 0.98), (0.52, 0.63), (y, 0.35)],
    );
    p.stack(main, 6, &[(0.3, 0.99), (0.37, 0.91)]);
    cog(p, s, Vec3::Y * 0.45, 0.86, 12);
    p.add(main, gem(0.48, 1.94), Vec3::Y * (y + 0.17));
    p.strut(
        &s.slate,
        vec3(0.0, y, 0.0),
        vec3(0.0, y, -front + 0.11),
        0.47,
        0.36,
    );
    p.put(
        &s.brass,
        arc(8, PI, 0.32, 0.49, 0.25),
        Transform::from_xyz(0.0, y, -front + 0.12).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    p.add(main, gem(0.32, 0.66), vec3(0.0, y, -front + 0.06));
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        p.strut(
            &s.slate,
            v(0.37, 0.38, 0.0),
            v(0.75, 1.54, 0.18),
            0.27,
            0.23,
        );
        p.strut(
            &s.brass,
            v(0.75, 1.54, 0.18),
            v(0.64, 2.25, 0.56),
            0.23,
            0.0,
        );
        hinge(p, s, v(0.75, 1.54, 0.18), Vec3::X, 0.21);
        p.strut(main, v(0.62, 0.95, -0.22), v(0.88, 1.71, -0.1), 0.115, 0.0);
    }
}

fn pebble(p: &mut Model, s: &Style, main: &Paint) {
    // Split beetle casing and a bright transverse eye, large enough for a pack.
    p.stack(
        &s.ink,
        8,
        &[(0.18, 0.55), (0.45, 0.88), (0.86, 0.83), (1.0, 0.51)],
    );
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        p.add(
            main,
            profile(6, &[(0.76, 0.43), (1.16, 0.38), (1.4, 0.15)]).scaled_by(vec3(0.9, 1.0, 1.67)),
            v(0.42, 0.0, 0.11),
        );
        for z in [-0.42, 0.38] {
            p.strut(
                &s.brass,
                v(0.54, 0.51, z),
                v(0.91, 0.065, z * 1.35),
                0.22,
                0.11,
            );
        }
    }
    // A key in the back, for whoever used to wind them.
    p.strut(
        &s.brass,
        vec3(0.0, 0.95, 0.12),
        vec3(0.0, 1.5, 0.3),
        0.09,
        0.08,
    );
    p.put(
        &s.brass,
        arc(8, PI, 0.14, 0.27, 0.12),
        Transform::from_xyz(0.0, 1.68, 0.36).with_rotation(Quat::from_rotation_x(FRAC_PI_2 - 0.6)),
    );
    p.strut(
        &s.recall,
        vec3(-0.41, 0.76, -0.72),
        vec3(0.41, 0.76, -0.72),
        0.115,
        0.115,
    );
}

fn charger(p: &mut Model, s: &Style, main: &Paint) {
    // The ram's heavy brow leads. Two backswept exhausts flank the furnace.
    p.add(
        &s.ink,
        profile(8, &[(0.11, 0.61), (0.38, 0.93), (0.67, 0.84), (0.91, 0.54)])
            .scaled_by(vec3(0.88, 1.0, 1.08)),
        Vec3::ZERO,
    );
    p.add(main, gem(0.55, 1.17), vec3(0.0, 0.88, 0.18));
    p.add(&s.gold, arc(8, PI, 0.45, 0.53, 0.12), vec3(0.0, 0.93, 0.18));
    cog(p, s, vec3(0.0, 0.9, 0.18), 0.68, 12);
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        p.strut(
            &s.slate,
            v(0.46, 0.51, 0.05),
            v(0.79, 0.81, 0.65),
            0.31,
            0.22,
        );
        p.strut(main, v(0.77, 0.8, 0.63), v(0.82, 0.85, 0.77), 0.16, 0.12);
        p.strut(
            &s.brass,
            v(0.38, 0.6, -0.33),
            v(0.83, 0.78, -0.56),
            0.24,
            0.185,
        );
        p.strut(
            &s.pale,
            v(0.83, 0.78, -0.56),
            v(0.52, 1.0, -1.11),
            0.19,
            0.0,
        );
        hinge(p, s, v(0.83, 0.78, -0.56), Vec3::Y, 0.17);
        p.strut(main, v(0.02, 0.62, -0.91), v(0.4, 0.74, -0.72), 0.08, 0.085);
    }
}

fn amber(p: &mut Model, s: &Style, main: &Paint) {
    p.stack(&s.slate, 7, &[(0.0, 0.89), (0.19, 0.97), (0.34, 0.75)]);
    p.stack(&s.brass, 7, &[(0.29, 0.87), (0.37, 0.8)]);
    for (a, lean, w, h) in [
        (0.0, 0.09, 0.45, 2.35),
        (0.8, 0.41, 0.29, 1.51),
        (3.1, 0.48, 0.32, 1.37),
        (5.0, 0.53, 0.24, 1.12),
    ] {
        let tilt = Quat::from_rotation_y(a) * Quat::from_rotation_x(lean);
        let at = Transform::from_translation(Vec3::Y * 0.18 + tilt * Vec3::Z * (lean * 0.87))
            .with_rotation(tilt);
        p.put(
            main,
            profile(5, &[(0.0, w * 0.69), (h * 0.71, w), (h, 0.0)]),
            at,
        );
    }
}

fn mirror(p: &mut Model, s: &Style, half: f32, r: f32) {
    // The pane is drawn by the holographic material in sync. Keep the end
    // stones on the segment endpoints, even for an oblique mirror.
    for side in [-1.0_f32, 1.0] {
        let at = Vec3::X * half * side;
        p.add(
            &s.slate,
            profile(6, &[(0.0, r * 1.44), (0.26, r * 1.44), (0.4, r), (1.52, r)]),
            at,
        );
        p.add(&s.brass, profile(6, &[(1.4, r), (1.55, r * 1.3)]), at);
        p.add(&s.trim, gem(r * 1.28, 0.53), at + Vec3::Y * 1.69);
    }
    for y in [0.146, 1.296] {
        p.add(
            &s.ink,
            Cuboid::new(half * 2.0, 0.105, r * 1.75).into(),
            Vec3::Y * y,
        );
    }
    p.add(
        &s.trim,
        Cuboid::new(half * 2.0, 0.036, r * 1.35).into(),
        Vec3::Y * 1.365,
    );
    for (x, length) in [(-0.39, 0.98), (-0.12, 0.51)] {
        p.put(
            &s.mirror,
            Cuboid::new(0.082, length, 0.13).into(),
            Transform::from_xyz(half * x, 0.72, 0.0).with_rotation(Quat::from_rotation_z(-0.56)),
        );
    }
}

fn pit(p: &mut Model, s: &Style, seed: u32) {
    // A black throat, with a fractured, inward-sloping stone lip.
    p.stack(&s.ink, 16, &[(0.002, 1.0), (0.012, 1.0)]);
    p.add(&s.slate, arc(16, PI, 0.73, 1.0, 0.022), Vec3::Y * 0.018);
    for i in 0..14 {
        let k = seed.wrapping_add(i * 3);
        let h = 0.05 + scatter(k) * 0.084;
        let outer = 1.02 + scatter(k + 1) * 0.095;
        let turn = Quat::from_rotation_y(TAU * i as f32 / 14.0);
        let at = Transform::from_xyz(0.0, h * 0.5, 0.0).with_rotation(turn);
        p.put(
            if i % 3 == 0 { &s.wall_alt } else { &s.cliff },
            arc(2, PI / 14.0 - 0.014, 0.91, outer, h),
            at,
        );
        p.put(
            &s.slate,
            arc(
                2,
                PI / 14.0 - 0.014,
                0.77 + scatter(k + 2) * 0.12,
                0.92,
                h * 0.65,
            ),
            at,
        );
    }
}

fn vent(p: &mut Model, s: &Style, main: &Paint) {
    p.stack(&s.ink, 12, &[(0.0, 1.0), (0.018, 1.0)]);
    p.add(main, arc(12, PI, 0.74, 0.96, 0.04), Vec3::Y * 0.033);
    p.add(&s.brass, arc(12, PI, 0.88, 0.99, 0.063), Vec3::Y * 0.045);
    p.add(&s.brass, arc(12, PI, 0.28, 0.36, 0.069), Vec3::Y * 0.05);
    for i in 0..8 {
        let a = TAU * i as f32 / 8.0;
        p.strut(
            &s.slate,
            radial(a) * 0.32 + Vec3::Y * 0.05,
            radial(a + 0.37) * 0.94 + Vec3::Y * 0.054,
            0.048,
            0.105,
        );
    }
}

pub fn slab() -> Mesh {
    profile(8, &[(-0.21, 0.86), (-0.11, 1.0), (0.12, 1.0), (0.21, 0.88)])
}

fn trap(p: &mut Model, s: &Style, main: &Paint, reach: f32, r: f32) {
    p.stack(
        &s.slate,
        6,
        &[(0.0, r), (0.26, r), (0.46, r * 0.48), (1.8, r * 0.4)],
    );
    p.stack(main, 6, &[(0.83, r * 0.59), (1.04, r), (1.25, r * 0.65)]);
    p.stack(
        &s.brass,
        6,
        &[(1.68, r * 0.51), (1.85, r * 0.61), (2.07, 0.0)],
    );
    let hung = vec3(0.0, 2.6, -reach);
    let loop_at = hung + Vec3::Y * 0.86;
    p.strut(&s.timber, vec3(0.0, 1.53, 0.0), loop_at, 0.046, 0.046);
    p.add(&s.pale, slab(), hung);
    p.add(
        &s.brass,
        arc(8, PI, 0.72, 0.83, 0.05),
        hung + Vec3::Y * 0.22,
    );
    for i in 0..4 {
        let end = hung + radial(i as f32 * FRAC_PI_2 + PI * 0.25) * 0.76 + Vec3::Y * 0.205;
        p.strut(&s.timber, end, loop_at, 0.041, 0.041);
    }
    p.add(&s.brass, gem(0.13, 0.33), loop_at);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crabs_plate_ends_where_it_stops_blocking() {
        let half = 55.0_f32.to_radians();
        let (bend, sweep) = shield(half);
        let edge = vec3(
            bend * sweep.sin(),
            0.0,
            bend - SHIELD_FRONT - bend * sweep.cos(),
        );
        assert!((edge.x.atan2(-edge.z) - half).abs() < 1e-4);
        assert!(bend > 1.8, "shallower than the body it covers");
    }
}
