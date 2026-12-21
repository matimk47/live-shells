//! Attack warnings on the floor: solid edges over a dark backing, so they carry in bright light.
//!
//! The simulation says what each warning means (`sim::entity::Mark`); this turns it into
//! strokes, which the arena paints into one mesh and the little demo stages draw as lines.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::entity::{Ink, Mark};

use crate::mesh::Brush;
use crate::session::Session;
use crate::style::Style;

/// Heights: on the floor, at shot height and at beam height.
const FLOOR: f32 = 0.07;
const SHOT: f32 = 0.6;
const BEAM: f32 = 0.95;
/// How much wider the dark backing is than the stroke on it.
const BACKING: f32 = 0.1;

#[derive(Clone, Copy)]
pub struct Stroke {
    pub a: Vec2,
    pub b: Vec2,
    pub height: f32,
    pub width: f32,
    pub alpha: f32,
    /// Lifted towards white: the attacker's brackets.
    pub bright: bool,
}

#[derive(Resource)]
struct WarningMesh(Handle<Mesh>);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, draw);
}

fn setup(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let mesh = meshes.add(Brush::default().mesh());
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(style.paint.clone()),
        bevy::camera::visibility::NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.insert_resource(WarningMesh(mesh));
}

/// Whether a mark is a warning, drawn here rather than as a thin line.
pub fn is_warning(mark: &Mark) -> bool {
    match mark {
        Mark::Line { ink, .. } | Mark::Ring { ink, .. } => {
            matches!(ink, Ink::Telegraph | Ink::Warning | Ink::Blast)
        }
        _ => true,
    }
}

struct Pen<'a> {
    out: &'a mut Vec<Stroke>,
    height: f32,
    width: f32,
    alpha: f32,
    bright: bool,
}

impl Pen<'_> {
    fn line(&mut self, a: Vec2, b: Vec2) {
        self.out.push(Stroke {
            a,
            b,
            height: self.height,
            width: self.width,
            alpha: self.alpha,
            bright: self.bright,
        });
    }

    /// A broken line.
    fn dashes(&mut self, a: Vec2, b: Vec2) {
        const DASH: f32 = 0.5;
        const GAP: f32 = 0.34;
        let length = a.distance(b);
        let dir = (b - a).normalize_or_zero();
        let mut from = 0.0;
        while from < length {
            self.line(a + dir * from, a + dir * (from + DASH).min(length));
            from += DASH + GAP;
        }
    }

    /// A `>` with its point at `tip`, pointing along `dir`.
    fn head(&mut self, tip: Vec2, dir: Vec2, size: f32) {
        for turn in [-0.65, 0.65] {
            self.line(tip, tip - Vec2::from_angle(turn).rotate(dir) * size);
        }
    }

    fn circle(&mut self, centre: Vec2, radius: f32) {
        let sides = (radius * 12.0).clamp(20.0, 64.0) as usize;
        let at = |i: usize| centre + Vec2::from_angle(i as f32 / sides as f32 * TAU) * radius;
        for i in 0..sides {
            self.line(at(i), at(i + 1));
        }
    }
}

/// Appends what `mark` looks like.
pub fn strokes(mark: Mark, out: &mut Vec<Stroke>) {
    let mut pen = Pen {
        out,
        height: SHOT,
        width: 0.09,
        alpha: 1.0,
        bright: false,
    };
    match mark {
        Mark::Line { a, b, ink } => {
            pen.alpha = if ink == Ink::Telegraph { 1.0 } else { 0.75 };
            pen.line(a, b);
        }
        Mark::Ring {
            center,
            radius,
            ink,
        } => {
            pen.height = FLOOR;
            pen.alpha = if ink == Ink::Warning { 0.7 } else { 0.95 };
            pen.circle(center, radius);
        }
        Mark::Lane { a, b, locked } => {
            pen.alpha = if locked { 1.0 } else { 0.7 };
            pen.dashes(a, b);
            if locked {
                pen.width = 0.14;
                pen.head(b, (b - a).normalize_or_zero(), 0.55);
            }
        }
        Mark::Brackets { at, dir, gap } => {
            pen.width = 0.12;
            pen.bright = true;
            for side in [-1.0, 1.0] {
                let out = dir.perp() * side;
                let middle = at + out * gap;
                let ends = [middle - dir * 0.3, middle + dir * 0.3];
                pen.line(ends[0], ends[1]);
                for end in ends {
                    pen.line(end, end - out * 0.2);
                }
            }
        }
        Mark::Wedge {
            apex,
            dir,
            half_angle,
            length,
        } => {
            pen.height = FLOOR;
            pen.alpha = 0.85;
            let arm = |turn: f32| apex + Vec2::from_angle(turn).rotate(dir) * length;
            for side in [-half_angle, half_angle] {
                pen.dashes(apex.lerp(arm(side), 0.3), arm(side));
            }
            // Left open at the far end: the rush can still steer.
            pen.head(arm(0.0) + dir * 0.35, dir, 0.6);
        }
        Mark::Chevron { at, dir } => {
            pen.height = BEAM;
            pen.width = 0.11;
            pen.head(at, dir, 0.36);
        }
        Mark::Stop { at, across } => {
            pen.height = BEAM;
            pen.width = 0.18;
            pen.bright = true;
            pen.line(at - across * 0.5, at + across * 0.5);
        }
        Mark::Arc {
            center,
            radius,
            from,
            sweep,
            arrow,
            bright,
        } => {
            pen.height = FLOOR + 0.02;
            pen.width = if bright { 0.24 } else { 0.16 };
            pen.bright = bright;
            let at = |turn: f32| center + Vec2::from_angle(turn) * radius;
            let steps = (sweep.abs() * radius * 3.0).ceil().max(3.0) as usize;
            for i in 0..steps {
                let a = from + sweep * i as f32 / steps as f32;
                pen.line(at(a), at(a + sweep / steps as f32));
            }
            if arrow {
                let end = from + sweep;
                let along = Vec2::from_angle(end).perp() * sweep.signum();
                pen.head(at(end) + along * 0.25, along, 0.6);
            } else {
                // Ticks in towards the body, so that the two edges read as a doorway.
                for edge in [from, from + sweep] {
                    let out = Vec2::from_angle(edge);
                    pen.line(center + out * radius, center + out * (radius - 0.55));
                }
            }
        }
        Mark::Return { a, b } => {
            pen.height = BEAM;
            pen.width = 0.09;
            pen.bright = true;
            let length = a.distance(b);
            let dir = (b - a).normalize_or_zero();
            let mut along = 0.5;
            while along < length {
                // Two short arcs with a gap between, either side of the way.
                let at = a + dir * along;
                for side in [-1.0, 1.0] {
                    let out = dir.perp() * side;
                    let points = [-0.9_f32, -0.3, 0.3, 0.9]
                        .map(|turn| at + Vec2::from_angle(turn).rotate(out) * 0.32);
                    for pair in points.windows(2) {
                        pen.line(pair[0], pair[1]);
                    }
                }
                along += 1.1;
            }
        }
        Mark::Teeth { center, radius } => {
            pen.height = FLOOR + 0.01;
            pen.width = 0.07;
            pen.alpha = 0.8;
            let teeth = (radius * 9.0).round().max(7.0) as usize;
            let at = |i: f32, r: f32| center + Vec2::from_angle(i / teeth as f32 * TAU) * r;
            for i in 0..teeth {
                let i = i as f32;
                let tip = at(i + 0.5, radius + 0.26);
                pen.line(at(i, radius), tip);
                pen.line(tip, at(i + 1.0, radius));
            }
        }
    }
}

fn paint(brush: &mut Brush, stroke: &Stroke, grow: f32, height: f32, color: LinearRgba) {
    let dir = (stroke.b - stroke.a).normalize_or_zero();
    let half = (stroke.width + grow) / 2.0;
    let side = dir.perp() * half;
    // Run past the ends, so that joins are filled.
    let (a, b) = (stroke.a - dir * half, stroke.b + dir * half);
    let at = |p: Vec2| Vec3::new(p.x, height, p.y);
    brush.quad(
        [at(a - side), at(b - side), at(b + side), at(a + side)],
        [color; 4],
    );
}

fn draw(
    session: Res<Session>,
    style: Res<Style>,
    target: Res<WarningMesh>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brush: Local<Brush>,
    mut marks: Local<Vec<Mark>>,
    mut lines: Local<Vec<Stroke>>,
    mut empty: Local<bool>,
) {
    marks.clear();
    lines.clear();
    brush.clear();
    marks.append(&mut session.game.marks());
    for &mark in marks.iter().filter(|m| is_warning(m)) {
        strokes(mark, &mut lines);
    }
    let base = LinearRgba::from(style.telegraph_color);
    let bright = base.mix(&LinearRgba::WHITE, 0.55);
    let ink = LinearRgba::new(0.02, 0.006, 0.014, 0.6);
    for line in lines.iter() {
        let color = ink.with_alpha(ink.alpha * line.alpha);
        paint(&mut brush, line, BACKING, line.height - 0.004, color);
    }
    for line in lines.iter() {
        let color = if line.bright { bright } else { base };
        paint(
            &mut brush,
            line,
            0.0,
            line.height,
            color.with_alpha(line.alpha),
        );
    }
    if brush.is_empty() && *empty {
        return;
    }
    if let Some(mut mesh) = meshes.get_mut(&target.0) {
        *empty = brush.swap_into(&mut mesh);
    }
}
