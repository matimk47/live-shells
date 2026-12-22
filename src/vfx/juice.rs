//! Tactile feedback: brief hitstop on big moments, micro screen shake and pond ripples.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::game::Event;
use sim::shell::ShellState;

use crate::session::{Session, SimEvent};
use crate::shading::{Film, Floor, FxMat, FxMode, RINGS, WARPS, make_fx_mat};
use crate::style::Style;
use crate::ui::Paused;

/// Seconds a ripple lasts, matching `RING_LIFE` in `ground.wesl`.
const RING_LIFE: f32 = 0.9;
/// Minimum seconds between ripples emitted by the same mover.
const RIPPLE_COOLDOWN: f32 = 0.16;
/// How quickly trauma decays back to zero.
const SHAKE_DECAY: f32 = 4.2;
/// Maximum camera displacement at full trauma, in metres.
const MAX_SHAKE_OFFSET: f32 = 0.42;
/// Multi-kill window for grouping destroys into a single stronger hitstop.
const MULTI_KILL_WINDOW: f32 = 0.08;

/// Current micro screen-shake offset read by the camera.
#[derive(Resource)]
pub struct Shake {
    trauma: f32,
    clock: f32,
    pub offset: Vec3,
    /// 1.0 = full, 0.45 = reduced, 0.0 = off (controlled from Pause menu).
    pub scale: f32,
}

impl Default for Shake {
    fn default() -> Self {
        Self {
            trauma: 0.0,
            clock: 0.0,
            offset: Vec3::ZERO,
            scale: 1.0,
        }
    }
}

impl Shake {
    /// Still, at the strength the player chose.
    pub fn scaled(scale: f32) -> Self {
        Self {
            scale,
            ..Self::default()
        }
    }

    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }
}

#[derive(Resource, Default)]
pub(crate) struct Hitstop {
    left: f32,
    pub(crate) active: bool,
    recent_kills: u32,
    kill_window: f32,
}

impl Hitstop {
    fn trigger(&mut self, secs: f32) {
        self.left = self.left.max(secs);
    }
}

#[derive(Clone, Copy)]
struct Ripple {
    pos: Vec2,
    age: f32,
    strength: f32,
}

#[derive(Resource, Default)]
struct RipplePool {
    rings: Vec<Ripple>,
    cooldowns: HashMap<u32, f32>,
    last_layout: Option<u32>,
}

impl RipplePool {
    fn push(&mut self, pos: Vec2, strength: f32) {
        if self.rings.len() == RINGS {
            self.rings.remove(0);
        }
        self.rings.push(Ripple {
            pos,
            age: 0.0,
            strength: strength.clamp(0.1, 1.0),
        });
    }
}

#[derive(Clone, Copy)]
struct WarpPulse {
    world_pos: Vec2,
    age: f32,
    life: f32,
    max_radius: f32,
    /// Positive = expanding shockwave ripple, negative = inward gravitational vortex lens.
    strength: f32,
}

#[derive(Resource, Default)]
struct WarpPool {
    pulses: Vec<WarpPulse>,
}

impl WarpPool {
    fn push(&mut self, world_pos: Vec2, life: f32, max_radius: f32, strength: f32) {
        if self.pulses.len() >= WARPS {
            self.pulses.remove(0);
        }
        self.pulses.push(WarpPulse {
            world_pos,
            age: 0.0,
            life,
            max_radius,
            strength,
        });
    }
}

#[derive(Component)]
struct ShockBurst {
    age: f32,
    life: f32,
    mat: Handle<FxMat>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Shake>()
        .init_resource::<Hitstop>()
        .init_resource::<RipplePool>()
        .init_resource::<WarpPool>()
        .add_systems(
            Update,
            (
                react_to_events,
                tick_hitstop,
                tick_shake,
                ripples,
                tick_warps,
                tick_bursts,
            ),
        );
}

/// The bodies among `events` struck by a thrown shell that had already come off a wall.
/// One on its way back does not count: that takes no aim.
pub(crate) fn banked(game: &sim::game::Game, events: &[SimEvent]) -> Vec<u32> {
    events
        .iter()
        .filter_map(|event| match event.0 {
            Event::ShellHit { shell, uid } => game
                .shells
                .get(shell)
                .is_some_and(|s| s.ricochets > 0 && s.state != ShellState::Recalling)
                .then_some(uid),
            _ => None,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn react_to_events(
    mut commands: Commands,
    mut events: MessageReader<SimEvent>,
    session: Res<Session>,
    mut shake: ResMut<Shake>,
    mut hitstop: ResMut<Hitstop>,
    mut warps: ResMut<WarpPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut fx_mats: ResMut<Assets<FxMat>>,
) {
    let mut spawn_burst = |pos: Vec2, size: f32, life: f32, color: Color, accent: Color| {
        let mat = fx_mats.add(make_fx_mat(
            color,
            accent,
            1.1,
            FxMode::ShockwaveBurst,
            0.0,
            pos.x * 0.3 + pos.y * 0.2,
            1.2,
        ));
        commands.spawn((
            ShockBurst {
                age: 0.0,
                life,
                mat: mat.clone(),
            },
            Mesh3d(meshes.add(Rectangle::new(size, size))),
            MeshMaterial3d(mat),
            Transform::from_xyz(pos.x, 0.14, pos.y)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            bevy::light::NotShadowCaster,
        ));
    };

    let up_close = session.game.tunables.up_close;
    let events: Vec<SimEvent> = events.read().copied().collect();
    let banked = banked(&session.game, &events);
    for event in &events {
        match event.0 {
            Event::Struck { pos, .. } if up_close => {
                shake.add(0.2);
                spawn_burst(
                    pos,
                    2.8,
                    0.22,
                    Color::srgb(1.0, 0.90, 0.62),
                    Color::srgb(1.0, 0.62, 0.24),
                );
            }
            Event::Fired { supercharged, .. } => {
                let gunplay = session.game.tunables.gunplay;
                shake.add(match (gunplay, supercharged) {
                    (true, _) => 0.2,
                    (false, true) => 0.16,
                    (false, false) => 0.08,
                });
                if gunplay {
                    let player = &session.game.player;
                    spawn_burst(
                        player.pos + player.aim * 1.1,
                        if supercharged { 2.6 } else { 1.8 },
                        0.14,
                        Color::srgb(1.0, 0.94, 0.72),
                        Color::srgb(1.0, 0.70, 0.28),
                    );
                }
                if supercharged {
                    warps.push(session.game.player.pos, 0.24, 0.14, 0.016);
                }
            }
            Event::Bounced { speed, .. } => {
                if speed > 16.0 {
                    shake.add(0.06);
                }
            }
            Event::PerfectCatch { .. } | Event::Reloaded { perfect: true } => {
                shake.add(0.18);
                hitstop.trigger(if up_close { 0.05 } else { 0.032 });
                warps.push(session.game.player.pos, 0.34, 0.22, 0.024);
                spawn_burst(
                    session.game.player.pos,
                    5.2,
                    0.36,
                    Color::srgb(1.0, 0.85, 0.30),
                    Color::srgb(0.28, 0.96, 0.92),
                );
            }
            Event::Smash { pos } => {
                shake.add(0.32);
                hitstop.trigger(0.04);
                warps.push(pos, 0.36, 0.24, 0.028);
                spawn_burst(
                    pos,
                    5.8,
                    0.38,
                    Color::srgb(0.88, 0.92, 1.0),
                    Color::srgb(1.0, 0.72, 0.28),
                );
            }
            Event::Blast { pos, radius } => {
                shake.add(0.45);
                hitstop.trigger(0.048);
                warps.push(pos, 0.44, 0.34, 0.044);
                spawn_burst(
                    pos,
                    radius * 2.4,
                    0.44,
                    Color::srgb(1.0, 0.56, 0.12),
                    Color::srgb(1.0, 0.92, 0.48),
                );
            }
            Event::WallBroken { pos } => {
                shake.add(0.38);
                hitstop.trigger(0.042);
                warps.push(pos, 0.38, 0.28, 0.034);
                spawn_burst(
                    pos,
                    6.5,
                    0.40,
                    Color::srgb(0.95, 0.65, 0.28),
                    Color::srgb(0.88, 0.80, 0.65),
                );
            }
            Event::TrapTriggered { pos } => {
                shake.add(0.24);
                warps.push(pos, 0.30, 0.22, 0.025);
                spawn_burst(
                    pos,
                    5.4,
                    0.34,
                    Color::srgb(1.0, 0.32, 0.18),
                    Color::srgb(1.0, 0.78, 0.22),
                );
            }
            Event::Destroyed { uid, pos, .. } => {
                hitstop.recent_kills += 1;
                hitstop.kill_window = MULTI_KILL_WINDOW;
                let bank = up_close && banked.contains(&uid);
                if bank {
                    shake.add(0.55);
                    hitstop.trigger(0.09);
                    warps.push(pos, 0.42, 0.32, 0.04);
                } else if hitstop.recent_kills >= 2 {
                    shake.add(0.35);
                    hitstop.trigger(0.045);
                    warps.push(pos, 0.34, 0.22, 0.026);
                } else if up_close {
                    shake.add(0.3);
                } else {
                    shake.add(0.18);
                }
                spawn_burst(
                    pos,
                    if bank { 7.4 } else { 4.2 },
                    if bank { 0.42 } else { 0.30 },
                    Color::srgb(1.0, 0.25, 0.38),
                    Color::srgb(1.0, 0.82, 0.36),
                );
            }
            Event::PlayerHit { pos } => {
                shake.add(0.5);
                hitstop.trigger(0.05);
                warps.push(pos, 0.45, 0.36, -0.038);
                spawn_burst(
                    pos,
                    6.4,
                    0.42,
                    Color::srgb(1.0, 0.16, 0.34),
                    Color::srgb(0.75, 0.28, 1.0),
                );
            }
            Event::RecallStarted { count } => {
                warps.push(
                    session.game.player.pos,
                    0.30,
                    0.18 + count as f32 * 0.03,
                    -0.018,
                );
            }
            Event::RoomCleared => {
                warps.push(session.game.player.pos, 0.58, 0.48, 0.032);
                spawn_burst(
                    session.game.player.pos,
                    12.0,
                    0.62,
                    Color::srgb(1.0, 0.86, 0.36),
                    Color::srgb(0.24, 0.94, 0.88),
                );
            }
            Event::PetalRegrown { .. } => {
                let p = session.game.player.pos;
                warps.push(p, 0.42, 0.28, 0.024);
                spawn_burst(
                    p,
                    6.8,
                    0.50,
                    Color::srgb(0.32, 1.0, 0.68),
                    Color::srgb(1.0, 0.90, 0.42),
                );
                spawn_burst(
                    p,
                    4.4,
                    0.38,
                    Color::srgb(1.0, 0.88, 0.38),
                    Color::srgb(0.42, 1.0, 0.82),
                );
            }
            Event::RunLost => {
                shake.add(0.85);
                hitstop.trigger(0.08);
                let p = session.game.player.pos;
                warps.push(p, 0.72, 0.65, -0.055);
                warps.push(p, 0.55, 0.42, 0.042);
                spawn_burst(
                    p,
                    11.0,
                    0.75,
                    Color::srgb(1.0, 0.14, 0.30),
                    Color::srgb(0.65, 0.22, 1.0),
                );
                spawn_burst(
                    p,
                    7.2,
                    0.52,
                    Color::srgb(1.0, 0.68, 0.28),
                    Color::srgb(1.0, 0.18, 0.36),
                );
            }
            Event::Dashed => {
                shake.add(0.05);
                warps.push(session.game.player.pos, 0.22, 0.12, 0.014);
            }
            _ => {}
        }
    }
}

fn tick_warps(
    real: Res<Time<Real>>,
    paused: Res<Paused>,
    session: Res<Session>,
    cam: Single<(&Camera, &GlobalTransform, &mut Film), With<Camera3d>>,
    mut pool: ResMut<WarpPool>,
) {
    let dt = if paused.0 {
        0.0
    } else {
        real.delta_secs().min(0.05)
    };
    pool.pulses.retain_mut(|p| {
        p.age += dt;
        p.age < p.life
    });
    let (camera, xform, mut film) = cam.into_inner();
    let Some(size) = camera.logical_viewport_size() else {
        return;
    };
    let mut slots = [Vec4::ZERO; WARPS];
    let mut count = 0usize;

    // A lens around each pulling shell, deepening as its pull does.
    for (i, shell) in session.game.shells.iter().enumerate() {
        if count >= WARPS {
            break;
        }
        let pull = session.game.field_strength(i);
        if pull > 0.0
            && let Ok(vp) =
                camera.world_to_viewport(xform, Vec3::new(shell.pos.x, 0.5, shell.pos.y))
        {
            let uv = vp / size.max(Vec2::ONE);
            if uv.x > -0.18 && uv.x < 1.18 && uv.y > -0.18 && uv.y < 1.18 {
                slots[count] = Vec4::new(uv.x, uv.y, 0.18 * pull, -0.022 * pull);
                count += 1;
            }
        }
    }

    for pulse in &pool.pulses {
        if count >= WARPS {
            break;
        }
        let Ok(vp) =
            camera.world_to_viewport(xform, Vec3::new(pulse.world_pos.x, 0.4, pulse.world_pos.y))
        else {
            continue;
        };
        let uv = vp / size.max(Vec2::ONE);
        if uv.x < -0.18 || uv.x > 1.18 || uv.y < -0.18 || uv.y > 1.18 {
            continue;
        }
        let t = (pulse.age / pulse.life).clamp(0.0, 1.0);
        let radius = pulse.max_radius * (0.25 + 0.75 * t);
        let strength = pulse.strength * (1.0 - t) * (1.0 - t);
        slots[count] = Vec4::new(uv.x, uv.y, radius, strength);
        count += 1;
    }
    film.warps = slots;
}

fn tick_bursts(
    mut commands: Commands,
    real: Res<Time<Real>>,
    paused: Res<Paused>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    mut bursts: Query<(Entity, &mut ShockBurst)>,
) {
    let dt = if paused.0 {
        0.0
    } else {
        real.delta_secs().min(0.05)
    };
    for (entity, mut burst) in &mut bursts {
        burst.age += dt;
        if burst.age >= burst.life {
            commands.entity(entity).despawn();
            continue;
        }
        if let Some(mut mat) = fx_mats.get_mut(&burst.mat) {
            mat.data.params.y = (burst.age / burst.life).clamp(0.0, 1.0);
        }
    }
}

fn tick_hitstop(
    real: Res<Time<Real>>,
    paused: Res<Paused>,
    session: Res<Session>,
    mut virt: ResMut<Time<Virtual>>,
    mut hitstop: ResMut<Hitstop>,
) {
    let dt = real.delta_secs().min(0.05);
    if hitstop.kill_window > 0.0 {
        hitstop.kill_window = (hitstop.kill_window - dt).max(0.0);
        if hitstop.kill_window == 0.0 {
            hitstop.recent_kills = 0;
        }
    }
    if paused.0 {
        return;
    }
    let base = crate::session::game_speed(&session);
    if hitstop.left > 0.0 {
        hitstop.left = (hitstop.left - dt).max(0.0);
        virt.set_relative_speed(0.05 * base);
        hitstop.active = true;
    } else if hitstop.active {
        virt.set_relative_speed(base);
        hitstop.active = false;
    }
}

fn tick_shake(real: Res<Time<Real>>, paused: Res<Paused>, mut shake: ResMut<Shake>) {
    if paused.0 {
        shake.offset = Vec3::ZERO;
        return;
    }
    let dt = real.delta_secs().min(0.05);
    shake.clock += dt * 43.0;
    shake.trauma = (shake.trauma - SHAKE_DECAY * dt).max(0.0);
    let amp = shake.trauma * shake.trauma * MAX_SHAKE_OFFSET * shake.scale;
    if amp < 1e-4 {
        shake.offset = Vec3::ZERO;
        return;
    }
    let t = shake.clock;
    // Layered non-harmonic sines read as crisp impact rumble without randomness flicker.
    let x = (t.sin() * 0.65 + (t * 2.13).cos() * 0.35) * amp;
    let z = ((t * 1.41 + 1.1).sin() * 0.65 + (t * 2.77).sin() * 0.35) * amp;
    shake.offset = Vec3::new(x, 0.0, z);
}

fn in_water(pos: Vec2, water: &[(Vec2, f32)]) -> bool {
    water
        .iter()
        .any(|&(center, radius)| pos.distance(center) <= radius * 0.96)
}

fn ripples(
    time: Res<Time>,
    session: Res<Session>,
    style: Res<Style>,
    mut pool: ResMut<RipplePool>,
    mut floors: ResMut<Assets<Floor>>,
    mut had_rings: Local<bool>,
) {
    if pool.last_layout != Some(session.layout) {
        pool.last_layout = Some(session.layout);
        pool.rings.clear();
        pool.cooldowns.clear();
    }
    let dt = time.delta_secs();
    for ring in &mut pool.rings {
        ring.age += dt;
    }
    pool.rings.retain(|ring| ring.age < RING_LIFE);
    for left in pool.cooldowns.values_mut() {
        *left = (*left - dt).max(0.0);
    }

    let water = &session.water;
    if !water.is_empty() {
        let game = &session.game;
        let mut try_spawn = |id: u32, pos: Vec2, speed: f32, strength: f32, scale: f32| {
            if speed < 1.2 || !in_water(pos, water) {
                return;
            }
            if pool.cooldowns.get(&id).copied().unwrap_or(0.0) <= 0.0 {
                pool.push(pos, strength);
                pool.cooldowns.insert(id, RIPPLE_COOLDOWN * scale);
            }
        };
        try_spawn(
            0,
            game.player.pos,
            game.player.vel.length(),
            if game.player.dash_left > 0.0 {
                0.85
            } else {
                0.55
            },
            if game.player.dash_left > 0.0 {
                0.65
            } else {
                1.0
            },
        );
        for (i, shell) in game.shells.iter().enumerate() {
            if matches!(shell.state, ShellState::Flying | ShellState::Recalling) {
                try_spawn(10 + i as u32, shell.pos, shell.vel.length(), 0.72, 0.75);
            }
        }
        for body in game.world.bodies() {
            if body.alive() && !body.floor && !body.airborne {
                try_spawn(1_000 + body.uid, body.pos, body.vel.length(), 0.5, 1.2);
            }
        }
        for (i, shot) in game.world.shots.iter().enumerate() {
            try_spawn(10_000 + i as u32, shot.pos, shot.vel.length(), 0.35, 1.0);
        }
    }

    let has_rings = !pool.rings.is_empty();
    if has_rings || *had_rings {
        if let Some(mut floor) = floors.get_mut(&style.ground) {
            let uniform = &mut floor.extension.floor;
            uniform.rings = [Vec4::ZERO; RINGS];
            for (slot, ring) in uniform.rings.iter_mut().zip(&pool.rings) {
                *slot = Vec4::new(ring.pos.x, ring.pos.y, ring.age, ring.strength);
            }
            uniform.marks.w = pool.rings.len() as f32;
        }
        *had_rings = has_rings;
    }
}
