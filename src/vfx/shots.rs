//! Enemy shots, all drawn into two meshes: a camera-facing head and a short tail.
//!
//! Every hostile shot has the same ivory centre (the size of what hurts), warning-colour band
//! and dark edge, with fins that tell the kinds apart. A turned shot keeps its shape and swaps
//! the closed band for two open arcs in the skater's shell colour.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::tuning::world::SHOT_RADIUS;
use sim::world::{Shot, ShotKind};

use crate::mesh::Brush;
use crate::session::Session;
use crate::style::Style;
use crate::vfx::Glows;

/// Height shots fly at.
const HEIGHT: f32 = 0.6;
/// Seconds of travel the tail shows, and its longest.
const TAIL_SECS: f32 = 0.08;
const TAIL_MAX: f32 = 1.2;
/// Seconds the mark stays where a shot turned.
const TURN_MARK_SECS: f32 = 0.12;
/// How far a head is pulled towards the eye, to lie over particles.
const LIFT: f32 = 0.7;
const BAND: f32 = 0.31;
const EDGE: f32 = 0.36;

#[derive(Resource)]
struct ShotMeshes {
    heads: Handle<Mesh>,
    tails: Handle<Mesh>,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, draw);
}

fn setup(
    mut commands: Commands,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let heads = meshes.add(Brush::default().mesh());
    let tails = meshes.add(Brush::default().mesh());
    let head = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        // Sorted after the other see-through meshes, so nothing is painted over a shot.
        depth_bias: 40.0,
        ..default()
    });
    for (mesh, material) in [(heads.clone(), head), (tails.clone(), style.paint.clone())] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            bevy::camera::visibility::NoFrustumCulling,
            NotShadowCaster,
        ));
    }
    commands.insert_resource(ShotMeshes { heads, tails });
}

/// The colours one shot is drawn in.
#[derive(Clone, Copy)]
struct Paint {
    band: LinearRgba,
    fin: LinearRgba,
    ink: LinearRgba,
    core: LinearRgba,
}

fn shade(color: LinearRgba, by: f32) -> LinearRgba {
    LinearRgba::new(
        color.red * by,
        color.green * by,
        color.blue * by,
        color.alpha,
    )
}

/// A camera-facing drawing surface around one shot.
struct Card<'a> {
    brush: &'a mut Brush,
    centre: Vec3,
    right: Vec3,
    up: Vec3,
}

impl Card<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.centre + self.right * p.x + self.up * p.y
    }

    fn triangle(&mut self, corners: [Vec2; 3], color: LinearRgba) {
        let corners = corners.map(|p| self.at(p));
        self.brush.triangle(corners, [color; 3]);
    }

    /// Flat facets between two radii from angle `from` to `to`, each lit from the upper left.
    fn band(&mut self, inner: f32, outer: f32, from: f32, to: f32, color: LinearRgba) {
        let facets = ((to - from) / (TAU / 10.0)).ceil().max(1.0) as usize;
        let step = (to - from) / facets as f32;
        for i in 0..facets {
            let a = from + step * i as f32;
            let b = a + step;
            let lit = 0.88 + 0.16 * ((a + b) / 2.0 - 2.2).cos();
            let [a, b] = [Vec2::from_angle(a), Vec2::from_angle(b)];
            let tint = shade(color, lit);
            if inner <= 0.0 {
                self.triangle([Vec2::ZERO, a * outer, b * outer], tint);
            } else {
                self.triangle([a * inner, a * outer, b * outer], tint);
                self.triangle([a * inner, b * outer, b * inner], tint);
            }
        }
    }

    /// A pointed fin with a dark edge, `along` out from the centre.
    fn fin(&mut self, along: Vec2, base: f32, tip: f32, half: f32, paint: Paint) {
        let side = along.perp();
        let shape = |grow: f32| {
            [
                along * (base - grow) + side * (half + grow),
                along * (tip + grow * 1.8),
                along * (base - grow) - side * (half + grow),
            ]
        };
        self.triangle(shape(0.07), paint.ink);
        self.triangle(shape(0.0), paint.fin);
    }

    /// What sets the kinds apart, outside the band.
    fn fins(&mut self, kind: ShotKind, heading: Vec2, clock: f32, paint: Paint) {
        match kind {
            // An arrow: a nose and two swept tail feathers.
            ShotKind::Dart => {
                self.fin(heading, 0.3, 0.6, 0.16, paint);
                for turn in [-0.62, 0.62] {
                    let back = Vec2::from_angle(turn).rotate(-heading);
                    self.fin(back, 0.3, 0.52, 0.09, paint);
                }
            }
            // A hanging bell: a crown above and a flared lip below, swaying.
            ShotKind::Chime => {
                let tilt = Vec2::from_angle((clock * 5.0).sin() * 0.22);
                let p = |x: f32, y: f32| tilt.rotate(Vec2::new(x, y));
                for (grow, color) in [(0.07, paint.ink), (0.0, paint.fin)] {
                    let lip = -0.48 - grow;
                    let (top, wide) = (-0.22, 0.4 + grow);
                    self.triangle([p(-0.28 - grow, top), p(-wide, lip), p(wide, lip)], color);
                    self.triangle(
                        [p(-0.28 - grow, top), p(wide, lip), p(0.28 + grow, top)],
                        color,
                    );
                    self.triangle(
                        [
                            p(-0.12 - grow, 0.32),
                            p(0.0, 0.53 + grow),
                            p(0.12 + grow, 0.32),
                        ],
                        color,
                    );
                }
            }
            // Chipped stone: five blunt nubs, tumbling.
            ShotKind::Bastion => {
                for i in 0..5 {
                    let along = Vec2::from_angle(clock * 3.0 + i as f32 / 5.0 * TAU);
                    let reach = if i % 2 == 0 { 0.52 } else { 0.47 };
                    self.fin(along, 0.29, reach, 0.18, paint);
                }
            }
            // Two long facets, spinning.
            ShotKind::Prism => {
                let along = Vec2::from_angle(clock * 4.0);
                self.fin(along, 0.3, 0.72, 0.13, paint);
                self.fin(-along, 0.3, 0.72, 0.13, paint);
            }
        }
    }

    fn head(&mut self, shot: &Shot, heading: Vec2, clock: f32, paint: Paint) {
        self.fins(shot.kind, heading, clock, paint);
        if shot.friendly {
            // Two arcs with open sides, so the change reads even without colour.
            let facing = heading.to_angle();
            for middle in [facing, facing + PI] {
                let (from, to) = (middle - 1.05, middle + 1.05);
                self.band(BAND, EDGE, from, to, paint.ink);
                self.band(SHOT_RADIUS, BAND, from, to, paint.band);
            }
            self.band(SHOT_RADIUS, SHOT_RADIUS + 0.05, 0.0, TAU, paint.ink);
        } else {
            self.band(BAND, EDGE, 0.0, TAU, paint.ink);
            self.band(SHOT_RADIUS, BAND, 0.0, TAU, paint.band);
        }
        // The centre is exactly as big as what does the damage.
        self.band(
            0.0,
            SHOT_RADIUS,
            FRAC_PI_2 * 0.25,
            TAU + FRAC_PI_2 * 0.25,
            paint.core,
        );
    }
}

/// A tapering strip on the flat from `head` back to `end`.
fn tail(brush: &mut Brush, head: Vec2, end: Vec2, color: LinearRgba, alpha: f32) {
    if head.distance_squared(end) < 0.01 {
        return;
    }
    let ink = LinearRgba::new(0.02, 0.008, 0.015, 1.0);
    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    brush.ribbon(&[
        (at(head, HEIGHT - 0.03), 0.76, ink.with_alpha(0.65 * alpha)),
        (at(end, HEIGHT - 0.03), 0.28, ink.with_alpha(0.3 * alpha)),
    ]);
    brush.ribbon(&[
        (at(head, HEIGHT), 0.6, color.with_alpha(alpha)),
        (at(end, HEIGHT), 0.14, color.with_alpha(0.75 * alpha)),
    ]);
}

#[allow(clippy::too_many_arguments)]
fn draw(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    camera: Single<&Transform, With<Camera3d>>,
    targets: Res<ShotMeshes>,
    mut glows: ResMut<Glows>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut heads: Local<Brush>,
    mut tails: Local<Brush>,
    mut empty: Local<bool>,
) {
    heads.clear();
    tails.clear();
    let alpha = fixed.overstep_fraction();
    let clock = time.elapsed_secs();
    let hostile = LinearRgba::from(style.telegraph_color);
    let mine = LinearRgba::from(style.shell_color);
    let ink = LinearRgba::from(Color::srgb(0.13, 0.06, 0.11));
    let ivory = LinearRgba::from(Color::srgb(1.0, 0.96, 0.86));
    let core = shade(ivory, 1.3).with_alpha(1.0);
    let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());

    for shot in &session.game.world.shots {
        let pos = shot.prev_pos.lerp(shot.pos, alpha);
        let band = if shot.friendly { mine } else { hostile };
        let paint = Paint {
            band,
            fin: shade(band, 0.62).with_alpha(1.0),
            ink,
            core,
        };
        let dir = shot.vel.normalize_or(Vec2::X);
        let speed = shot.vel.length();
        let full = (speed * TAIL_SECS).min(TAIL_MAX);
        let length = full.min(speed * shot.leg_age());
        tail(&mut tails, pos, pos - dir * length, band, 1.0);

        if let Some(turn) = shot.turn {
            // The old leg fades while the new one grows from the point of contact.
            if turn.age < TAIL_SECS && length < full {
                let came = turn.incoming.normalize_or(dir);
                let color = if turn.was_friendly { mine } else { hostile };
                let fade = 1.0 - turn.age / TAIL_SECS;
                tail(
                    &mut tails,
                    turn.at,
                    turn.at - came * (full - length),
                    color,
                    fade,
                );
            }
            if turn.age < TURN_MARK_SECS {
                let tip = Vec3::new(turn.at.x, HEIGHT + 0.02, turn.at.y);
                for arm in [-turn.incoming.normalize_or(dir), dir] {
                    let end = tip + Vec3::new(arm.x, 0.0, arm.y) * 0.75;
                    tails.ribbon(&[(tip, 0.16, core), (end, 0.04, core)]);
                }
            }
        }

        // Which way it is heading on screen.
        let along = Vec3::new(dir.x, 0.0, dir.y);
        let heading = Vec2::new(along.dot(right), along.dot(up)).normalize_or(Vec2::X);
        let world = Vec3::new(pos.x, HEIGHT, pos.y);
        let toward = (camera.translation - world).normalize_or(Vec3::Y);
        Card {
            brush: &mut heads,
            centre: world + toward * LIFT,
            right,
            up,
        }
        .head(shot, heading, clock, paint);
        glows.air(world, 0.3, ivory, 0.35);
    }

    let nothing = heads.is_empty() && tails.is_empty();
    if nothing && *empty {
        return;
    }
    *empty = nothing;
    for (brush, handle) in [(&mut *heads, &targets.heads), (&mut *tails, &targets.tails)] {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            brush.swap_into(&mut mesh);
        }
    }
}
