//! Low-poly stand-ins built from primitives, one per `Look`. The shapes follow real
//! silhouettes so each reads from the couch: a wide crab behind curved plates, a turret head on
//! an eight-sided plinth, a flared bell, a faceted golem with two eyes, leaning crystal prisms.
//!
//! Each model is drawn around its own floor point with its front towards -Z.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use sim::content::Look;

use crate::style::Style;

/// What a part is painted with: the body's own colour or one of the shared materials.
#[derive(Clone)]
pub struct Part {
    pub mesh: Mesh,
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
}

pub struct Shape<'a> {
    pub look: Look,
    pub radius: f32,
    pub half_length: f32,
    /// Distinguishes one rock from the next.
    pub seed: u32,
    /// The body's colour.
    pub main: Handle<StandardMaterial>,
    pub style: &'a Style,
    /// Half the angle a crab's shield covers.
    pub shield_arc: f32,
    /// Where a rope trap's slab hangs, ahead of the stake.
    pub reach: f32,
}

/// Faceted, as if cut: no shared vertices, so every face keeps its own normal.
fn faceted(mesh: Mesh) -> Mesh {
    mesh.with_duplicated_vertices().with_computed_flat_normals()
}

/// An uneven stone. The same seed always gives the same one.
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
            // Hashed from the position, so vertices shared between faces move together.
            let key = p.dot(Vec3::new(12.9898, 78.233, 37.719)) / radius + seed as f32;
            let noise = (key.sin() * 43_758.547).fract().abs();
            *point = (p * (0.86 + noise * 0.28)).to_array();
        }
    }
    faceted(mesh)
}

fn prism(radius: f32, height: f32, sides: u32) -> Mesh {
    faceted(
        Cylinder::new(radius, height)
            .mesh()
            .resolution(sides)
            .build(),
    )
}

fn spike(radius: f32, height: f32) -> Mesh {
    faceted(Cone { radius, height }.mesh().resolution(6).build())
}

fn flat_disc(radius: f32) -> Mesh {
    Mesh::from(Circle::new(radius)).rotated_by(Quat::from_rotation_x(-FRAC_PI_2))
}

struct Parts(Vec<Part>);

impl Parts {
    fn add(&mut self, mesh: impl Into<Mesh>, material: &Handle<StandardMaterial>, at: Vec3) {
        self.turned(mesh, material, Transform::from_translation(at));
    }

    fn turned(
        &mut self,
        mesh: impl Into<Mesh>,
        material: &Handle<StandardMaterial>,
        transform: Transform,
    ) {
        self.0.push(Part {
            mesh: mesh.into(),
            material: material.clone(),
            transform,
        });
    }
}

/// A ring of small stones.
fn stones(
    parts: &mut Parts,
    material: &Handle<StandardMaterial>,
    ring: f32,
    count: u32,
    size: f32,
) {
    for i in 0..count {
        let angle = i as f32 / count as f32 * TAU;
        let at = Vec3::new(angle.cos() * ring, size * 0.4, angle.sin() * ring);
        parts.turned(
            rock(size, i),
            material,
            Transform::from_translation(at).with_scale(Vec3::new(1.0, 0.7, 1.0)),
        );
    }
}

pub fn build(shape: &Shape) -> Vec<Part> {
    let Shape {
        look,
        radius: r,
        half_length,
        seed,
        ref main,
        style,
        shield_arc,
        reach,
    } = *shape;
    let mut parts = Parts(Vec::new());
    let p = &mut parts;
    let (stone, pale, ink, glow) = (&style.wall, &style.wall_top, &style.ink, &style.flash);
    match look {
        Look::Sphere => p.add(Sphere::new(r), main, Vec3::Y * r),
        Look::Crab => {
            p.turned(
                rock(r * 0.85, seed),
                main,
                Transform::from_xyz(0.0, r * 0.45, r * 0.05).with_scale(Vec3::new(1.2, 0.5, 0.85)),
            );
            // The shield: plates across the arc that actually blocks, dark with a bright lip.
            const PLATES: u32 = 5;
            let width = shield_arc * 2.0 * r / PLATES as f32 * 1.05;
            for i in 0..PLATES {
                let angle = shield_arc * ((i as f32 + 0.5) / PLATES as f32 * 2.0 - 1.0);
                let at = Vec3::new(angle.sin(), 0.0, -angle.cos()) * r * 0.98;
                let turn = Quat::from_rotation_y(-angle);
                p.turned(
                    Cuboid::new(width, r * 0.6, r * 0.16),
                    ink,
                    Transform::from_translation(at + Vec3::Y * r * 0.4).with_rotation(turn),
                );
                p.turned(
                    Cuboid::new(width, r * 0.14, r * 0.2),
                    &style.gold,
                    Transform::from_translation(at + Vec3::Y * r * 0.74).with_rotation(turn),
                );
            }
            for side in [-1.0, 1.0] {
                p.turned(
                    rock(r * 0.26, seed + 1),
                    main,
                    Transform::from_xyz(side * r * 0.72, r * 0.3, -r * 1.12)
                        .with_scale(Vec3::new(0.9, 0.7, 1.3)),
                );
                for (i, back) in [-0.1, 0.35, 0.75].into_iter().enumerate() {
                    let splay = side * (0.15 - 0.25 * i as f32);
                    p.turned(
                        Cuboid::new(r * 0.6, r * 0.12, r * 0.14),
                        main,
                        Transform::from_xyz(side * r, r * 0.22, back * r).with_rotation(
                            Quat::from_rotation_y(splay) * Quat::from_rotation_z(side * -0.45),
                        ),
                    );
                }
                let eye = Vec3::new(side * r * 0.22, r * 0.9, -r * 0.55);
                p.add(Sphere::new(r * 0.13), ink, eye);
                p.add(
                    Sphere::new(r * 0.06),
                    glow,
                    eye + Vec3::new(0.0, 0.03, -r * 0.11),
                );
            }
        }
        Look::Turret => {
            p.add(prism(r, 0.45, 8), stone, Vec3::Y * 0.22);
            p.add(prism(r * 0.68, 0.35, 8), pale, Vec3::Y * 0.6);
            p.add(Cuboid::new(r * 1.15, 0.55, r), main, Vec3::Y * 1.05);
            p.add(Cuboid::new(r * 1.35, 0.14, r * 1.15), ink, Vec3::Y * 1.38);
            p.turned(
                prism(r * 0.22, r * 1.1, 8),
                ink,
                Transform::from_xyz(0.0, 0.95, -r).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
            p.turned(
                Torus::new(r * 0.16, r * 0.3),
                main,
                Transform::from_xyz(0.0, 0.95, -r * 1.55)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
            p.add(Sphere::new(r * 0.2), glow, Vec3::new(0.0, 1.5, 0.0));
        }
        Look::Bell => {
            let body = ConicalFrustum {
                radius_top: r * 0.55,
                radius_bottom: r * 0.9,
                height: r * 1.1,
            };
            p.add(
                faceted(body.mesh().resolution(12).build()),
                main,
                Vec3::ZERO,
            );
            p.turned(
                Sphere::new(r * 0.55),
                main,
                Transform::from_xyz(0.0, r * 0.55, 0.0).with_scale(Vec3::new(1.0, 0.65, 1.0)),
            );
            // Flared lip, waist band and hanging loop.
            p.add(Torus::new(r * 0.8, r * 1.06), main, Vec3::Y * -r * 0.55);
            p.add(Torus::new(r * 0.66, r * 0.76), pale, Vec3::Y * r * 0.05);
            p.turned(
                Torus::new(r * 0.12, r * 0.28),
                main,
                Transform::from_xyz(0.0, r * 1.1, 0.0)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
            p.add(Sphere::new(r * 0.24), glow, Vec3::Y * -r * 0.72);
        }
        Look::Pebble => {
            p.turned(
                rock(r, seed),
                main,
                Transform::from_xyz(0.0, r * 0.95, 0.0).with_scale(Vec3::new(1.0, 0.85, 1.0)),
            );
            for side in [-1.0, 1.0] {
                let eye = Vec3::new(side * r * 0.34, r * 1.12, -r * 0.88);
                p.add(Sphere::new(r * 0.17), glow, eye);
                p.add(
                    Sphere::new(r * 0.08),
                    ink,
                    eye + Vec3::new(0.0, 0.0, -r * 0.13),
                );
                p.add(
                    Cuboid::new(r * 0.42, r * 0.3, r * 0.6),
                    ink,
                    Vec3::new(side * r * 0.48, r * 0.15, -r * 0.1),
                );
            }
        }
        Look::Crystal => {
            p.turned(
                rock(r * 0.75, seed),
                stone,
                Transform::from_xyz(0.0, r * 0.1, 0.0).with_scale(Vec3::new(1.0, 0.35, 1.0)),
            );
            // One upright prism and three leaning out around it.
            let shards = [
                (0.0, 0.0, 0.4, 1.5),
                (0.4, 0.55, 0.26, 1.05),
                (2.5, 0.6, 0.23, 0.85),
                (4.4, 0.5, 0.2, 0.7),
            ];
            for (turn, lean, width, height) in shards {
                let (width, height) = (width * r, height * r);
                let tilt = Quat::from_rotation_y(turn) * Quat::from_rotation_x(lean);
                let foot = Quat::from_rotation_y(turn) * Vec3::Z * lean.min(0.4) * r;
                p.turned(
                    prism(width, height, 6),
                    main,
                    Transform::from_translation(foot + tilt * Vec3::Y * height / 2.0)
                        .with_rotation(tilt),
                );
                p.turned(
                    spike(width, width * 1.5),
                    main,
                    Transform::from_translation(foot + tilt * Vec3::Y * (height + width * 0.75))
                        .with_rotation(tilt),
                );
            }
        }
        Look::Boulder => {
            p.add(rock(r, seed), main, Vec3::ZERO);
        }
        Look::Mirror => {
            p.add(
                Cuboid::new(half_length * 2.0, 1.1, 0.1),
                main,
                Vec3::Y * 0.7,
            );
            for side in [-1.0, 1.0] {
                let x = side * (half_length + 0.08);
                p.add(prism(0.2, 1.45, 6), stone, Vec3::new(x, 0.72, 0.0));
                p.add(spike(0.2, 0.3), pale, Vec3::new(x, 1.6, 0.0));
            }
            for y in [0.12, 1.28] {
                p.add(
                    Cuboid::new(half_length * 2.0, 0.12, 0.18),
                    stone,
                    Vec3::Y * y,
                );
            }
            // Glints on the glass.
            for (x, size) in [(-0.45, 0.8), (-0.1, 0.45)] {
                p.turned(
                    Cuboid::new(0.07, size, 0.13),
                    glow,
                    Transform::from_xyz(x * half_length, 0.75, 0.0)
                        .with_rotation(Quat::from_rotation_z(-0.6)),
                );
            }
        }
        Look::Pit => {
            p.add(flat_disc(r), ink, Vec3::Y * 0.015);
            p.add(flat_disc(r * 0.7), main, Vec3::Y * 0.02);
            stones(p, stone, r, 18, r * 0.14);
        }
        Look::Vent => {
            p.add(flat_disc(r), main, Vec3::Y * 0.012);
            p.add(flat_disc(r * 0.45), ink, Vec3::Y * 0.02);
            stones(p, pale, r * 0.62, 10, r * 0.17);
        }
        Look::Knot => {
            p.add(prism(0.16, 1.1, 6), &style.wood, Vec3::Y * 0.55);
            p.add(Torus::new(0.1, 0.34), main, Vec3::Y * 0.85);
            p.add(Sphere::new(0.22), main, Vec3::Y * 1.2);
            stones(p, stone, r * 0.8, 5, 0.14);
            // The slab the knot holds up.
            let hung = Vec3::new(0.0, 2.6, -reach);
            p.add(Cuboid::new(1.5, 0.35, 1.5), pale, hung);
            p.add(
                Cuboid::new(1.6, 0.08, 0.14),
                &style.wood,
                hung + Vec3::Y * 0.2,
            );
        }
    }
    parts.0
}
