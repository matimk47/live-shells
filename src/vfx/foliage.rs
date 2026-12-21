//! The garden growing through the ruins: grass along walls and pillars, ferns, glowing flowers
//! and mushrooms, reeds and lily pads at the pools, fallen leaves and fireflies. It sways in
//! the wind and parts for whatever moves through it.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::collision::{closest_on_segment, point_in_polygon};

use crate::mesh::{Brush, scatter};
use crate::session::Session;
use crate::style::{DayCycle, Style};

/// Only what could be on screen is rebuilt each frame.
const REACH: Vec2 = Vec2::new(30.0, 24.0);
const FIREFLIES: usize = 90;
/// The garden is rebuilt a slice at a time, one slice a frame, to keep each frame's upload
/// small. Sway is slow enough that nobody sees a plant move at a quarter of the frame rate.
const SLICES: usize = 4;
/// Screen right and screen up for a sprite facing the camera.
const FACING: [Vec3; 2] = [Vec3::X, Vec3::new(0.0, 0.59, -0.81)];
const FLAT: [Vec3; 2] = [Vec3::X, Vec3::Z];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Grass,
    Fern,
    Flowers,
    Shrooms,
    Reeds,
    Lily,
    Leaf,
}

struct Plant {
    pos: Vec2,
    kind: Kind,
    size: f32,
    seed: u32,
    /// How far something passing has pushed it over.
    bend: Vec2,
}

#[derive(Resource, Default)]
struct Garden {
    plants: Vec<Plant>,
    /// Where fireflies hang about.
    haunts: Vec<Vec2>,
    built: Option<(u32, u32)>,
}

/// For each slice: lit leaves, things that shine, and their halos.
#[derive(Resource)]
struct GardenMeshes([[Handle<Mesh>; 3]; SLICES]);

pub fn plugin(app: &mut App) {
    app.init_resource::<Garden>()
        .add_systems(Startup, setup)
        .add_systems(Update, draw);
}

fn setup(
    mut commands: Commands,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let leaf_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.92,
        reflectance: 0.2,
        cull_mode: None,
        ..default()
    });
    let bright_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let mut layer = |material: &Handle<StandardMaterial>| {
        let mesh = meshes.add(Brush::default().mesh());
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            // The mesh spans the room and keeps changing.
            bevy::camera::visibility::NoFrustumCulling,
        ));
        mesh
    };
    let slices =
        std::array::from_fn(|_| [&leaf_material, &bright_material, &style.glow].map(&mut layer));
    commands.insert_resource(GardenMeshes(slices));
}

/// A repeatable stream of values in `0..1`.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1);
        scatter(self.0)
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.roll()
    }
}

fn near_segment(p: Vec2, a: Vec2, b: Vec2, reach: f32) -> bool {
    p.distance(closest_on_segment(p, a, b)) < reach
}

fn grow(garden: &mut Garden, session: &Session) {
    garden.plants.clear();
    garden.haunts.clear();
    let game = &session.game;
    let arena = &game.arena;
    let mut dice = Dice(7_700 + session.layout.wrapping_mul(131));
    let entrance = game.spawn();

    // Ground that something else needs, and doorways.
    let open = |p: Vec2| {
        point_in_polygon(p, &arena.boundary)
            && !arena
                .walls
                .iter()
                .any(|w| w.alive && near_segment(p, w.seg[0], w.seg[1], 0.42))
            && !arena.pillars.iter().any(|&(c, r)| p.distance(c) < r + 0.15)
            && !arena.patches.iter().any(|patch| patch.contains(p, 0.35))
            && !game
                .world
                .bodies()
                .any(|b| b.floor && p.distance(b.pos) < b.radius + 0.4)
            && p.distance(entrance) > 3.0
            && !session.run.archways.iter().any(|a| p.distance(a.pos) < 3.4)
    };
    let wet = |p: Vec2| session.water.iter().any(|&(c, r)| p.distance(c) < r + 0.15);
    let plant = |garden: &mut Garden, dice: &mut Dice, pos: Vec2, kind: Kind, size: f32| {
        if open(pos) && (matches!(kind, Kind::Reeds | Kind::Lily | Kind::Leaf) || !wet(pos)) {
            garden.plants.push(Plant {
                pos,
                kind,
                size,
                seed: (dice.roll() * 1_000_000.0) as u32,
                bend: Vec2::ZERO,
            });
            true
        } else {
            false
        }
    };
    let pick = |dice: &mut Dice| match (dice.roll() * 100.0) as u32 {
        0..66 => Kind::Grass,
        66..78 => Kind::Fern,
        78..92 => Kind::Flowers,
        _ => Kind::Shrooms,
    };

    // Thick along the foot of the rim.
    let count = arena.boundary.len();
    for i in 0..count {
        let (a, b) = (arena.boundary[i], arena.boundary[(i + 1) % count]);
        let along = (b - a).normalize_or_zero();
        let mut inward = along.perp();
        if !point_in_polygon((a + b) / 2.0 + inward * 0.1, &arena.boundary) {
            inward = -inward;
        }
        let steps = (a.distance(b) / 0.52) as usize;
        for step in 0..steps {
            // Gaps and thickets, not a hedge.
            let t = (step as f32 + dice.roll()) / steps as f32;
            let thicket = ((t * a.distance(b) * 0.45 + i as f32 * 2.0).sin() + 1.0) * 0.5;
            if dice.roll() > 0.35 + thicket * 0.6 {
                continue;
            }
            let depth = 0.2 + dice.roll().powi(2) * (0.5 + thicket * 1.6);
            let pos = a.lerp(b, t) + inward * depth;
            let kind = pick(&mut dice);
            let size = dice.between(0.75, 1.35) * (1.2 - depth * 0.18).max(0.6);
            if plant(garden, &mut dice, pos, kind, size) && dice.roll() < 0.12 {
                garden.haunts.push(pos);
            }
        }
    }
    // Round the foot of walls and pillars.
    for wall in arena.walls.iter().filter(|w| w.alive) {
        let [a, b] = wall.seg;
        let side = (b - a).normalize_or_zero().perp();
        let steps = (a.distance(b) / 0.5) as usize + 1;
        for _ in 0..steps {
            if dice.roll() > 0.5 {
                continue;
            }
            let flip = if dice.roll() < 0.5 { 1.0 } else { -1.0 };
            let pos = a.lerp(b, dice.roll()) + side * flip * dice.between(0.45, 0.9);
            let kind = pick(&mut dice);
            let size = dice.between(0.55, 0.95);
            plant(garden, &mut dice, pos, kind, size);
        }
    }
    for &(center, radius) in &arena.pillars {
        for _ in 0..16 {
            let pos =
                center + Vec2::from_angle(dice.roll() * TAU) * (radius + dice.between(0.2, 0.9));
            let kind = pick(&mut dice);
            let size = dice.between(0.55, 1.0);
            plant(garden, &mut dice, pos, kind, size);
        }
    }
    // Reeds on the banks and pads on the water.
    for &(center, radius) in &session.water {
        for _ in 0..(radius * 9.0) as usize {
            let angle = dice.roll() * TAU;
            let pos = center + Vec2::from_angle(angle) * (radius + dice.between(-0.15, 0.55));
            let kind = if dice.roll() < 0.55 {
                Kind::Reeds
            } else {
                Kind::Grass
            };
            let size = dice.between(0.7, 1.2);
            plant(garden, &mut dice, pos, kind, size);
        }
        for _ in 0..(radius * 2.6) as usize {
            let pos =
                center + Vec2::from_angle(dice.roll() * TAU) * (radius * dice.roll().sqrt() * 0.78);
            let size = dice.between(0.6, 1.25);
            plant(garden, &mut dice, pos, Kind::Lily, size);
        }
        garden.haunts.push(center);
        garden.haunts.push(center + Vec2::new(radius, 0.0));
    }
    // Loose patches out in the open, low enough to read shells over.
    let (low, high) = arena.bounds();
    let span = high - low;
    for _ in 0..70 {
        let seat = low + span * Vec2::new(dice.roll(), dice.roll());
        for _ in 0..(3.0 + dice.roll() * 9.0) as usize {
            let pos = seat + Vec2::from_angle(dice.roll() * TAU) * dice.roll() * 1.3;
            let kind = if dice.roll() < 0.14 {
                Kind::Flowers
            } else {
                Kind::Grass
            };
            let size = dice.between(0.35, 0.65);
            plant(garden, &mut dice, pos, kind, size);
        }
    }
    for _ in 0..650 {
        let pos = low + span * Vec2::new(dice.roll(), dice.roll());
        let size = dice.between(0.6, 1.4);
        plant(garden, &mut dice, pos, Kind::Leaf, size);
    }
}

/// The colours plants are painted with, from the region.
struct Paint {
    root: LinearRgba,
    leaf: LinearRgba,
    tip: LinearRgba,
    bloom: LinearRgba,
    glow: LinearRgba,
}

fn times(c: LinearRgba, k: f32) -> LinearRgba {
    LinearRgba::new(c.red * k, c.green * k, c.blue * k, c.alpha)
}

fn draw(
    time: Res<Time>,
    session: Res<Session>,
    style: Res<Style>,
    day: Res<DayCycle>,
    target: Res<GardenMeshes>,
    mut garden: ResMut<Garden>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brushes: Local<[Brush; 3]>,
    mut turn: Local<usize>,
    mut drawn: Local<[f32; SLICES]>,
    mut movers: Local<Vec<(Vec2, f32)>>,
    mut was_empty: Local<[[bool; 3]; SLICES]>,
    mut next_slice_at: Local<f32>,
) {
    let key = (session.layout, session.game.arena.version);
    let fresh = garden.built != Some(key);
    let now = time.elapsed_secs();
    if fresh {
        garden.built = Some(key);
        grow(&mut garden, &session);
        *was_empty = [[false; 3]; SLICES];
        *next_slice_at = 0.0;
    } else if now < *next_slice_at {
        return;
    }
    // Cap garden rebuilds at 60 slices/sec (15 Hz per slice for slow wind sway) so high-refresh
    // frames skip uploading huge static-ish foliage meshes.
    *next_slice_at = now + 1.0 / 60.0;

    let game = &session.game;
    let focus = game.player.pos;

    // What parts the grass.
    movers.clear();
    movers.push((focus, 1.2));
    movers.extend(
        game.shells
            .iter()
            .filter(|s| s.is_out())
            .map(|s| (s.pos, 0.9)),
    );
    movers.extend(
        game.world
            .bodies()
            .filter(|b| !b.floor && !b.airborne && b.vel.length_squared() > 0.25)
            .map(|b| (b.pos, b.radius + 0.4)),
    );

    let night = day.lantern_factor(0.05);
    let foliage = LinearRgba::from(style.foliage_color);
    let tip = LinearRgba::from(style.foliage_tip_color);
    let glow = LinearRgba::from(style.glow_color);
    let paint = Paint {
        root: times(foliage, 0.28),
        leaf: foliage,
        tip,
        bloom: times(tip.mix(&LinearRgba::WHITE, 0.25), 1.15 + night * 1.2),
        glow: times(glow, 1.1 + night * 1.6),
    };

    // A new garden is drawn whole, so nothing of the last one lingers.
    let slices = if fresh { 0..SLICES } else { *turn..*turn + 1 };
    *turn = (*turn + 1) % SLICES;
    // Fireflies are brighter as the light goes.
    let strength = 0.35 + night * 0.9;
    for slice in slices {
        for brush in brushes.iter_mut() {
            brush.clear();
        }
        let [leaves, bright, halos] = &mut *brushes;
        let ease = 1.0 - (-7.0 * (now - drawn[slice]).max(0.0)).exp();
        drawn[slice] = now;
        for plant in garden.plants.iter_mut().skip(slice).step_by(SLICES) {
            let off = (plant.pos - focus).abs();
            if off.x > REACH.x || off.y > REACH.y {
                continue;
            }
            let mut push = Vec2::ZERO;
            if !matches!(plant.kind, Kind::Lily | Kind::Leaf) {
                for &(pos, reach) in movers.iter() {
                    let delta = plant.pos - pos;
                    let dist2 = delta.length_squared();
                    if dist2 < reach * reach {
                        let distance = dist2.sqrt();
                        push += delta.normalize_or(Vec2::X) * (1.0 - distance / reach) * 0.6;
                    }
                }
            }
            plant.bend = plant.bend.lerp(push.clamp_length_max(0.5), ease);
            let phase = plant.seed as f32 * 0.013;
            let gust = (now * 1.5 - plant.pos.x * 0.34 - plant.pos.y * 0.2).sin() * 0.09
                + (now * 3.3 + phase).sin() * 0.025;
            let sway = Vec2::new(0.8, 0.6) * gust + plant.bend;
            draw_plant(plant, sway, now, &paint, leaves, bright, halos);
        }

        if !garden.haunts.is_empty() {
            for i in (slice..FIREFLIES).step_by(SLICES) {
                let seed = 31_000 + i as u32 * 7;
                let home = garden.haunts[i % garden.haunts.len()];
                let turn = now * (0.25 + scatter(seed) * 0.4) + scatter(seed + 1) * TAU;
                let at = home
                    + Vec2::new(turn.cos(), (turn * 1.3).sin()) * (0.5 + scatter(seed + 2) * 1.8);
                let height = 0.5 + scatter(seed + 3) * 1.1 + (now * 1.7 + turn).sin() * 0.18;
                let blink =
                    0.55 + 0.45 * (now * (1.4 + scatter(seed + 4)) + scatter(seed + 5) * TAU).sin();
                let spot = Vec3::new(at.x, height, at.y);
                bright.disc(
                    spot,
                    FACING,
                    0.028,
                    6,
                    times(glow, 3.0 * blink * strength + 0.4),
                );
                halos.disc(
                    spot,
                    FACING,
                    0.16,
                    8,
                    times(glow, 0.22 * blink * strength).with_alpha(1.0),
                );
            }
        }

        for (layer, (brush, handle)) in brushes.iter_mut().zip(&target.0[slice]).enumerate() {
            if brush.is_empty() && was_empty[slice][layer] {
                continue;
            }
            if let Some(mut mesh) = meshes.get_mut(handle) {
                was_empty[slice][layer] = brush.swap_into(&mut mesh);
            }
        }
    }
}

fn draw_plant(
    plant: &Plant,
    sway: Vec2,
    now: f32,
    paint: &Paint,
    leaves: &mut Brush,
    bright: &mut Brush,
    halos: &mut Brush,
) {
    let mut dice = Dice(plant.seed);
    let size = plant.size;
    let at = |p: Vec2, height: f32| Vec3::new(p.x, height, p.y);
    let shade = dice.between(0.78, 1.18);
    let warmth = dice.roll() * 0.45;
    let leaf = times(paint.leaf.mix(&paint.tip, warmth), shade);
    let tip = times(paint.tip, shade);
    let root = paint.root;

    // One curved blade in two pieces.
    let blade = |leaves: &mut Brush, yaw: f32, lean: f32, height: f32, width: f32| {
        let out = Vec2::from_angle(yaw);
        let side = out.perp() * width;
        let base = plant.pos + out * 0.06 * size;
        let squash = (1.0 - plant.bend.length() * 0.6).clamp(0.5, 1.0);
        let middle = base + out * lean * 0.35 + sway * 0.4 * height;
        let end = base + out * lean + sway * height * 1.5;
        let (low, high) = (height * 0.62 * squash, height * squash);
        leaves.quad(
            [
                at(base - side, 0.0),
                at(base + side, 0.0),
                at(middle + side * 0.7, low),
                at(middle - side * 0.7, low),
            ],
            [root, root, leaf, leaf],
        );
        leaves.triangle(
            [
                at(middle - side * 0.7, low),
                at(middle + side * 0.7, low),
                at(end, high),
            ],
            [leaf, leaf, tip],
        );
    };

    match plant.kind {
        Kind::Grass => {
            // Short outer leaves fan out below a taller centre. A crease catches
            // the light even when the camera looks straight down the blade.
            let turn = dice.roll() * TAU;
            let green = leaf.mix(&root, 0.22);
            let light = green.mix(&tip, 0.24);
            let squash = (1.0 - plant.bend.length() * 0.6).max(0.5);
            for i in 0..6 {
                let out = Vec2::from_angle(turn + i as f32 * 2.4);
                let spread = i as f32 / 5.0;
                let height = (0.39 - 0.2 * spread) * dice.between(0.85, 1.1) * size;
                let side = out.perp() * size * 0.065;
                let base = plant.pos + out * 0.045 * size;
                let reach = out * (0.07 + 0.25 * spread) * size + sway * height;
                let ridge = at(base + reach * 0.34, height * squash * 0.69);
                let end = at(base + reach, height * squash);
                for (offset, tint) in [(side, light), (-side, green)] {
                    let foot = at(base + offset, 0.0);
                    leaves.triangle([foot, at(base, 0.0), ridge], [root, root, tint]);
                    leaves.triangle([ridge, foot, end], [tint, root, tint]);
                }
            }
        }
        Kind::Reeds => {
            for i in 0..6 {
                let yaw = i as f32 / 6.0 * TAU + dice.roll();
                let height = dice.between(0.55, 1.05) * size;
                blade(leaves, yaw, 0.16 * size, height, 0.028 * size);
                if i % 3 == 0 {
                    let top = plant.pos + Vec2::from_angle(yaw) * 0.12 + sway * height;
                    let head = times(paint.glow, 0.34);
                    leaves.disc(at(top, height), FACING, 0.055 * size, 6, head);
                    leaves.disc(at(top, height + 0.09), FACING, 0.045 * size, 6, head);
                }
            }
        }
        Kind::Fern => {
            for i in 0..7 {
                let yaw = i as f32 / 7.0 * TAU + dice.roll() * 0.6;
                let out = Vec2::from_angle(yaw);
                let side = out.perp();
                let reach = dice.between(0.4, 0.72) * size;
                let crest = plant.pos + out * reach * 0.5 + sway * 0.3;
                let end = plant.pos + out * reach + sway * 0.5;
                let width = 0.13 * size;
                let lift = dice.between(0.22, 0.38) * size;
                let base = at(plant.pos, 0.04);
                leaves.triangle(
                    [base, at(crest + side * width, lift), at(crest, lift + 0.03)],
                    [root, leaf, leaf],
                );
                leaves.triangle(
                    [base, at(crest, lift + 0.03), at(crest - side * width, lift)],
                    [root, leaf, leaf],
                );
                leaves.triangle(
                    [
                        at(crest + side * width, lift),
                        at(end, 0.1),
                        at(crest, lift + 0.03),
                    ],
                    [leaf, tip, leaf],
                );
                leaves.triangle(
                    [
                        at(crest, lift + 0.03),
                        at(end, 0.1),
                        at(crest - side * width, lift),
                    ],
                    [leaf, tip, leaf],
                );
            }
        }
        Kind::Flowers => {
            for i in 0..5 {
                let yaw = i as f32 / 5.0 * TAU + dice.roll();
                blade(leaves, yaw, 0.18 * size, 0.2 * size, 0.045 * size);
            }
            for _ in 0..(2 + (dice.roll() * 3.0) as usize) {
                let seat =
                    plant.pos + Vec2::from_angle(dice.roll() * TAU) * dice.roll() * 0.26 * size;
                let height = dice.between(0.26, 0.46) * size;
                let head = seat + sway * height;
                let side = Vec2::new(0.012, 0.0);
                leaves.triangle(
                    [at(seat - side, 0.0), at(seat + side, 0.0), at(head, height)],
                    [root, root, leaf],
                );
                bright.disc(at(head, height), FACING, 0.062 * size, 5, paint.bloom);
                bright.disc(
                    at(head, height + 0.008),
                    FACING,
                    0.022 * size,
                    5,
                    paint.glow,
                );
            }
        }
        Kind::Shrooms => {
            for _ in 0..(2 + (dice.roll() * 3.0) as usize) {
                let seat =
                    plant.pos + Vec2::from_angle(dice.roll() * TAU) * dice.roll() * 0.3 * size;
                let height = dice.between(0.12, 0.3) * size;
                let wide = height * dice.between(0.55, 0.8);
                let stem = times(paint.tip, 0.55);
                let side = Vec2::new(wide * 0.2, 0.0);
                leaves.quad(
                    [
                        at(seat - side, 0.0),
                        at(seat + side, 0.0),
                        at(seat + side, height),
                        at(seat - side, height),
                    ],
                    [root, root, stem, stem],
                );
                let apex = at(seat, height + wide * 0.75);
                let rim = times(paint.glow, 0.55);
                for k in 0..8 {
                    let edge =
                        |k: u32| at(seat + Vec2::from_angle(k as f32 / 8.0 * TAU) * wide, height);
                    bright.triangle([apex, edge(k), edge(k + 1)], [paint.glow, rim, rim]);
                }
                halos.disc(
                    at(seat, height),
                    FLAT,
                    wide * 2.6,
                    12,
                    times(paint.glow, 0.07).with_alpha(1.0),
                );
            }
        }
        Kind::Lily => {
            let bob = (now * 1.3 + plant.seed as f32).sin() * 0.008;
            let start = dice.roll() * TAU;
            let radius = 0.3 * size;
            let pad = times(paint.leaf, shade * 0.9);
            let centre = at(plant.pos, 0.028 + bob);
            for k in 0..11 {
                // A wedge is left out of the round.
                let edge = |k: u32| {
                    let angle = start + k as f32 / 12.0 * TAU;
                    at(plant.pos + Vec2::from_angle(angle) * radius, 0.024 + bob)
                };
                leaves.triangle(
                    [centre, edge(k), edge(k + 1)],
                    [pad, root.mix(&pad, 0.6), root.mix(&pad, 0.6)],
                );
            }
            if dice.roll() < 0.3 {
                for k in 0..6 {
                    let out = Vec2::from_angle(start + k as f32 / 6.0 * TAU);
                    let side = out.perp() * 0.06 * size;
                    bright.triangle(
                        [
                            at(plant.pos + side, 0.05 + bob),
                            at(plant.pos + out * 0.19 * size, 0.13 + bob),
                            at(plant.pos - side, 0.05 + bob),
                        ],
                        [paint.bloom; 3],
                    );
                }
                bright.disc(
                    at(plant.pos, 0.11 + bob),
                    FACING,
                    0.04 * size,
                    6,
                    paint.glow,
                );
            }
        }
        Kind::Leaf => {
            let yaw = dice.roll() * TAU;
            let out = Vec2::from_angle(yaw) * 0.11 * size;
            let side = out.perp() * 0.5;
            let color = times(paint.tip.mix(&paint.glow, dice.roll()), 0.55);
            leaves.quad(
                [
                    at(plant.pos - out, 0.012),
                    at(plant.pos + side, 0.02),
                    at(plant.pos + out, 0.012),
                    at(plant.pos - side, 0.016),
                ],
                [color; 4],
            );
        }
    }
}
