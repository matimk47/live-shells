//! Procedural meshes: blocks with cut top edges, outline shells, a brush for flat strips and
//! sprites, and the soft disc under floating things.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Default)]
struct Faces {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Faces {
    /// A flat convex face, wound counter-clockwise seen from its front.
    fn face(&mut self, corners: &[Vec3]) {
        let [a, b, .., last] = *corners else {
            return;
        };
        let normal = (b - a).cross(last - a).normalize_or(Vec3::Y);
        let first = self.positions.len() as u32;
        for corner in corners {
            self.positions.push(corner.to_array());
            self.normals.push(normal.to_array());
        }
        for i in 1..corners.len() as u32 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// A block standing on a convex footprint of ground points, with its top edges cut at 45°.
/// The upright sides stay exactly on the footprint. Returns the sides, then the crown (cuts and
/// top), so they can be painted differently.
pub fn block(footprint: &[Vec2], height: f32, bevel: f32) -> (Mesh, Mesh) {
    let mut outline = footprint.to_vec();
    let area: f32 = (0..outline.len())
        .map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()]))
        .sum();
    // Counter-clockwise seen from above is negative on the (x, z) plane.
    if area > 0.0 {
        outline.reverse();
    }
    let count = outline.len();
    let bevel = bevel.min(height * 0.5);
    let outward: Vec<Vec2> = (0..count)
        .map(|i| {
            (outline[(i + 1) % count] - outline[i])
                .perp()
                .normalize_or_zero()
        })
        .collect();
    let inset: Vec<Vec2> = (0..count)
        .map(|i| {
            let (before, after) = (outward[(i + count - 1) % count], outward[i]);
            let mitre = (before + after) / (1.0 + before.dot(after)).max(0.3);
            outline[i] - mitre * bevel
        })
        .collect();

    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let shoulder = height - bevel;
    let (mut sides, mut crown) = (Faces::default(), Faces::default());
    for i in 0..count {
        let j = (i + 1) % count;
        sides.face(&[
            at(outline[i], 0.0),
            at(outline[j], 0.0),
            at(outline[j], shoulder),
            at(outline[i], shoulder),
        ]);
        crown.face(&[
            at(outline[i], shoulder),
            at(outline[j], shoulder),
            at(inset[j], height),
            at(inset[i], height),
        ]);
    }
    let top: Vec<Vec3> = inset.iter().map(|&p| at(p, height)).collect();
    crown.face(&top);
    (sides.mesh(), crown.mesh())
}

/// A repeatable value in `0..1` for scattering decoration.
pub fn scatter(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5F35_6495;
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    ((x ^ (x >> 16)) >> 8) as f32 / (1 << 24) as f32
}

/// The mesh grown outwards by about `width`. Drawn with its front faces culled, it shows as a
/// thin rim around the original.
pub fn hull(mesh: &Mesh, width: f32) -> Option<Mesh> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let indices: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|i| i as u32).collect(),
        None => (0..positions.len() as u32).collect(),
    };
    // Faceted meshes repeat their corners, so vertices are matched by where they are.
    let key = |p: [f32; 3]| p.map(|v| (v * 1_000.0).round() as i32);
    let mut corners: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(positions[triangle[i] as usize]));
        let normal = (b - a).cross(c - a).normalize_or_zero();
        if normal == Vec3::ZERO {
            continue;
        }
        for &index in triangle {
            let faces = corners.entry(key(positions[index as usize])).or_default();
            // Two triangles of one flat face count once.
            if !faces.iter().any(|n| n.dot(normal) > 0.999) {
                faces.push(normal);
            }
        }
    }
    let grown: Vec<[f32; 3]> = positions
        .iter()
        .map(|&p| {
            let Some(faces) = corners.get(&key(p)) else {
                return p;
            };
            let out = faces.iter().copied().sum::<Vec3>().normalize_or_zero();
            // Sharp corners need to travel further to move every face by the width.
            let squarest = faces.iter().map(|n| n.dot(out)).fold(1.0, f32::min);
            (Vec3::from_array(p) + out * width / squarest.max(0.45)).to_array()
        })
        .collect();
    let normals: Vec<[f32; 3]> = positions
        .iter()
        .map(|p| {
            corners.get(&key(*p)).map_or([0.0, 1.0, 0.0], |faces| {
                faces
                    .iter()
                    .copied()
                    .sum::<Vec3>()
                    .normalize_or(Vec3::Y)
                    .to_array()
            })
        })
        .collect();
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, grown)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Coloured triangles rebuilt every frame: ribbons, dust, sparks and grass blades.
#[derive(Default)]
// Phase 3 handoff: for the ribbons, particles and scarf still to be written.
#[allow(dead_code)]
pub struct Brush {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

#[allow(dead_code)]
impl Brush {
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.colors.clear();
        self.indices.clear();
    }

    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    fn vertex(&mut self, position: Vec3, normal: Vec3, color: LinearRgba) -> u32 {
        self.positions.push(position.to_array());
        self.normals.push(normal.to_array());
        self.colors.push(color.to_f32_array());
        self.positions.len() as u32 - 1
    }

    pub fn triangle(&mut self, corners: [Vec3; 3], colors: [LinearRgba; 3]) {
        let [a, b, c] = corners;
        // Grass and ribbons are lit as if they faced the sky.
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
        let normal = if normal.y < 0.0 { -normal } else { normal };
        let normal = normal.lerp(Vec3::Y, 0.5).normalize_or(Vec3::Y);
        for (corner, color) in corners.into_iter().zip(colors) {
            let index = self.vertex(corner, normal, color);
            self.indices.push(index);
        }
    }

    pub fn quad(&mut self, [a, b, c, d]: [Vec3; 4], colors: [LinearRgba; 4]) {
        let [ca, cb, cc, cd] = colors;
        self.triangle([a, b, c], [ca, cb, cc]);
        self.triangle([a, c, d], [ca, cc, cd]);
    }

    /// A flat strip through `points`, each with its own width and colour.
    pub fn ribbon(&mut self, points: &[(Vec3, f32, LinearRgba)]) {
        let side = |i: usize| {
            let before = points[i.saturating_sub(1)].0;
            let after = points[(i + 1).min(points.len() - 1)].0;
            let along = after - before;
            Vec3::new(-along.z, 0.0, along.x).normalize_or_zero()
        };
        for i in 1..points.len() {
            let ((a, wa, ca), (b, wb, cb)) = (points[i - 1], points[i]);
            let (sa, sb) = (side(i - 1) * wa / 2.0, side(i) * wb / 2.0);
            self.quad([a - sa, b - sb, b + sb, a + sa], [ca, cb, cb, ca]);
        }
    }

    /// A regular polygon spanned by two axes: a sprite facing the camera, or a spot on the floor.
    pub fn disc(
        &mut self,
        center: Vec3,
        [right, up]: [Vec3; 2],
        radius: f32,
        sides: u32,
        color: LinearRgba,
    ) {
        let rim = |i: u32| {
            let angle = i as f32 / sides as f32 * std::f32::consts::TAU;
            center + (right * angle.cos() + up * angle.sin()) * radius
        };
        for i in 0..sides {
            self.triangle([center, rim(i), rim(i + 1)], [color; 3]);
        }
    }

    /// A flat ring lying on the floor.
    pub fn ring(&mut self, center: Vec3, inner: f32, outer: f32, sides: u32, color: LinearRgba) {
        let at = |i: u32, radius: f32| {
            let angle = i as f32 / sides as f32 * std::f32::consts::TAU;
            center + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius
        };
        for i in 0..sides {
            self.quad(
                [
                    at(i, inner),
                    at(i, outer),
                    at(i + 1, outer),
                    at(i + 1, inner),
                ],
                [color; 4],
            );
        }
    }

    /// Writes the triangles into `mesh`. An empty brush leaves one triangle with no area,
    /// because a mesh cannot be empty.
    pub fn write(&self, mesh: &mut Mesh) {
        if self.indices.is_empty() {
            let mut blank = Brush::default();
            blank.triangle([Vec3::ZERO; 3], [LinearRgba::NONE; 3]);
            blank.write(mesh);
            return;
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors.clone());
        mesh.insert_indices(Indices::U32(self.indices.clone()));
    }

    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        self.write(&mut mesh);
        mesh
    }
}

/// A white disc fading to nothing at its edge.
pub fn soft_disc() -> Image {
    const SIZE: u32 = 64;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let at = (Vec2::new(x as f32, y as f32) + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let fade = 1.0 - ((at.length() - 0.45) / 0.55).clamp(0.0, 1.0);
            let alpha = fade * fade * (3.0 - 2.0 * fade);
            data.extend([255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(mesh: &Mesh) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        p.iter().map(|&p| Vec3::from_array(p)).collect()
    }

    fn normals(mesh: &Mesh) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        n.iter().map(|&n| Vec3::from_array(n)).collect()
    }

    const SQUARE: [Vec2; 4] = [
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(1.0, 1.0),
        Vec2::new(-1.0, 1.0),
    ];

    #[test]
    fn a_block_faces_outwards_whichever_way_its_footprint_winds() {
        let mut reversed = SQUARE;
        reversed.reverse();
        for footprint in [SQUARE, reversed] {
            let (sides, crown) = block(&footprint, 2.0, 0.25);
            for mesh in [&sides, &crown] {
                for (p, n) in points(mesh).iter().zip(normals(mesh)) {
                    let outwards = *p - Vec3::new(0.0, 1.0, 0.0);
                    assert!(n.dot(outwards) > 0.0, "{p} has normal {n}");
                }
            }
        }
    }

    #[test]
    fn the_sides_stay_on_the_footprint_and_the_cut_stays_inside_it() {
        let (sides, crown) = block(&SQUARE, 2.0, 0.25);
        for p in points(&sides) {
            assert!(p.x.abs() == 1.0 && p.z.abs() == 1.0);
            assert!(p.y == 0.0 || p.y == 1.75);
        }
        for p in points(&crown) {
            let reach = p.x.abs().max(p.z.abs());
            assert!(reach <= 1.0 + 1e-5);
            if p.y == 2.0 {
                assert!((reach - 0.75).abs() < 1e-5, "{p}");
            }
        }
    }

    #[test]
    fn a_hull_moves_every_face_out_by_the_width() {
        let cube = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let grown = hull(&cube, 0.1).unwrap();
        for p in points(&grown) {
            for v in p.to_array() {
                assert!((v.abs() - 0.6).abs() < 1e-4, "{p}");
            }
        }
    }

    #[test]
    fn an_empty_brush_still_makes_a_mesh_with_no_area() {
        let mesh = Brush::default().mesh();
        assert!(points(&mesh).iter().all(|&p| p == Vec3::ZERO));
        assert!(!points(&mesh).is_empty());
    }

    #[test]
    fn a_ribbon_is_as_wide_as_asked_and_lies_flat() {
        let mut brush = Brush::default();
        let white = LinearRgba::WHITE;
        brush.ribbon(&[(Vec3::ZERO, 0.4, white), (Vec3::X * 2.0, 0.4, white)]);
        assert_eq!(brush.triangles(), 2);
        for p in points(&brush.mesh()) {
            assert!(p.y == 0.0 && (p.z.abs() - 0.2).abs() < 1e-6);
        }
    }
}
