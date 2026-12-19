//! Sculptural architectural constructs built from clean faceted geometry, slate, travertine,
//! brushed bronze and glowing aperture cores — no cartoon outlines or googly eyes.
//!
//! Each model is built around its own floor point with its front towards -Z.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use sim::content::Look;

use crate::shading::Surface;
use crate::style::Style;

/// What a part is painted with: the body's own colour or one of the shared PBR materials.
#[derive(Clone)]
pub struct Part {
    pub mesh: Mesh,
    pub material: Handle<Surface>,
    pub transform: Transform,
}

pub struct Shape<'a> {
    pub look: Look,
    pub radius: f32,
    pub half_length: f32,
    /// Distinguishes one rock from the next.
    pub seed: u32,
    /// The body's accent material.
    pub main: Handle<Surface>,
    pub style: &'a Style,
    /// Half the angle a crab's shield covers.
    pub shield_arc: f32,
    /// Where a rope trap's slab hangs, ahead of the stake.
    pub reach: f32,
}

/// Faceted, as if cut from stone or cast metal.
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

fn prism(radius: f32, height: f32, sides: u32) -> Mesh {
    faceted(
        Cylinder::new(radius, height)
            .mesh()
            .resolution(sides)
            .build(),
    )
}

fn spike(radius: f32, height: f32, sides: u32) -> Mesh {
    faceted(Cone { radius, height }.mesh().resolution(sides).build())
}

fn diamond(radius: f32) -> Mesh {
    faceted(
        Sphere::new(radius)
            .mesh()
            .ico(0)
            .expect("no subdivision is always valid"),
    )
}

fn flat_disc(radius: f32, sides: u32) -> Mesh {
    Mesh::from(RegularPolygon::new(radius, sides)).rotated_by(Quat::from_rotation_x(-FRAC_PI_2))
}

struct Parts(Vec<Part>);

impl Parts {
    fn add(&mut self, mesh: impl Into<Mesh>, material: &Handle<Surface>, at: Vec3) {
        self.turned(mesh, material, Transform::from_translation(at));
    }

    fn turned(&mut self, mesh: impl Into<Mesh>, material: &Handle<Surface>, transform: Transform) {
        self.0.push(Part {
            mesh: mesh.into(),
            material: material.clone(),
            transform,
        });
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
    let (stone, pale, slate, brass, ink, glow) = (
        &style.wall,
        &style.wall_top,
        &style.slate,
        &style.brass,
        &style.ink,
        &style.flash,
    );
    match look {
        // Clean sculpted monolith target sphere on a tiny brass collar.
        Look::Sphere => {
            p.add(prism(r * 0.65, 0.14, 8), brass, Vec3::Y * 0.07);
            p.add(
                faceted(
                    Sphere::new(r * 0.92)
                        .mesh()
                        .ico(1)
                        .expect("one subdivision is always valid"),
                ),
                main,
                Vec3::Y * (r * 0.98),
            );
            p.turned(
                Torus::new(r * 0.88, r * 0.98),
                brass,
                Transform::from_xyz(0.0, r * 0.98, 0.0),
            );
        }
        // Bastion Construct: angular slate-and-bronze wedge behind crisp curved shield slabs.
        Look::Crab => {
            // Low angled chassis.
            p.turned(
                prism(r * 0.86, r * 0.56, 6),
                slate,
                Transform::from_xyz(0.0, r * 0.36, r * 0.08).with_scale(Vec3::new(1.16, 1.0, 0.86)),
            );
            // Sloped carapace crown in the construct's accent tone.
            p.turned(
                faceted(
                    ConicalFrustum {
                        radius_top: r * 0.42,
                        radius_bottom: r * 0.72,
                        height: r * 0.34,
                    }
                    .mesh()
                    .resolution(6)
                    .build(),
                ),
                main,
                Transform::from_xyz(0.0, r * 0.78, r * 0.10).with_scale(Vec3::new(1.1, 1.0, 0.85)),
            );
            // Crisp single glowing aperture slit facing forward (-Z).
            p.add(
                Cuboid::new(r * 0.52, r * 0.08, r * 0.12),
                &style.recall,
                Vec3::new(0.0, r * 0.70, -r * 0.48),
            );
            // Heavy segmented bronze & slate shield wall across the exact blocked arc.
            const PLATES: u32 = 5;
            let width = shield_arc * 2.0 * r / PLATES as f32 * 1.04;
            for i in 0..PLATES {
                let angle = shield_arc * ((i as f32 + 0.5) / PLATES as f32 * 2.0 - 1.0);
                let at = Vec3::new(angle.sin(), 0.0, -angle.cos()) * r * 0.98;
                let turn = Quat::from_rotation_y(-angle);
                p.turned(
                    Cuboid::new(width, r * 0.68, r * 0.16),
                    ink,
                    Transform::from_translation(at + Vec3::Y * r * 0.44).with_rotation(turn),
                );
                p.turned(
                    Cuboid::new(width * 1.02, r * 0.12, r * 0.21),
                    brass,
                    Transform::from_translation(at + Vec3::Y * r * 0.78).with_rotation(turn),
                );
                p.turned(
                    Cuboid::new(width * 0.85, r * 0.08, r * 0.19),
                    &style.gold,
                    Transform::from_translation(at + Vec3::Y * r * 0.18).with_rotation(turn),
                );
            }
            // Angular blade striders instead of rounded cartoon legs.
            for side in [-1.0, 1.0] {
                for (i, back) in [-0.05, 0.42].into_iter().enumerate() {
                    let splay = side * (0.20 - 0.30 * i as f32);
                    p.turned(
                        Cuboid::new(r * 0.66, r * 0.12, r * 0.16),
                        brass,
                        Transform::from_xyz(side * r * 0.92, r * 0.22, back * r).with_rotation(
                            Quat::from_rotation_y(splay) * Quat::from_rotation_z(side * -0.48),
                        ),
                    );
                }
            }
        }
        // Obelisk Turret: tall tapered plinth, bronze collar, rail-barrel, levitating core.
        Look::Turret => {
            p.add(prism(r * 1.02, 0.42, 8), stone, Vec3::Y * 0.21);
            p.add(prism(r * 0.86, 0.12, 8), brass, Vec3::Y * 0.48);
            p.add(
                faceted(
                    ConicalFrustum {
                        radius_top: r * 0.46,
                        radius_bottom: r * 0.70,
                        height: 0.92,
                    }
                    .mesh()
                    .resolution(8)
                    .build(),
                ),
                slate,
                Vec3::Y * 1.0,
            );
            // Architectural upper collar and fork prongs cradling the floating crystal core.
            p.add(Cuboid::new(r * 1.02, 0.14, r * 0.82), brass, Vec3::Y * 1.50);
            for side in [-1.0, 1.0] {
                p.add(
                    Cuboid::new(r * 0.16, 0.62, r * 0.20),
                    stone,
                    Vec3::new(side * r * 0.38, 1.82, 0.0),
                );
            }
            // Levitating glowing diamond core.
            p.turned(
                diamond(r * 0.24),
                main,
                Transform::from_xyz(0.0, 1.94, 0.0).with_scale(Vec3::new(0.85, 1.35, 0.85)),
            );
            // Sleek cantilevered rail-barrel pointing towards -Z.
            p.turned(
                Cuboid::new(r * 0.22, r * 0.22, r * 1.25),
                ink,
                Transform::from_xyz(0.0, 1.08, -r * 0.78),
            );
            p.turned(
                Cuboid::new(r * 0.08, r * 0.08, r * 1.32),
                main,
                Transform::from_xyz(0.0, 1.20, -r * 0.82),
            );
            p.turned(
                Torus::new(r * 0.16, r * 0.24),
                brass,
                Transform::from_xyz(0.0, 1.08, -r * 1.38)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
        }
        // Suspended Bronze Chime: tall architectural bell with glowing floating clapper.
        Look::Bell => {
            p.add(
                faceted(
                    ConicalFrustum {
                        radius_top: r * 0.42,
                        radius_bottom: r * 0.86,
                        height: r * 1.45,
                    }
                    .mesh()
                    .resolution(8)
                    .build(),
                ),
                brass,
                Vec3::Y * (r * 0.08),
            );
            p.add(Torus::new(r * 0.76, r * 0.96), slate, Vec3::Y * -r * 0.62);
            p.add(Torus::new(r * 0.50, r * 0.62), pale, Vec3::Y * r * 0.35);
            p.add(diamond(r * 0.24), &style.gold, Vec3::Y * -r * 0.78);
            // Open halo suspension crown.
            p.turned(
                Torus::new(r * 0.26, r * 0.34),
                brass,
                Transform::from_xyz(0.0, r * 1.05, 0.0)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
        }
        // Shard Automaton: sleek faceted slate octahedron-construct with glowing slit core.
        Look::Pebble => {
            p.add(
                faceted(
                    ConicalFrustum {
                        radius_top: r * 0.58,
                        radius_bottom: r * 0.88,
                        height: r * 0.92,
                    }
                    .mesh()
                    .resolution(6)
                    .build(),
                ),
                slate,
                Vec3::Y * (r * 0.62),
            );
            p.add(spike(r * 0.58, r * 0.55, 6), main, Vec3::Y * (r * 1.35));
            // Brass belt & glowing front aperture slit.
            p.add(Torus::new(r * 0.64, r * 0.75), brass, Vec3::Y * (r * 0.76));
            p.add(
                Cuboid::new(r * 0.58, r * 0.11, r * 0.18),
                &style.recall,
                Vec3::new(0.0, r * 0.82, -r * 0.68),
            );
            for side in [-1.0, 1.0] {
                p.add(
                    Cuboid::new(r * 0.22, r * 0.22, r * 0.42),
                    ink,
                    Vec3::new(side * r * 0.45, r * 0.11, 0.0),
                );
            }
        }
        // Faceted Spire Cluster: sharp hexagonal amber obelisks seated in a carved slate collar.
        Look::Crystal => {
            p.add(prism(r * 0.95, 0.20, 6), slate, Vec3::Y * 0.10);
            p.add(prism(r * 0.78, 0.08, 6), brass, Vec3::Y * 0.22);
            let shards = [
                (0.0, 0.0, 0.36, 1.85),
                (0.55, 0.34, 0.24, 1.25),
                (2.55, 0.38, 0.21, 1.05),
                (4.45, 0.30, 0.18, 0.85),
            ];
            for (turn, lean, width, height) in shards {
                let (width, height) = (width * r, height * r);
                let tilt = Quat::from_rotation_y(turn) * Quat::from_rotation_x(lean);
                let foot = Quat::from_rotation_y(turn) * Vec3::Z * lean.min(0.32) * r;
                p.turned(
                    prism(width, height, 6),
                    main,
                    Transform::from_translation(foot + tilt * Vec3::Y * (height * 0.5 + 0.12))
                        .with_rotation(tilt),
                );
                p.turned(
                    spike(width, width * 1.9, 6),
                    main,
                    Transform::from_translation(
                        foot + tilt * Vec3::Y * (height + width * 0.95 + 0.12),
                    )
                    .with_rotation(tilt),
                );
            }
        }
        // Carved Monolith Sphere: faceted granite boulder banded with recessed brass.
        Look::Boulder => {
            p.add(rock(r, seed), slate, Vec3::ZERO);
            p.add(Torus::new(r * 0.90, r * 1.00), brass, Vec3::ZERO);
            p.turned(
                Torus::new(r * 0.90, r * 1.00),
                brass,
                Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
        }
        // Framed Brass Mirror: tall slate pilasters, reflective glass, brass finials.
        Look::Mirror => {
            p.add(
                Cuboid::new(half_length * 2.0, 1.45, 0.08),
                &style.mirror,
                Vec3::Y * 0.88,
            );
            for side in [-1.0, 1.0] {
                let x = side * (half_length + 0.10);
                p.add(prism(0.18, 1.85, 6), slate, Vec3::new(x, 0.92, 0.0));
                p.add(prism(0.22, 0.14, 6), brass, Vec3::new(x, 1.86, 0.0));
                p.add(spike(0.16, 0.36, 6), brass, Vec3::new(x, 2.11, 0.0));
            }
            for y in [0.12, 1.62] {
                p.add(
                    Cuboid::new(half_length * 2.1, 0.12, 0.18),
                    brass,
                    Vec3::Y * y,
                );
            }
            // Crisp diagonal sheen glints across the glass.
            for (x, size) in [(-0.42, 0.95), (-0.08, 0.55)] {
                p.turned(
                    Cuboid::new(0.05, size, 0.11),
                    glow,
                    Transform::from_xyz(x * half_length, 0.90, 0.0)
                        .with_rotation(Quat::from_rotation_z(-0.55)),
                );
            }
        }
        // Clean recessed architectural stone shaft (no beaded brown pebbles).
        Look::Pit => {
            p.add(flat_disc(r * 1.02, 12), ink, Vec3::Y * 0.015);
            p.add(flat_disc(r * 0.72, 12), main, Vec3::Y * 0.02);
            p.turned(
                Torus::new(r * 0.92, r * 1.12),
                slate,
                Transform::from_xyz(0.0, 0.06, 0.0).with_scale(Vec3::new(1.0, 0.45, 1.0)),
            );
            p.turned(
                Torus::new(r * 0.88, r * 0.96),
                brass,
                Transform::from_xyz(0.0, 0.11, 0.0).with_scale(Vec3::new(1.0, 0.4, 1.0)),
            );
        }
        // Sunken bronze geothermal grate.
        Look::Vent => {
            p.add(flat_disc(r, 12), slate, Vec3::Y * 0.015);
            p.add(flat_disc(r * 0.56, 12), ink, Vec3::Y * 0.022);
            p.add(flat_disc(r * 0.30, 12), main, Vec3::Y * 0.028);
            p.turned(
                Torus::new(r * 0.84, r * 0.98),
                brass,
                Transform::from_xyz(0.0, 0.05, 0.0).with_scale(Vec3::new(1.0, 0.4, 1.0)),
            );
            p.turned(
                Torus::new(r * 0.50, r * 0.58),
                brass,
                Transform::from_xyz(0.0, 0.05, 0.0).with_scale(Vec3::new(1.0, 0.4, 1.0)),
            );
            for i in 0..4 {
                let yaw = i as f32 * (PI * 0.25);
                p.turned(
                    Cuboid::new(r * 1.1, 0.06, 0.07),
                    brass,
                    Transform::from_xyz(0.0, 0.04, 0.0).with_rotation(Quat::from_rotation_y(yaw)),
                );
            }
        }
        // Architectural counterweight stake & suspended carved stone slab.
        Look::Knot => {
            p.add(prism(0.28, 0.16, 6), slate, Vec3::Y * 0.08);
            p.add(prism(0.12, 1.4, 6), brass, Vec3::Y * 0.78);
            p.add(Torus::new(0.08, 0.32), main, Vec3::Y * 1.05);
            p.add(diamond(0.24), main, Vec3::Y * 1.56);
            // Suspended carved monolith slab.
            let hung = Vec3::new(0.0, 2.75, -reach);
            p.add(Cuboid::new(1.65, 0.42, 1.65), pale, hung);
            p.add(Cuboid::new(1.72, 0.09, 1.72), brass, hung + Vec3::Y * 0.16);
        }
        // Ember Charger: low horned furnace ram carrying a volatile glowing core cage.
        Look::Charger => {
            p.turned(
                prism(r * 0.88, r * 0.56, 6),
                ink,
                Transform::from_xyz(0.0, r * 0.42, 0.0).with_scale(Vec3::new(1.05, 1.0, 1.18)),
            );
            p.turned(
                Torus::new(r * 0.78, r * 0.92),
                brass,
                Transform::from_xyz(0.0, r * 0.52, 0.0),
            );
            // Exposed glowing magma-crimson explosive core.
            p.add(diamond(r * 0.52), main, Vec3::Y * (r * 0.92));
            p.add(
                Torus::new(r * 0.56, r * 0.64),
                &style.gold,
                Vec3::Y * (r * 0.92),
            );
            // Twin swept battering horns pointing forward toward -Z.
            for side in [-1.0_f32, 1.0] {
                p.turned(
                    spike(r * 0.22, r * 1.08, 5),
                    brass,
                    Transform::from_xyz(side * r * 0.58, r * 0.46, -r * 0.72).with_rotation(
                        Quat::from_rotation_x(-FRAC_PI_2 - 0.12)
                            * Quat::from_rotation_z(side * 0.22),
                    ),
                );
                // Side exhaust fins.
                p.turned(
                    Cuboid::new(r * 0.28, r * 0.44, r * 0.58),
                    slate,
                    Transform::from_xyz(side * r * 0.82, r * 0.44, r * 0.22)
                        .with_rotation(Quat::from_rotation_y(side * -0.25)),
                );
            }
        }
        // Prism Lancer: tall fluted obsidian obelisk with twin brass focusing vanes and glowing lens.
        Look::Lancer => {
            p.add(prism(r * 0.94, 0.34, 6), slate, Vec3::Y * 0.17);
            p.add(prism(r * 0.76, 0.12, 6), brass, Vec3::Y * 0.38);
            p.add(
                faceted(
                    ConicalFrustum {
                        radius_top: r * 0.36,
                        radius_bottom: r * 0.62,
                        height: 1.08,
                    }
                    .mesh()
                    .resolution(6)
                    .build(),
                ),
                ink,
                Vec3::Y * 0.96,
            );
            // Vertical focusing lens ring pointing toward -Z.
            p.turned(
                Torus::new(r * 0.34, r * 0.46),
                brass,
                Transform::from_xyz(0.0, 1.24, -r * 0.52)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            );
            p.add(diamond(r * 0.26), main, Vec3::new(0.0, 1.24, -r * 0.56));
            // Twin swept brass emitter fins.
            for side in [-1.0_f32, 1.0] {
                p.turned(
                    Cuboid::new(r * 0.12, 1.15, r * 0.46),
                    brass,
                    Transform::from_xyz(side * r * 0.62, 1.18, -r * 0.10)
                        .with_rotation(Quat::from_rotation_y(side * -0.22)),
                );
            }
            p.add(spike(r * 0.26, 0.62, 4), main, Vec3::Y * 1.88);
        }
    }
    parts.0
}
