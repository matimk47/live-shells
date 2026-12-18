//! Tactile feedback: brief hitstop on big moments, micro screen shake and pond ripples.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::game::Event;
use sim::shell::ShellState;

use crate::session::{Session, SimEvent};
use crate::shading::{Floor, RINGS};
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
#[derive(Resource, Default)]
pub struct Shake {
    trauma: f32,
    clock: f32,
    pub offset: Vec3,
    /// 1.0 = full, 0.45 = reduced, 0.0 = off (ready for Phase 6 pause menu).
    pub scale: f32,
}

impl Shake {
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }
}

#[derive(Resource, Default)]
struct Hitstop {
    left: f32,
    active: bool,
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

pub fn plugin(app: &mut App) {
    app.insert_resource(Shake {
        scale: 1.0,
        ..default()
    })
    .init_resource::<Hitstop>()
    .init_resource::<RipplePool>()
    .add_systems(Update, (react_to_events, tick_hitstop, tick_shake, ripples));
}

fn react_to_events(
    mut events: MessageReader<SimEvent>,
    mut shake: ResMut<Shake>,
    mut hitstop: ResMut<Hitstop>,
) {
    for event in events.read() {
        match event.0 {
            Event::Fired { supercharged, .. } => {
                shake.add(if supercharged { 0.16 } else { 0.08 });
            }
            Event::Bounced { speed, .. } => {
                if speed > 16.0 {
                    shake.add(0.06);
                }
            }
            Event::PerfectCatch { .. } => {
                shake.add(0.18);
                hitstop.trigger(0.032);
            }
            Event::Smash { .. } => {
                shake.add(0.32);
                hitstop.trigger(0.04);
            }
            Event::Blast { .. } => {
                shake.add(0.45);
                hitstop.trigger(0.048);
            }
            Event::Destroyed { .. } => {
                hitstop.recent_kills += 1;
                hitstop.kill_window = MULTI_KILL_WINDOW;
                if hitstop.recent_kills >= 2 {
                    shake.add(0.35);
                    hitstop.trigger(0.045);
                } else {
                    shake.add(0.18);
                }
            }
            Event::PlayerHit { .. } => {
                shake.add(0.5);
                hitstop.trigger(0.05);
            }
            Event::Dashed => {
                shake.add(0.05);
            }
            _ => {}
        }
    }
}

fn tick_hitstop(
    real: Res<Time<Real>>,
    paused: Res<Paused>,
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
    if hitstop.left > 0.0 {
        hitstop.left = (hitstop.left - dt).max(0.0);
        virt.set_relative_speed(0.05);
        hitstop.active = true;
    } else if hitstop.active {
        virt.set_relative_speed(1.0);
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

    if let Some(mut floor) = floors.get_mut(&style.ground) {
        let uniform = &mut floor.extension.floor;
        uniform.rings = [Vec4::ZERO; RINGS];
        for (slot, ring) in uniform.rings.iter_mut().zip(&pool.rings) {
            *slot = Vec4::new(ring.pos.x, ring.pos.y, ring.age, ring.strength);
        }
        uniform.marks.w = pool.rings.len() as f32;
    }
}
