//! Reactive swaying grass tufts around the rim, pillars and pond banks.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::collision::{closest_on_segment, point_in_polygon};

fn distance_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    point.distance(closest_on_segment(point, a, b))
}

use crate::mesh::{Brush, scatter};
use crate::session::Session;
use crate::style::Style;

const TUFT_COUNT: usize = 84;
const BEND_RADIUS: f32 = 2.0;

struct Blade {
    yaw: f32,
    lean: f32,
    height: f32,
    width: f32,
}

struct Tuft {
    pos: Vec2,
    phase: f32,
    bend: Vec2,
    blades: [Blade; 5],
}

#[derive(Resource, Default)]
struct GrassField {
    tufts: Vec<Tuft>,
    last_layout: Option<u32>,
}

#[derive(Resource)]
struct GrassTarget(Handle<Mesh>);

pub fn plugin(app: &mut App) {
    app.init_resource::<GrassField>()
        .add_systems(Startup, setup)
        .add_systems(Update, draw);
}

fn setup(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let mesh = meshes.add(Brush::default().mesh());
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(style.grass.clone()),
        NotShadowCaster,
    ));
    commands.insert_resource(GrassTarget(mesh));
}

fn seed(field: &mut GrassField, session: &Session) {
    field.tufts.clear();
    let arena = &session.game.arena;
    let center = arena.center();
    let half = arena
        .boundary
        .iter()
        .fold(Vec2::ONE, |m, &p| m.max((p - center).abs()));

    let mut s = 4200u32 + session.layout.wrapping_mul(97);
    let mut next = || {
        s = s.wrapping_add(1);
        scatter(s)
    };

    let clear_of_obstacles = |p: Vec2| {
        if !point_in_polygon(p, &arena.boundary) {
            return false;
        }
        if arena
            .edges()
            .any(|[a, b]| distance_to_segment(p, a, b) < 0.7)
        {
            return false;
        }
        if arena
            .walls
            .iter()
            .filter(|w| w.alive)
            .any(|w| distance_to_segment(p, w.seg[0], w.seg[1]) < 1.1)
        {
            return false;
        }
        if arena.pillars.iter().any(|&(c, r)| p.distance(c) < r + 0.55) {
            return false;
        }
        if session.water.iter().any(|&(c, r)| p.distance(c) < r + 0.25) {
            return false;
        }
        // Keep grass out of chasms, thermal vents and other floor fixtures.
        if session
            .game
            .world
            .bodies()
            .any(|b| b.floor && p.distance(b.pos) < b.radius + 0.45)
        {
            return false;
        }
        true
    };

    let mut tries = 0;
    while field.tufts.len() < TUFT_COUNT && tries < TUFT_COUNT * 16 {
        tries += 1;
        // Prefer clustering near rim walls, pillars and pond banks.
        let p = match tries % 3 {
            0 if !session.water.is_empty() => {
                let (c, r) = session.water[tries % session.water.len()];
                let angle = next() * std::f32::consts::TAU;
                c + Vec2::from_angle(angle) * (r + 0.35 + next() * 1.1)
            }
            1 if !arena.pillars.is_empty() => {
                let (c, r) = arena.pillars[tries % arena.pillars.len()];
                let angle = next() * std::f32::consts::TAU;
                c + Vec2::from_angle(angle) * (r + 0.65 + next() * 1.2)
            }
            _ => {
                let x = center.x + (next() * 2.0 - 1.0) * half.x * 0.94;
                let z = center.y + (next() * 2.0 - 1.0) * half.y * 0.94;
                let candidate = Vec2::new(x, z);
                // Bias away from the very middle so the combat space stays wide open.
                let from_center = candidate.distance(center) / half.length();
                if from_center < 0.35 {
                    continue;
                }
                candidate
            }
        };
        if !clear_of_obstacles(p) {
            continue;
        }
        let blades = std::array::from_fn(|i| Blade {
            yaw: i as f32 / 5.0 * std::f32::consts::TAU + next() * 0.7,
            lean: 0.24 + next() * 0.30,
            height: 0.56 + next() * 0.48,
            width: 0.12 + next() * 0.06,
        });
        field.tufts.push(Tuft {
            pos: p,
            phase: next() * std::f32::consts::TAU,
            bend: Vec2::ZERO,
            blades,
        });
    }
}

fn draw(
    time: Res<Time>,
    session: Res<Session>,
    target: Res<GrassTarget>,
    mut field: ResMut<GrassField>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brush: Local<Brush>,
) {
    if field.last_layout != Some(session.layout) {
        field.last_layout = Some(session.layout);
        seed(&mut field, &session);
    }
    let dt = time.delta_secs();
    let elapsed = time.elapsed_secs();
    let wind_dir = Vec2::new(0.75, 0.66);
    let game = &session.game;

    // Collect movers that part the grass.
    let mut movers = Vec::with_capacity(game.shells.len() + 8);
    movers.push((game.player.pos, 1.35));
    for shell in game.shells.iter().filter(|s| s.is_out()) {
        movers.push((shell.pos, 0.85));
    }
    for body in game.world.bodies() {
        if body.alive() && !body.floor && !body.airborne && body.vel.length_squared() > 0.25 {
            movers.push((body.pos, body.radius + 0.5));
        }
    }

    let base_col = LinearRgba::WHITE;
    let tip_col = LinearRgba::new(1.12, 1.15, 0.92, 1.0);
    let ease = 1.0 - (-8.0 * dt).exp();

    brush.clear();
    for tuft in &mut field.tufts {
        let mut push = Vec2::ZERO;
        for &(pos, reach) in &movers {
            let delta = tuft.pos - pos;
            let dist = delta.length();
            let range = BEND_RADIUS * 0.5 + reach;
            if dist < range {
                let strength = (1.0 - dist / range).clamp(0.0, 1.0);
                push += delta.normalize_or(Vec2::X) * (strength * 0.42);
            }
        }
        tuft.bend = tuft.bend.lerp(push.clamp_length_max(0.45), ease);

        let gust = (elapsed * 2.1 + tuft.phase + tuft.pos.x * 0.22).sin() * 0.12
            + (elapsed * 3.7 + tuft.phase * 1.9).sin() * 0.04;
        let sway = wind_dir * gust + tuft.bend;

        for blade in &tuft.blades {
            let out = Vec2::from_angle(blade.yaw);
            let side = out.perp() * blade.width;
            let base = Vec3::new(tuft.pos.x, 0.0, tuft.pos.y);
            let tip_xz = tuft.pos + out * blade.lean + sway;
            let squash = (1.0 - tuft.bend.length() * 0.7).clamp(0.45, 1.0);
            let tip = Vec3::new(tip_xz.x, blade.height * squash, tip_xz.y);
            let left = base + Vec3::new(side.x, 0.0, side.y);
            let right = base - Vec3::new(side.x, 0.0, side.y);
            brush.triangle([left, right, tip], [base_col, base_col, tip_col]);
        }
    }

    if let Some(mut mesh) = meshes.get_mut(&target.0) {
        brush.write(&mut mesh);
    }
}
