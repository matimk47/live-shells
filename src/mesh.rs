//! Procedural meshes: blocks with cut top edges, a brush for flat strips and sprites, and the
//! soft disc under floating things.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Default)]
pub(crate) struct Faces {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Faces {
    /// A flat convex face, wound counter-clockwise seen from its front.
    pub(crate) fn face(&mut self, corners: &[Vec3]) {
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

    pub(crate) fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Meshes gathered by the material they wear.
pub type Welds<M> = Vec<(Handle<M>, Mesh)>;

/// Adds `mesh`, moved to `at`, to whatever already wears `material`. These materials are
/// flat colour, so positions and normals are all a mesh needs.
pub fn weld<M: Asset>(welds: &mut Welds<M>, mesh: Mesh, material: &Handle<M>, at: Transform) {
    let mut mesh = mesh.with_duplicated_vertices();
    mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
    let mesh = mesh.transformed_by(at);
    match welds.iter_mut().find(|(other, _)| other == material) {
        Some((_, whole)) => whole
            .merge(&mesh)
            .expect("every part has positions and normals only"),
        None => welds.push((material.clone(), mesh)),
    }
}

/// Turn a (height, radius) profile around Y, with a flat face between each pair
/// of rings. Trace from the bottom up. A zero radius makes a single pointed tip.
pub fn profile(sides: usize, rings: &[(f32, f32)]) -> Mesh {
    let mut faces = Faces::default();
    let circle = |(y, r): (f32, f32)| -> Vec<_> {
        (0..sides)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / sides as f32;
                Vec3::new(r * angle.sin(), y, -r * angle.cos())
            })
            .collect()
    };
    let mut lower = circle(rings[0]);
    if rings[0].1 > 0.0 {
        faces.face(&lower);
    }
    for pair in rings.windows(2) {
        let upper = circle(pair[1]);
        for i in 0..sides {
            let j = (i + 1) % sides;
            if pair[0].1 == 0.0 {
                faces.face(&[lower[i], upper[i], upper[j]]);
            } else if pair[1].1 == 0.0 {
                faces.face(&[lower[i], upper[i], lower[j]]);
            } else {
                faces.face(&[lower[i], upper[i], upper[j], lower[j]]);
            }
        }
        lower = upper;
    }
    if rings.last().unwrap().1 > 0.0 {
        lower.reverse();
        faces.face(&lower);
    }
    faces.mesh()
}

/// A section of a hollow polygonal drum centred on -Z. The two end cuts
/// are radial, so armour can end exactly at the simulated blocking angle.
pub fn arc(sides: usize, half_angle: f32, inner: f32, outer: f32, height: f32) -> Mesh {
    let mut faces = Faces::default();
    let section = |i: usize| {
        let a = half_angle * (2.0 * i as f32 / sides as f32 - 1.0);
        let dir = Vec3::new(a.sin(), 0.0, -a.cos());
        let h = Vec3::Y * (height * 0.5);
        [
            dir * inner - h,
            dir * outer - h,
            dir * outer + h,
            dir * inner + h,
        ]
    };
    let mut start = section(0);
    if half_angle < std::f32::consts::PI {
        let mut end = start;
        end.reverse();
        faces.face(&end);
    }
    for i in 1..=sides {
        let end = section(i);
        for k in 0..4 {
            let j = (k + 1) % 4;
            faces.face(&[start[k], start[j], end[j], end[k]]);
        }
        start = end;
    }
    if half_angle < std::f32::consts::PI {
        faces.face(&start);
    }
    faces.mesh()
}

/// Rigid pieces share one mesh per material. Coordinates are in local units
/// (typically one collision radius), with -Z facing forward.
#[derive(Default)]
pub struct Model(pub Welds<StandardMaterial>);

impl Model {
    pub fn put(&mut self, paint: &Handle<StandardMaterial>, mesh: Mesh, at: Transform) {
        weld(&mut self.0, mesh, paint, at);
    }

    pub fn add(&mut self, paint: &Handle<StandardMaterial>, mesh: Mesh, at: Vec3) {
        self.put(paint, mesh, Transform::from_translation(at));
    }

    pub fn stack(&mut self, paint: &Handle<StandardMaterial>, sides: usize, rings: &[(f32, f32)]) {
        self.add(paint, profile(sides, rings), Vec3::ZERO);
    }

    /// Another model, moved or resized as one piece.
    pub fn merge(&mut self, other: Model, at: Transform) {
        for (paint, mesh) in other.0 {
            self.put(&paint, mesh, at);
        }
    }

    /// A tapered strut, horn or cord, specified by the centres of its ends.
    pub fn strut(
        &mut self,
        paint: &Handle<StandardMaterial>,
        from: Vec3,
        to: Vec3,
        base: f32,
        tip: f32,
    ) {
        let delta = to - from;
        self.put(
            paint,
            profile(6, &[(0.0, base), (delta.length(), tip)]),
            Transform::from_translation(from)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, delta.normalize())),
        );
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

/// Coloured triangles rebuilt every frame: ribbons, dust, sparks and grass blades.
#[derive(Default)]
pub struct Brush {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Brush {
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.colors.clear();
        self.indices.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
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
        if sides < 3 {
            return;
        }
        let normal = right.cross(up).normalize_or(Vec3::Y);
        let normal = if normal.y < 0.0 { -normal } else { normal };
        let normal = normal.lerp(Vec3::Y, 0.5).normalize_or(Vec3::Y);
        let base = self.vertex(center, normal, color);
        let step = std::f32::consts::TAU / sides as f32;
        for i in 0..sides {
            let (s, c) = (i as f32 * step).sin_cos();
            self.vertex(center + (right * c + up * s) * radius, normal, color);
        }
        for i in 0..sides {
            let next = (i + 1) % sides;
            self.indices.extend([base, base + 1 + i, base + 1 + next]);
        }
    }

    /// A flat ring lying on the floor.
    pub fn ring(&mut self, center: Vec3, inner: f32, outer: f32, sides: u32, color: LinearRgba) {
        if sides < 3 {
            return;
        }
        let base = self.positions.len() as u32;
        let step = std::f32::consts::TAU / sides as f32;
        for i in 0..sides {
            let (s, c) = (i as f32 * step).sin_cos();
            let dir = Vec3::new(c, 0.0, s);
            self.vertex(center + dir * inner, Vec3::Y, color);
            self.vertex(center + dir * outer, Vec3::Y, color);
        }
        for i in 0..sides {
            let next = (i + 1) % sides;
            let i0 = base + i * 2;
            let o0 = i0 + 1;
            let i1 = base + next * 2;
            let o1 = i1 + 1;
            self.indices.extend([i0, o0, o1, i0, o1, i1]);
        }
    }

    /// Swaps the triangles into `mesh` without reallocating or cloning.
    /// Returns whether the mesh is empty (holding one degenerate triangle).
    pub fn swap_into(&mut self, mesh: &mut Mesh) -> bool {
        use bevy::mesh::VertexAttributeValues;
        let empty = self.indices.is_empty();
        if empty {
            self.clear();
            self.triangle([Vec3::ZERO; 3], [LinearRgba::NONE; 3]);
        }
        let mut take_v3 = |attr: bevy::mesh::MeshVertexAttribute, src: &mut Vec<[f32; 3]>| {
            let old = mesh
                .remove_attribute(attr)
                .and_then(|v| match v {
                    VertexAttributeValues::Float32x3(vec) => Some(vec),
                    _ => None,
                })
                .unwrap_or_default();
            let data = std::mem::replace(src, old);
            mesh.insert_attribute(attr, data);
        };
        take_v3(Mesh::ATTRIBUTE_POSITION, &mut self.positions);
        take_v3(Mesh::ATTRIBUTE_NORMAL, &mut self.normals);
        let old_col = mesh
            .remove_attribute(Mesh::ATTRIBUTE_COLOR)
            .and_then(|v| match v {
                VertexAttributeValues::Float32x4(vec) => Some(vec),
                _ => None,
            })
            .unwrap_or_default();
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            std::mem::replace(&mut self.colors, old_col),
        );
        let old_idx = mesh
            .remove_indices()
            .and_then(|i| match i {
                Indices::U32(vec) => Some(vec),
                Indices::U16(_) => None,
            })
            .unwrap_or_default();
        mesh.insert_indices(Indices::U32(std::mem::replace(&mut self.indices, old_idx)));
        self.clear();
        empty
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
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        p.iter().map(|&p| Vec3::from_array(p)).collect()
    }

    fn normals(mesh: &Mesh) -> Vec<Vec3> {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        n.iter().map(|&n| Vec3::from_array(n)).collect()
    }

    #[test]
    fn turned_solids_face_out_and_have_no_degenerate_tips() {
        for mesh in [
            profile(5, &[(-1.0, 0.0), (0.0, 0.7), (1.0, 0.0)]),
            profile(8, &[(-1.0, 0.6), (0.3, 0.9), (1.0, 0.5)]),
        ] {
            let triangles = mesh.with_duplicated_vertices();
            let vertices = points(&triangles);
            let normals = normals(&triangles);
            let (faces, extra) = vertices.as_chunks::<3>();
            assert!(extra.is_empty());
            for (face, n) in faces.iter().zip(normals.iter().step_by(3)) {
                let edge_normal = (face[1] - face[0]).cross(face[2] - face[0]);
                assert!(edge_normal.dot(*n) > 0.0);
                assert!(face[0].dot(*n) > 0.0);
            }
        }
    }

    #[test]
    fn shield_edges_stop_on_both_blocking_rays() {
        for half in [75.0_f32.to_radians(), std::f32::consts::TAU / 3.0 * 0.17] {
            let mesh = arc(5, half, 0.84, 1.0, 0.7);
            let mut limits = [0.0_f32; 2];
            for v in points(&mesh) {
                let angle = v.x.atan2(-v.z);
                limits[0] = limits[0].min(angle);
                limits[1] = limits[1].max(angle);
            }
            assert!((limits[0] + half).abs() < 1e-6);
            assert!((limits[1] - half).abs() < 1e-6);
        }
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
