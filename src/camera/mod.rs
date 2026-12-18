//! Tilted telephoto camera: fits the clearing to the window, leans towards the aim and eases
//! out when shells rest near the edges.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use sim::framing::{center_offset, required_distance};
use sim::tuning::camera::{DISTANCE, FOV_Y_DEG, MAX_ZOOM_OUT, PITCH_DEG};

use crate::arena::WALL_HEIGHT;
use crate::session::Session;

const LOOK_AHEAD: f32 = 0.9;
/// Critically damped spring for the look-ahead.
const SPRING: f32 = 36.0;
const DAMPING: f32 = 12.0;
/// Room left around the outline for the look-ahead and rim walls.
const MARGIN: f32 = 1.0;
/// Shells beyond this share of the way to the edge ease the camera out.
const EDGE: f32 = 0.75;
const EDGE_ZOOM: f32 = 1.1;

#[derive(Component, Default)]
struct Rig {
    lean: Vec2,
    lean_velocity: Vec2,
    zoom: f32,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(Update, follow);
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        // Palette colours reach the screen exactly as the region file names them.
        Tonemapping::None,
        Projection::from(PerspectiveProjection {
            fov: FOV_Y_DEG.to_radians(),
            ..default()
        }),
        Transform::default(),
        Rig {
            zoom: 1.0,
            ..default()
        },
    ));
}

fn follow(
    time: Res<Time>,
    session: Res<Session>,
    camera: Single<(&Camera, &mut Transform, &mut Rig)>,
) {
    let (camera, mut transform, mut rig) = camera.into_inner();
    let game = &session.game;
    let pitch = PITCH_DEG.to_radians();
    let fov = FOV_Y_DEG.to_radians();
    let aspect = camera
        .logical_viewport_size()
        .map_or(16.0 / 9.0, |size| size.x / size.y.max(1.0));

    let center = game.arena.center();
    let outline = || {
        game.arena.boundary.iter().flat_map(move |&p| {
            let p = p + (p - center).normalize_or_zero() * MARGIN;
            [Vec3::new(p.x, 0.0, p.y), Vec3::new(p.x, WALL_HEIGHT, p.y)]
        })
    };
    let look_at = |distance: f32, lean: Vec2| {
        Vec3::new(
            center.x + lean.x,
            0.0,
            center.y + lean.y + center_offset(distance, pitch, fov),
        )
    };
    let mut distance = DISTANCE;
    for _ in 0..3 {
        distance = required_distance(outline(), look_at(distance, Vec2::ZERO), pitch, fov, aspect)
            .max(DISTANCE);
    }

    let half = game
        .arena
        .boundary
        .iter()
        .fold(Vec2::ONE, |half, &p| half.max((p - center).abs()));
    let spread = game
        .shells
        .iter()
        .filter(|s| s.is_out())
        .map(|s| ((s.pos - center).abs() / half).max_element())
        .fold(0.0, f32::max);
    let edge = ((spread - EDGE) / (1.0 - EDGE)).clamp(0.0, 1.0);
    let zoom_goal = (1.0 + (EDGE_ZOOM - 1.0) * edge).min(MAX_ZOOM_OUT);

    // Capped so a long hitch cannot make the spring explode.
    let dt = time.delta_secs().min(0.05);
    let pull = (game.player.aim * LOOK_AHEAD - rig.lean) * SPRING - rig.lean_velocity * DAMPING;
    rig.lean_velocity += pull * dt;
    let step = rig.lean_velocity * dt;
    rig.lean += step;
    rig.zoom += (zoom_goal - rig.zoom) * (1.0 - (-2.0 * dt).exp());

    let distance = distance * rig.zoom;
    let target = look_at(distance, rig.lean);
    *transform =
        Transform::from_translation(target + Vec3::new(0.0, pitch.sin(), pitch.cos()) * distance)
            .looking_at(target, Vec3::Y);
}
