//! Procedural particles: expanding dust puffs that break into rings, sparks, debris chunks,
//! muzzle flares, catch bursts and drifting sunlit motes.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::collision::point_in_polygon;
use sim::content::{DecorKind, Material};
use sim::game::Event;

use crate::GameContent;
use crate::mesh::{Brush, scatter};
use crate::session::{Session, SimEvent};
use crate::style::Style;

const MAX_PARTICLES: usize = 384;
const MAX_MOTES: usize = 64;
const HARD_TURN_DOT: f32 = 0.25;
const DUST_INTERVAL: f32 = 0.065;

#[derive(Clone, Copy)]
enum Kind {
    /// Soft round dust puff that grows and turns into a ring.
    Puff,
    /// Expanding flat ring on the floor.
    Ring,
    /// Bright streak along its velocity.
    Spark,
    /// Small solid shard falling with gravity.
    Debris,
}

struct Particle {
    kind: Kind,
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    end_size: f32,
    color: LinearRgba,
    additive: bool,
}

struct Mote {
    pos: Vec3,
    phase: f32,
    speed: f32,
    size: f32,
}

#[derive(Resource, Default)]
pub struct ParticleStore {
    items: Vec<Particle>,
    motes: Vec<Mote>,
    seed: u32,
    dust_timer: f32,
    last_layout: Option<u32>,
}

impl ParticleStore {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(1);
        scatter(self.seed)
    }

    fn rand_signed(&mut self) -> f32 {
        self.rand() * 2.0 - 1.0
    }

    fn push(&mut self, particle: Particle) {
        if self.items.len() >= MAX_PARTICLES {
            self.items.swap_remove(0);
        }
        self.items.push(particle);
    }

    fn puff(&mut self, pos: Vec3, vel: Vec3, size: f32, end_size: f32, life: f32, col: LinearRgba) {
        self.push(Particle {
            kind: Kind::Puff,
            pos,
            vel,
            age: 0.0,
            life,
            size,
            end_size,
            color: col,
            additive: false,
        });
    }

    pub fn ring(&mut self, pos: Vec2, start: f32, end: f32, life: f32, col: LinearRgba, add: bool) {
        self.push(Particle {
            kind: Kind::Ring,
            pos: Vec3::new(pos.x, 0.08, pos.y),
            vel: Vec3::ZERO,
            age: 0.0,
            life,
            size: start,
            end_size: end,
            color: col,
            additive: add,
        });
    }

    pub fn sparks(&mut self, pos: Vec2, count: usize, speed: f32, col: LinearRgba) {
        for _ in 0..count {
            let angle = self.rand() * std::f32::consts::TAU;
            let spd = speed * (0.45 + self.rand() * 0.75);
            let up = 1.8 + self.rand() * 3.5;
            let life = 0.16 + self.rand() * 0.18;
            let size = 0.16 + self.rand() * 0.14;
            self.push(Particle {
                kind: Kind::Spark,
                pos: Vec3::new(pos.x, 0.62, pos.y),
                vel: Vec3::new(angle.cos() * spd, up, angle.sin() * spd),
                age: 0.0,
                life,
                size,
                end_size: 0.02,
                color: col,
                additive: true,
            });
        }
    }

    fn debris(&mut self, pos: Vec2, count: usize, speed: f32, col: LinearRgba) {
        for _ in 0..count {
            let angle = self.rand() * std::f32::consts::TAU;
            let spd = speed * (0.35 + self.rand() * 0.85);
            let up = 2.8 + self.rand() * 4.5;
            let life = 0.35 + self.rand() * 0.35;
            let size = 0.14 + self.rand() * 0.16;
            self.push(Particle {
                kind: Kind::Debris,
                pos: Vec3::new(pos.x, 0.55, pos.y),
                vel: Vec3::new(angle.cos() * spd, up, angle.sin() * spd),
                age: 0.0,
                life,
                size,
                end_size: 0.04,
                color: col,
                additive: false,
            });
        }
    }
}

#[derive(Resource)]
struct ParticleTargets {
    paint: Handle<Mesh>,
    glow: Handle<Mesh>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<ParticleStore>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (emit_from_events, emit_turn_dust, update_and_draw).chain(),
        );
}

fn setup(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let paint = meshes.add(Brush::default().mesh());
    let glow = meshes.add(Brush::default().mesh());
    commands.spawn((
        Mesh3d(paint.clone()),
        MeshMaterial3d(style.paint.clone()),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(glow.clone()),
        MeshMaterial3d(style.glow.clone()),
        NotShadowCaster,
    ));
    commands.insert_resource(ParticleTargets { paint, glow });
}

fn hdr(col: LinearRgba, gain: f32) -> LinearRgba {
    LinearRgba::new(col.red * gain, col.green * gain, col.blue * gain, col.alpha)
}

fn emit_from_events(
    mut events: MessageReader<SimEvent>,
    session: Res<Session>,
    style: Res<Style>,
    mut store: ResMut<ParticleStore>,
) {
    let game = &session.game;
    let dust = LinearRgba::from(style.dust_color);
    let shell_col = LinearRgba::from(style.shell_color);
    let recall_col = LinearRgba::from(style.recall_color);
    let telegraph = LinearRgba::from(style.telegraph_color);
    let gold = LinearRgba::from(Color::srgb(1.0, 0.84, 0.38));

    for event in events.read() {
        match event.0 {
            Event::Fired { supercharged, .. } => {
                let muzzle = game.player.pos + game.player.aim * 0.95;
                let col = if supercharged {
                    hdr(gold, 1.6)
                } else {
                    hdr(shell_col, 1.3)
                };
                store.sparks(muzzle, if supercharged { 10 } else { 5 }, 7.0, col);
                store.puff(
                    Vec3::new(muzzle.x, 0.52, muzzle.y),
                    Vec3::new(game.player.aim.x * 2.5, 0.4, game.player.aim.y * 2.5),
                    0.24,
                    0.58,
                    0.28,
                    dust.with_alpha(0.7),
                );
            }
            Event::Ordered { pos, perfect, .. } => {
                let (count, col) = if perfect {
                    (16, hdr(gold, 1.6))
                } else {
                    (7, hdr(shell_col, 1.3))
                };
                store.sparks(pos, count, 8.0, col);
            }
            Event::Bounced { pos, speed, .. } => {
                let count = if speed > 18.0 { 7 } else { 4 };
                store.sparks(pos, count, (speed * 0.35).clamp(4.0, 9.0), hdr(gold, 1.4));
                store.puff(
                    Vec3::new(pos.x, 0.32, pos.y),
                    Vec3::Y * 0.6,
                    0.16,
                    0.42,
                    0.26,
                    dust.with_alpha(0.55),
                );
            }
            Event::Deflected { pos } => {
                store.sparks(pos, 8, 8.0, hdr(LinearRgba::WHITE, 1.6));
            }
            Event::Struck { pos, .. } => {
                store.sparks(pos, 6, 6.5, hdr(recall_col, 1.4));
            }
            Event::Destroyed { pos, .. } => {
                store.debris(pos, 10, 7.5, telegraph.mix(&dust, 0.25));
                store.sparks(pos, 8, 8.5, hdr(gold, 1.5));
                store.ring(pos, 0.35, 1.85, 0.32, hdr(recall_col, 1.3), true);
                for _ in 0..3 {
                    let ox = store.rand_signed() * 0.35;
                    let oz = store.rand_signed() * 0.35;
                    let size = 0.28 + store.rand() * 0.16;
                    store.puff(
                        Vec3::new(pos.x + ox, 0.45, pos.y + oz),
                        Vec3::new(ox * 2.2, 1.2, oz * 2.2),
                        size,
                        size * 2.2,
                        0.45,
                        dust.with_alpha(0.78),
                    );
                }
            }
            Event::Smash { pos } => {
                store.debris(pos, 8, 6.5, dust.mix(&LinearRgba::WHITE, 0.2));
                store.ring(pos, 0.35, 2.2, 0.34, dust.with_alpha(0.8), false);
            }
            Event::Blast { pos, radius } => {
                store.ring(pos, 0.5, radius * 1.15, 0.38, hdr(gold, 1.6), true);
                store.ring(pos, 0.3, radius * 0.9, 0.42, dust.with_alpha(0.85), false);
                store.sparks(pos, 18, 12.0, hdr(gold, 1.8));
                store.debris(pos, 12, 9.0, recall_col.mix(&dust, 0.35));
                for _ in 0..6 {
                    let a = store.rand() * std::f32::consts::TAU;
                    let d = 0.4 + store.rand() * 0.7;
                    let size = 0.38 + store.rand() * 0.22;
                    store.puff(
                        Vec3::new(pos.x + a.cos() * d, 0.42, pos.y + a.sin() * d),
                        Vec3::new(a.cos() * 3.0, 1.5, a.sin() * 3.0),
                        size,
                        size * 2.3,
                        0.52,
                        dust.with_alpha(0.78),
                    );
                }
            }
            Event::PropBroken { pos, kind, push } => {
                let big = kind == DecorKind::Stall;
                let spread = kind.radius();
                for _ in 0..if big { 6 } else { 3 } {
                    let off = Vec2::new(store.rand_signed(), store.rand_signed()) * spread * 0.6;
                    let drift = off + push * 1.6;
                    let size = 0.18 + store.rand() * 0.16;
                    store.puff(
                        Vec3::new(pos.x + off.x, 0.35, pos.y + off.y),
                        Vec3::new(drift.x, 0.7, drift.y),
                        size,
                        size * 2.4,
                        0.42,
                        dust.with_alpha(0.62),
                    );
                }
                if kind.material() == Material::Metal {
                    store.sparks(pos, 9, 6.0, hdr(gold, 1.6));
                }
            }
            Event::ShotBroken { pos } => {
                store.debris(pos, 2, 3.5, telegraph);
            }
            Event::Caught { .. } => {
                store.ring(game.player.pos, 0.4, 1.25, 0.24, hdr(shell_col, 1.25), true);
            }
            Event::PerfectCatch { .. } => {
                store.ring(game.player.pos, 0.45, 2.4, 0.36, hdr(gold, 1.8), true);
                store.sparks(game.player.pos, 14, 9.0, hdr(gold, 1.7));
            }
            Event::RecallStarted { count } => {
                store.ring(
                    game.player.pos,
                    0.5,
                    1.5 + count as f32 * 0.35,
                    0.3,
                    hdr(recall_col, 1.2),
                    true,
                );
            }
            Event::Dashed => {
                let back = -game.player.vel.normalize_or(game.player.aim);
                store.ring(
                    game.player.pos,
                    0.25,
                    1.2,
                    0.28,
                    dust.with_alpha(0.85),
                    false,
                );
                for i in 0..4 {
                    let spread = (i as f32 - 1.5) * 0.32;
                    let v = Vec2::from_angle(spread).rotate(back) * 3.2;
                    let size = 0.24 + store.rand() * 0.14;
                    store.puff(
                        Vec3::new(game.player.pos.x, 0.22, game.player.pos.y),
                        Vec3::new(v.x, 0.45, v.y),
                        size,
                        size * 2.2,
                        0.38,
                        dust.with_alpha(0.76),
                    );
                }
            }
            Event::PlayerHit { pos } => {
                store.ring(pos, 0.4, 2.5, 0.4, hdr(telegraph, 1.6), true);
                store.sparks(pos, 14, 8.5, hdr(telegraph, 1.6));
            }
            Event::RoomCleared => {
                store.ring(game.player.pos, 0.6, 5.5, 0.65, hdr(gold, 1.4), true);
            }
            Event::PetalRegrown { .. } => {
                let p = game.player.pos;
                let mint = LinearRgba::from(Color::srgb(0.36, 1.0, 0.72));
                store.ring(p, 0.35, 2.8, 0.52, hdr(mint, 1.7), true);
                store.ring(p, 0.25, 1.9, 0.42, hdr(gold, 1.6), true);
                for i in 0..18 {
                    let angle = i as f32 / 18.0 * std::f32::consts::TAU + store.rand() * 0.2;
                    let r = 0.45 + store.rand() * 0.65;
                    let life = 0.50 + store.rand() * 0.32;
                    let size = 0.14 + store.rand() * 0.12;
                    let col = if i % 2 == 0 {
                        hdr(mint, 1.8)
                    } else {
                        hdr(gold, 1.75)
                    };
                    let y = 0.28 + store.rand() * 0.4;
                    let vy = 3.6 + store.rand() * 2.8;
                    store.push(Particle {
                        kind: Kind::Spark,
                        pos: Vec3::new(p.x + angle.cos() * r, y, p.y + angle.sin() * r),
                        vel: Vec3::new(angle.cos() * 1.4, vy, angle.sin() * 1.4),
                        age: 0.0,
                        life,
                        size,
                        end_size: 0.02,
                        color: col,
                        additive: true,
                    });
                }
            }
            _ => {}
        }
    }
}

fn emit_turn_dust(
    time: Res<Time>,
    session: Res<Session>,
    style: Res<Style>,
    mut store: ResMut<ParticleStore>,
) {
    let dt = time.delta_secs();
    store.dust_timer = (store.dust_timer - dt).max(0.0);
    if store.dust_timer > 0.0 {
        return;
    }
    let player = &session.game.player;
    let speed = player.vel.length();
    let prev_dir = (player.pos - player.prev_pos).normalize_or_zero();
    let dir = player.vel.normalize_or_zero();
    let turning = prev_dir.length_squared() > 0.5 && prev_dir.dot(dir) < HARD_TURN_DOT;
    let hard_drift = speed > 7.5 && (turning || player.dash_left > 0.0);
    if hard_drift || (speed > 9.8 && store.rand() > 0.65) {
        let dust = LinearRgba::from(style.dust_color);
        let jx = store.rand_signed() * 0.25;
        let jz = store.rand_signed() * 0.25;
        let size = 0.20 + store.rand() * 0.14;
        store.puff(
            Vec3::new(player.pos.x + jx, 0.16, player.pos.y + jz),
            Vec3::new(-dir.x * 1.4 + jx, 0.55, -dir.y * 1.4 + jz),
            size,
            size * 2.1,
            0.34,
            dust.with_alpha(0.68),
        );
        store.dust_timer = DUST_INTERVAL;
    }
}

fn seed_motes(store: &mut ParticleStore, session: &Session, density: f32) {
    store.motes.clear();
    let count = (MAX_MOTES as f32 * density.clamp(0.0, 1.0)).round() as usize;
    let center = session.game.arena.center();
    let half = session
        .game
        .arena
        .boundary
        .iter()
        .fold(Vec2::ONE, |m, &p| m.max((p - center).abs()));
    let mut tries = 0;
    while store.motes.len() < count && tries < count * 4 {
        tries += 1;
        let x = center.x + store.rand_signed() * half.x;
        let z = center.y + store.rand_signed() * half.y;
        if point_in_polygon(Vec2::new(x, z), &session.game.arena.boundary) {
            let y = 0.8 + store.rand() * 3.8;
            let phase = store.rand() * std::f32::consts::TAU;
            let speed = 0.45 + store.rand() * 0.55;
            let size = 0.055 + store.rand() * 0.045;
            store.motes.push(Mote {
                pos: Vec3::new(x, y, z),
                phase,
                speed,
                size,
            });
        }
    }
}

#[derive(Default)]
struct ParticleBrushes {
    paint: Brush,
    glow: Brush,
    paint_empty: bool,
    glow_empty: bool,
    pending_dt: f32,
}

fn update_and_draw(
    time: Res<Time>,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    targets: Res<ParticleTargets>,
    camera: Single<&Transform, With<Camera3d>>,
    mut store: ResMut<ParticleStore>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brushes: Local<ParticleBrushes>,
) {
    let raw_dt = time.delta_secs();
    let elapsed = time.elapsed_secs();
    let density = content
        .0
        .content
        .regions
        .get(session.region)
        .map_or(0.5, |r| r.environment.motes);
    let fresh = store.last_layout != Some(session.layout);
    if fresh {
        store.last_layout = Some(session.layout);
        store.items.clear();
        seed_motes(&mut store, &session, density);
        brushes.paint_empty = false;
        brushes.glow_empty = false;
        brushes.pending_dt = 0.0;
    }
    // Cap particle mesh rebuilds at 120 Hz (matching the sim tick) so high-fps frames don't
    // re-upload vertex buffers multiple times per sim step.
    brushes.pending_dt += raw_dt;
    if !fresh && brushes.pending_dt < 1.0 / 120.0 {
        return;
    }
    let dt = brushes.pending_dt;
    brushes.pending_dt = 0.0;

    let right = camera.right().as_vec3();
    let up = camera.up().as_vec3();
    let axes = [right, up];

    let ParticleBrushes {
        paint: paint_brush,
        glow: glow_brush,
        paint_empty,
        glow_empty,
        ..
    } = &mut *brushes;
    paint_brush.clear();
    glow_brush.clear();

    let mut i = 0;
    while i < store.items.len() {
        let p = &mut store.items[i];
        p.age += dt;
        if p.age >= p.life {
            store.items.swap_remove(i);
            continue;
        }
        let t = p.age / p.life;
        let fade = (1.0 - t).max(0.0);
        let size = p.size + (p.end_size - p.size) * (1.0 - fade * fade);

        match p.kind {
            Kind::Puff => {
                p.vel *= (1.0 - 2.6 * dt).max(0.0);
                p.pos += p.vel * dt;
                let brush = if p.additive {
                    &mut *glow_brush
                } else {
                    &mut *paint_brush
                };
                // Puffs start as soft discs and hollow out into airy rings as they dissipate.
                if t < 0.45 {
                    brush.disc(
                        p.pos,
                        axes,
                        size,
                        8,
                        p.color.with_alpha(p.color.alpha * fade),
                    );
                } else {
                    let ring_t = (t - 0.45) / 0.55;
                    let thickness = size * (0.48 * (1.0 - ring_t * 0.75)).max(0.05);
                    let flat = Vec3::new(p.pos.x, p.pos.y.max(0.09), p.pos.z);
                    brush.ring(
                        flat,
                        (size - thickness).max(0.01),
                        size,
                        10,
                        p.color.with_alpha(p.color.alpha * fade * 0.85),
                    );
                }
            }
            Kind::Ring => {
                let brush = if p.additive {
                    &mut *glow_brush
                } else {
                    &mut *paint_brush
                };
                let width = (size * 0.22 * fade).max(0.04);
                brush.ring(
                    p.pos,
                    (size - width).max(0.01),
                    size,
                    20,
                    p.color.with_alpha(p.color.alpha * fade * fade),
                );
            }
            Kind::Spark => {
                p.vel.y -= 14.0 * dt;
                p.vel *= (1.0 - 1.5 * dt).max(0.0);
                p.pos += p.vel * dt;
                if p.pos.y < 0.08 {
                    p.pos.y = 0.08;
                    p.vel.y *= -0.35;
                }
                let dir = p.vel.normalize_or(Vec3::Y);
                let tail = p.pos - dir * (size * 2.8);
                let side =
                    dir.cross(camera.forward().as_vec3()).normalize_or(right) * (size * 0.42);
                let col = p.color.with_alpha(fade);
                glow_brush.quad(
                    [
                        p.pos + side,
                        tail + side * 0.2,
                        tail - side * 0.2,
                        p.pos - side,
                    ],
                    [col, col.with_alpha(0.0), col.with_alpha(0.0), col],
                );
            }
            Kind::Debris => {
                p.vel.y -= 19.0 * dt;
                p.pos += p.vel * dt;
                if p.pos.y < 0.08 {
                    p.pos.y = 0.08;
                    p.vel.y *= -0.4;
                    p.vel.x *= 0.65;
                    p.vel.z *= 0.65;
                }
                let col = p.color.with_alpha(fade);
                let spin = p.age * 11.0 + i as f32;
                let rx = right * spin.cos() + up * spin.sin();
                let ry = up * spin.cos() - right * spin.sin();
                paint_brush.disc(p.pos, [rx, ry], size, 5, col);
            }
        }
        i += 1;
    }

    // Drifting sunlit pollen/sand motes wrapped smoothly around the skater's viewport.
    let mote_col = LinearRgba::from(style.accent_color).mix(&LinearRgba::WHITE, 0.72);
    let center = session.game.player.pos;
    for mote in &mut store.motes {
        let wind = Vec3::new(0.62, 0.0, 0.45) * mote.speed;
        mote.pos += wind * dt;
        mote.pos.y += (elapsed * 0.9 + mote.phase).sin() * 0.16 * dt;
        let rel = Vec2::new(mote.pos.x - center.x, mote.pos.z - center.y);
        if rel.x > 22.0 {
            mote.pos.x -= 44.0;
        } else if rel.x < -22.0 {
            mote.pos.x += 44.0;
        }
        if rel.y > 14.0 {
            mote.pos.z -= 28.0;
        } else if rel.y < -14.0 {
            mote.pos.z += 28.0;
        }
        let twinkle = 0.35 + 0.35 * (elapsed * 1.9 + mote.phase).sin();
        glow_brush.disc(mote.pos, axes, mote.size, 5, mote_col.with_alpha(twinkle));
    }

    if !(paint_brush.is_empty() && *paint_empty)
        && let Some(mut mesh) = meshes.get_mut(&targets.paint)
    {
        *paint_empty = paint_brush.swap_into(&mut mesh);
    }
    if !(glow_brush.is_empty() && *glow_empty)
        && let Some(mut mesh) = meshes.get_mut(&targets.glow)
    {
        *glow_empty = glow_brush.swap_into(&mut mesh);
    }
}
