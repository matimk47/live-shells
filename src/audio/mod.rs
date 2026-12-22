//! Procedural PCM synthesis, adaptive music and playback via Bevy's `Decodable` audio path.

mod dsp;
mod music;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::audio::{
    AddAudioSource, AudioPlayer, ChannelCount, Decodable, PlaybackSettings, Sample, SampleRate,
    Source,
};
use bevy::prelude::*;
use sim::game::Event;
use sim::shell::ShellState;

use crate::GameContent;
use crate::session::{Session, SimEvent};
use crate::ui::Paused;

use dsp::{MixGains, SAMPLE_RATE, Scale, SoundEvent, SynthEngine};
pub use music::TrackId;

/// Samples per audio pull block (stereo frames). ~5.8 ms latency at 44.1 kHz.
const BLOCK_FRAMES: usize = 256;
/// Bound queued commands on headless hosts where the decoder thread never starts.
const MAX_QUEUED_EVENTS: usize = 64;
/// Half-width in metres mapped to full stereo pan width.
const PAN_HALF_WIDTH: f32 = 16.0;
/// Prevents micro-flutter if a shell rattles inside a sharp corner.
const BOUNCE_COOLDOWN_SECS: f32 = 0.03;
/// Most breaking-clutter sounds started by one frame's events.
const CRACKS_PER_FRAME: usize = 3;

/// Volume and soundtrack controls ready for the Phase 6 pause menu.
#[derive(Resource, Clone, Copy, Debug)]
pub struct AudioMix {
    pub master: f32,
    pub ambient: f32,
    pub sfx: f32,
    pub track: TrackId,
}

impl Default for AudioMix {
    fn default() -> Self {
        let d = MixGains::default();
        Self {
            master: d.master,
            ambient: d.ambient,
            sfx: d.sfx,
            track: TrackId::SunkenCourtyard,
        }
    }
}

/// Shared lock-light command queue consumed by the playback thread.
#[derive(Resource, Clone)]
struct AudioBus {
    queue: Arc<Mutex<Vec<SoundEvent>>>,
    initial_scale: Scale,
}

impl AudioBus {
    fn push(&self, event: SoundEvent) {
        if let Ok(mut queue) = self.queue.lock() {
            if queue.len() >= MAX_QUEUED_EVENTS {
                let drop_count = queue.len() - MAX_QUEUED_EVENTS + 1;
                queue.drain(..drop_count);
            }
            queue.push(event);
        }
    }
}

#[derive(Asset, Clone, TypePath)]
struct SynthStream {
    queue: Arc<Mutex<Vec<SoundEvent>>>,
    initial_scale: Scale,
}

struct SynthDecoder {
    engine: SynthEngine,
    queue: Arc<Mutex<Vec<SoundEvent>>>,
    drain: Vec<SoundEvent>,
    buf: [f32; BLOCK_FRAMES * 2],
    cursor: usize,
    channels: ChannelCount,
    sample_rate: SampleRate,
}

impl SynthDecoder {
    fn refill(&mut self) {
        if let Ok(mut queue) = self.queue.try_lock() {
            self.drain.append(&mut *queue);
        }
        for event in self.drain.drain(..) {
            self.engine.handle(event);
        }
        self.engine.render_interleaved(&mut self.buf);
        self.cursor = 0;
    }
}

impl Iterator for SynthDecoder {
    type Item = Sample;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.buf.len() {
            self.refill();
        }
        let sample = self.buf[self.cursor];
        self.cursor += 1;
        Some(sample)
    }
}

impl Source for SynthDecoder {
    #[inline]
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    #[inline]
    fn channels(&self) -> ChannelCount {
        self.channels
    }

    #[inline]
    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    #[inline]
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for SynthStream {
    type Decoder = SynthDecoder;

    fn decoder(&self) -> Self::Decoder {
        let mut decoder = SynthDecoder {
            engine: SynthEngine::new(self.initial_scale),
            queue: Arc::clone(&self.queue),
            drain: Vec::with_capacity(MAX_QUEUED_EVENTS),
            buf: [0.0; BLOCK_FRAMES * 2],
            cursor: BLOCK_FRAMES * 2,
            channels: ChannelCount::new(2).unwrap(),
            sample_rate: SampleRate::new(SAMPLE_RATE).unwrap(),
        };
        decoder.refill();
        decoder
    }
}

#[derive(Default)]
struct MixSyncState {
    last_region: Option<usize>,
    last_mix: Option<MixGains>,
    last_track: Option<TrackId>,
    last_tension: Option<f32>,
}

#[derive(Resource, Default)]
struct TensionState {
    pulse: f32,
}

pub fn plugin(app: &mut App) {
    app.add_audio_source::<SynthStream>()
        .init_resource::<AudioMix>()
        .init_resource::<TensionState>()
        .add_systems(Startup, setup)
        .add_systems(Update, (sync_scale_and_mix, forward_events));
}

fn region_scale(content: &GameContent, region: usize) -> Scale {
    content
        .0
        .content
        .regions
        .get(region)
        .map(|r| Scale::from_region(r.scale.root_hz, &r.scale.semitones))
        .unwrap_or_default()
}

fn setup(
    mut commands: Commands,
    mut clips: ResMut<Assets<SynthStream>>,
    content: Res<GameContent>,
    session: Res<Session>,
) {
    let initial_scale = region_scale(&content, session.region);
    let queue = Arc::new(Mutex::new(Vec::with_capacity(MAX_QUEUED_EVENTS)));
    let handle = clips.add(SynthStream {
        queue: Arc::clone(&queue),
        initial_scale,
    });
    commands.insert_resource(AudioBus {
        queue,
        initial_scale,
    });
    commands.spawn((AudioPlayer(handle), PlaybackSettings::ONCE));
}

fn sync_scale_and_mix(
    real: Res<Time<Real>>,
    bus: Res<AudioBus>,
    content: Res<GameContent>,
    session: Res<Session>,
    mut mix: ResMut<AudioMix>,
    paused: Res<Paused>,
    mut tension: ResMut<TensionState>,
    mut state: Local<MixSyncState>,
) {
    let dt = real.delta_secs().min(0.05);
    if !paused.0 {
        tension.pulse = (tension.pulse - dt * 0.22).max(0.0);
    }

    if state.last_region != Some(session.region) {
        let scale = region_scale(&content, session.region);
        // On the very first frame the engine is already seeded with `initial_scale`.
        if state.last_region.is_some() || scale != bus.initial_scale {
            bus.push(SoundEvent::SetScale(scale));
        }
        // Alternate tracks across regions for variety when exploring.
        mix.track = if session.region.is_multiple_of(2) {
            TrackId::SunkenCourtyard
        } else {
            TrackId::AmberDusk
        };
        state.last_region = Some(session.region);
    }
    if state.last_track != Some(mix.track) {
        bus.push(SoundEvent::SetTrack(mix.track));
        state.last_track = Some(mix.track);
    }

    let game = &session.game;
    let foes = game.world.bodies().filter(|b| b.alive() && b.foe).count() as f32;
    let shots = game.world.shots.len() as f32;
    let active_shells = game
        .shells
        .iter()
        .filter(|s| matches!(s.state, ShellState::Flying | ShellState::Recalling))
        .count() as f32;
    let target = if paused.0 {
        0.05
    } else {
        ((foes * 0.09).min(0.42)
            + (shots * 0.08).min(0.24)
            + (active_shells * 0.06).min(0.18)
            + tension.pulse)
            .clamp(0.0, 1.0)
    };
    if state
        .last_tension
        .is_none_or(|prev| (prev - target).abs() > 0.025)
    {
        bus.push(SoundEvent::SetTension(target));
        state.last_tension = Some(target);
    }

    let gains = MixGains {
        master: mix.master,
        ambient: mix.ambient,
        sfx: mix.sfx,
        duck: if paused.0 { 0.35 } else { 1.0 },
    };
    if state.last_mix != Some(gains) {
        bus.push(SoundEvent::SetMix(gains));
        state.last_mix = Some(gains);
    }
}

fn pan_for(world_x: f32, center_x: f32) -> f32 {
    ((world_x - center_x) / PAN_HALF_WIDTH).clamp(-0.85, 0.85)
}

fn forward_events(
    real: Res<Time<Real>>,
    session: Res<Session>,
    bus: Res<AudioBus>,
    mut tension: ResMut<TensionState>,
    mut events: MessageReader<SimEvent>,
    mut bounce_cooldown: Local<[f32; 8]>,
) {
    let dt = real.delta_secs();
    for left in &mut *bounce_cooldown {
        *left = (*left - dt).max(0.0);
    }

    // The courtyard is wider than the screen and lopsided with its hall, so sounds there are
    // placed from the skater rather than from the middle of the arena.
    let center_x = if session.in_hub() {
        session.game.player.pos.x
    } else {
        session.game.arena.center().x
    };
    let player_pan = pan_for(session.game.player.pos.x, center_x);
    let shell_pan = |slot: usize| {
        session
            .game
            .shells
            .get(slot)
            .map(|s| pan_for(s.pos.x, center_x))
            .unwrap_or(player_pan)
    };

    // A blast can level a whole stall's worth of clutter at once; a few cracks say it all.
    let mut cracks = 0;
    let up_close = session.game.tunables.up_close;
    let events: Vec<SimEvent> = events.read().copied().collect();
    let banked = crate::vfx::banked(&session.game, &events);
    for event in &events {
        if up_close {
            let slam = match event.0 {
                Event::Struck { pos, .. } => Some((pos, false)),
                Event::Destroyed { uid, pos, .. } => Some((pos, banked.contains(&uid))),
                Event::PerfectCatch { .. } | Event::Reloaded { perfect: true } => {
                    Some((session.game.player.pos, true))
                }
                _ => None,
            };
            if let Some((pos, heavy)) = slam {
                bus.push(SoundEvent::Slam {
                    pan: pan_for(pos.x, center_x),
                    heavy,
                });
            }
        }
        match event.0 {
            Event::Fired { .. } => tension.pulse = (tension.pulse + 0.08).min(0.45),
            Event::Struck { .. } | Event::PerfectCatch { .. } => {
                tension.pulse = (tension.pulse + 0.10).min(0.45);
            }
            Event::Destroyed { .. } | Event::Smash { .. } => {
                tension.pulse = (tension.pulse + 0.14).min(0.45);
            }
            Event::Blast { .. } | Event::PlayerHit { .. } => {
                tension.pulse = (tension.pulse + 0.24).min(0.48);
            }
            Event::RoomCleared => tension.pulse = 0.0,
            _ => {}
        }
        let sound = match event.0 {
            Event::Reloaded { perfect: true } => SoundEvent::PerfectCatch { pan: player_pan },
            Event::Reloaded { perfect: false } => SoundEvent::Settled { pan: player_pan },
            Event::Fired {
                shell,
                supercharged,
            } => SoundEvent::Fired {
                pan: shell_pan(shell),
                supercharged,
            },
            Event::Bounced { shell, pos, speed } => {
                if let Some(cd) = bounce_cooldown.get_mut(shell) {
                    if *cd > 0.0 {
                        continue;
                    }
                    *cd = BOUNCE_COOLDOWN_SECS;
                }
                SoundEvent::Bounced {
                    pan: pan_for(pos.x, center_x),
                    speed,
                }
            }
            Event::Settled { shell } => SoundEvent::Settled {
                pan: shell_pan(shell),
            },
            Event::Recovered { shell } => SoundEvent::Recovered {
                pan: shell_pan(shell),
            },
            Event::RecallStarted { count } => SoundEvent::RecallStarted {
                pan: player_pan,
                count,
            },
            Event::Caught { shell } => SoundEvent::Caught {
                pan: shell_pan(shell),
            },
            Event::PerfectCatch { shell } => SoundEvent::PerfectCatch {
                pan: shell_pan(shell),
            },
            Event::ShellHit { .. } | Event::ReflectedKill { .. } => continue,
            Event::Struck { pos, .. } => SoundEvent::Struck {
                pan: pan_for(pos.x, center_x),
            },
            Event::Destroyed { pos, .. } => SoundEvent::Destroyed {
                pan: pan_for(pos.x, center_x),
            },
            Event::Deflected { pos } => SoundEvent::Deflected {
                pan: pan_for(pos.x, center_x),
            },
            Event::Smash { pos } => SoundEvent::Smash {
                pan: pan_for(pos.x, center_x),
            },
            Event::Blast { pos, radius } => SoundEvent::Blast {
                pan: pan_for(pos.x, center_x),
                radius,
            },
            Event::WallBroken { pos } => SoundEvent::Blast {
                pan: pan_for(pos.x, center_x),
                radius: 3.5,
            },
            Event::TrapTriggered { pos } => SoundEvent::Smash {
                pan: pan_for(pos.x, center_x),
            },
            Event::Fell { pos } => SoundEvent::Fell {
                pan: pan_for(pos.x, center_x),
            },
            Event::ShotBroken { pos } => SoundEvent::ShotBroken {
                pan: pan_for(pos.x, center_x),
            },
            Event::ShotTurned { pos, converted } => SoundEvent::ShotTurned {
                pan: pan_for(pos.x, center_x),
                converted,
            },
            Event::Committed { pos, .. } => SoundEvent::Committed {
                pan: pan_for(pos.x, center_x),
            },
            Event::Attacked { pos, attack, .. } => SoundEvent::Attacked {
                pan: pan_for(pos.x, center_x),
                attack,
            },
            Event::Collected { pos, .. } => SoundEvent::Collected {
                pan: pan_for(pos.x, center_x),
            },
            Event::PlayerHit { pos } => SoundEvent::PlayerHit {
                pan: pan_for(pos.x, center_x),
            },
            Event::PetalLost { .. } => continue,
            Event::PetalRegrown { .. } => SoundEvent::Collected { pan: player_pan },
            Event::RunLost => SoundEvent::Fell { pan: player_pan },
            Event::PropBroken { pos, kind, .. } => {
                if cracks == CRACKS_PER_FRAME {
                    continue;
                }
                cracks += 1;
                SoundEvent::Broke {
                    pan: pan_for(pos.x, center_x),
                    material: kind.material(),
                }
            }
            Event::RoomCleared => SoundEvent::RoomCleared,
            Event::Dashed => SoundEvent::Dashed { pan: player_pan },
            Event::NearMiss { pos } => SoundEvent::Collected {
                pan: pan_for(pos.x, center_x),
            },
            Event::ShellSelected { .. } => SoundEvent::Bounced {
                pan: player_pan,
                speed: 6.0,
            },
        };
        bus.push(sound);
    }
}
