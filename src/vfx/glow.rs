//! Soft light around the things that matter in play: shells, shots, the player and foes. Whatever
//! wants to shine pushes a glow each frame, and they are all drawn together as one additive mesh.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::mesh::Brush;
use crate::style::Style;

const SIDES: u32 = 10;
/// Radius and strength of each ring, from the middle out.
const FALLOFF: [(f32, f32); 3] = [(0.0, 1.0), (0.38, 0.36), (1.0, 0.0)];
/// Height of the pools cast on the floor, clear of the paving and the ground patches.
const FLOOR_Y: f32 = 0.05;

struct Glow {
    at: Vec3,
    radius: f32,
    color: LinearRgba,
    flat: bool,
}

/// This frame's glows. Emptied once they have been drawn.
#[derive(Resource, Default)]
pub struct Glows(Vec<Glow>);

impl Glows {
    /// A glow hanging in the air, turned to the camera.
    pub fn air(&mut self, at: Vec3, radius: f32, color: LinearRgba, strength: f32) {
        self.0.push(Glow {
            at,
            radius,
            color: color.with_alpha(strength),
            flat: false,
        });
    }

    /// A pool of light lying on the floor.
    pub fn floor(&mut self, at: Vec2, radius: f32, color: LinearRgba, strength: f32) {
        self.0.push(Glow {
            at: Vec3::new(at.x, FLOOR_Y, at.y),
            radius,
            color: color.with_alpha(strength),
            flat: true,
        });
    }
}

#[derive(Resource)]
struct GlowMesh(Handle<Mesh>);

pub fn plugin(app: &mut App) {
    app.init_resource::<Glows>()
        .add_systems(Startup, setup)
        .add_systems(PostUpdate, draw);
}

fn setup(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let mesh = meshes.add(Brush::default().mesh());
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(style.glow.clone()),
        bevy::camera::visibility::NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.insert_resource(GlowMesh(mesh));
}

fn draw(
    camera: Single<&Transform, With<Camera3d>>,
    target: Res<GlowMesh>,
    mut glows: ResMut<Glows>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brush: Local<Brush>,
    mut was_empty: Local<bool>,
    mut unit: Local<Option<[(f32, f32); SIDES as usize]>>,
) {
    let ring_dirs = unit.get_or_insert_with(|| {
        std::array::from_fn(|i| (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos())
    });
    let facing = [camera.right().as_vec3(), camera.up().as_vec3()];
    let toward = camera.back().as_vec3();
    brush.clear();
    for glow in glows.0.drain(..) {
        let ([right, up], centre) = if glow.flat {
            ([Vec3::X, Vec3::Z], glow.at)
        } else {
            // Pulled towards the eye, so the light lies over the thing that casts it.
            (facing, glow.at + toward * 0.45)
        };
        let point = |ring: usize, side: usize| {
            let (s, c) = ring_dirs[side];
            centre + (right * c + up * s) * glow.radius * FALLOFF[ring].0
        };
        let tint = |ring: usize| glow.color.with_alpha(glow.color.alpha * FALLOFF[ring].1);
        for side in 0..SIDES as usize {
            let next = (side + 1) % SIDES as usize;
            brush.triangle(
                [centre, point(1, side), point(1, next)],
                [tint(0), tint(1), tint(1)],
            );
            brush.quad(
                [
                    point(1, side),
                    point(2, side),
                    point(2, next),
                    point(1, next),
                ],
                [tint(1), tint(2), tint(2), tint(1)],
            );
        }
    }
    if brush.is_empty() && *was_empty {
        return;
    }
    if let Some(mut mesh) = meshes.get_mut(&target.0) {
        *was_empty = brush.swap_into(&mut mesh);
    }
}
