//! Pure-Rust procedural DSP synthesizer and stereo mixer (no Bevy dependency).

use sim::game::Attack;
use std::f32::consts::TAU;

use sim::content::Material;

use super::music::{MusicEngine, TrackId};

pub const SAMPLE_RATE: u32 = 44_100;
const SR: f32 = SAMPLE_RATE as f32;
const INV_SR: f32 = 1.0 / SR;

/// Stereo canyon echo delay lengths from SPEC.md (220 ms L / 330 ms R).
const DELAY_L: usize = (SAMPLE_RATE as usize * 220) / 1000;
const DELAY_R: usize = (SAMPLE_RATE as usize * 330) / 1000;
/// Maximum simultaneous one-shot voices.
const MAX_VOICES: usize = 32;
/// Longest Karplus-Strong buffer (covers down to ~43 Hz).
const KS_MAX_LEN: usize = 1024;
/// Streak window in seconds before ascending pentatonic index resets.
const STREAK_WINDOW_SECS: f32 = 2.4;
/// Maximum streak climb across the pentatonic scale.
const MAX_STREAK_STEP: usize = 11;
/// Headroom multiplier before final `tanh()` soft limiter.
const MASTER_DRIVE: f32 = 1.15;

/// Active region's musical scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub root_hz: f32,
    pub semitones: [u8; 5],
}

impl Default for Scale {
    fn default() -> Self {
        // D major pentatonic (matches Sunlit Sandstone Canyon).
        Self {
            root_hz: 293.66,
            semitones: [0, 2, 4, 7, 9],
        }
    }
}

impl Scale {
    pub fn from_region(root_hz: f32, semitones: &[u8]) -> Self {
        let root = if root_hz.is_finite() && root_hz > 20.0 {
            root_hz
        } else {
            293.66
        };
        let mut steps = [0, 2, 4, 7, 9];
        if semitones.len() >= 5 {
            steps.copy_from_slice(&semitones[..5]);
        }
        Self {
            root_hz: root,
            semitones: steps,
        }
    }

    /// Frequency in Hz for a scale degree (`0..5`, wrapping up octaves) and octave offset.
    pub fn freq(&self, degree: usize, octave_shift: i32) -> f32 {
        let oct = (degree / 5) as i32 + octave_shift;
        let step = self.semitones[degree % 5] as f32;
        self.root_hz * 2.0_f32.powf(oct as f32 + step / 12.0)
    }
}

/// Mix gains (`0.0..=1.0`) controllable from the Pause menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixGains {
    pub master: f32,
    pub ambient: f32,
    pub sfx: f32,
    pub duck: f32,
}

impl Default for MixGains {
    fn default() -> Self {
        Self {
            master: 0.85,
            ambient: 0.72,
            sfx: 0.90,
            duck: 1.0,
        }
    }
}

/// Commands queued from the game loop into the real-time synthesizer.
#[derive(Debug, Clone, Copy)]
pub enum SoundEvent {
    SetScale(Scale),
    SetMix(MixGains),
    SetTrack(TrackId),
    SetTension(f32),
    Fired {
        pan: f32,
        supercharged: bool,
    },
    Bounced {
        pan: f32,
        /// Impact speed in m/s.
        speed: f32,
    },
    Settled {
        pan: f32,
    },
    Recovered {
        pan: f32,
    },
    RecallStarted {
        pan: f32,
        count: usize,
    },
    Caught {
        pan: f32,
    },
    PerfectCatch {
        pan: f32,
    },
    Struck {
        pan: f32,
    },
    Destroyed {
        pan: f32,
    },
    /// A low thump under another hit; `heavy` for the best of them.
    Slam {
        pan: f32,
        heavy: bool,
    },
    Deflected {
        pan: f32,
    },
    Smash {
        pan: f32,
    },
    Blast {
        pan: f32,
        radius: f32,
    },
    Fell {
        pan: f32,
    },
    ShotBroken {
        pan: f32,
    },
    /// A shot came off a surface: a glass ping when it changes sides, else a dry knock.
    ShotTurned {
        pan: f32,
        converted: bool,
    },
    /// The wooden click of an attack that has stopped tracking.
    Committed {
        pan: f32,
    },
    Attacked {
        pan: f32,
        attack: Attack,
    },
    Collected {
        pan: f32,
    },
    PlayerHit {
        pan: f32,
    },
    RoomCleared,
    Dashed {
        pan: f32,
    },
    /// A piece of clutter coming apart.
    Broke {
        pan: f32,
        material: Material,
    },
}

/// Fast deterministic xorshift32 PRNG for noise generation and pitch humanization.
#[derive(Debug, Clone, Copy)]
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform in `[-1.0, 1.0]`.
    fn noise(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Multiplicative pitch jitter in `[1.0 - amount, 1.0 + amount]`.
    fn humanize(&mut self, amount: f32) -> f32 {
        1.0 + self.noise() * amount
    }
}

/// One-pole low-pass filter for warm tonal damping.
#[derive(Debug, Clone, Copy, Default)]
struct OnePoleLp {
    y: f32,
    coeff: f32,
}

impl OnePoleLp {
    fn new(cutoff_hz: f32) -> Self {
        let mut f = Self::default();
        f.set_cutoff(cutoff_hz);
        f
    }

    fn set_cutoff(&mut self, cutoff_hz: f32) {
        let fc = cutoff_hz.clamp(20.0, SR * 0.45);
        self.coeff = (1.0 - (-TAU * fc * INV_SR).exp()).clamp(0.0, 1.0);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.y += self.coeff * (x - self.y);
        self.y
    }
}

/// State-variable band-pass filter (Chamberlin topology, stable up to ~0.25 * SR).
#[derive(Debug, Clone, Copy, Default)]
struct BandPass {
    low: f32,
    band: f32,
    f: f32,
    q: f32,
}

impl BandPass {
    fn new(freq_hz: f32, q: f32) -> Self {
        let mut bp = Self::default();
        bp.set(freq_hz, q);
        bp
    }

    fn set(&mut self, freq_hz: f32, q: f32) {
        let fc = freq_hz.clamp(35.0, SR * 0.22);
        self.f = (2.0 * (std::f32::consts::PI * fc * INV_SR).sin()).clamp(0.001, 0.9);
        self.q = q.clamp(0.08, 1.2);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let high = x - self.low - self.q * self.band;
        self.band += self.f * high;
        self.low += self.f * self.band;
        self.band
    }
}

/// Equal-power stereo panning from `pan` in `[-1.0, 1.0]`.
#[inline]
pub fn equal_power_pan(pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

#[inline]
fn triangle(phase: f32) -> f32 {
    let p = phase.fract();
    if p < 0.5 {
        p * 4.0 - 1.0
    } else {
        3.0 - p * 4.0
    }
}

/// Stereo ping-pong canyon echo (`220 ms` L / `330 ms` R) with warm low-pass feedback.
struct StereoDelay {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    idx_l: usize,
    idx_r: usize,
    lp_l: OnePoleLp,
    lp_r: OnePoleLp,
}

impl StereoDelay {
    fn new() -> Self {
        Self {
            buf_l: vec![0.0; DELAY_L],
            buf_r: vec![0.0; DELAY_R],
            idx_l: 0,
            idx_r: 0,
            lp_l: OnePoleLp::new(2_300.0),
            lp_r: OnePoleLp::new(1_950.0),
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let out_l = self.buf_l[self.idx_l];
        let out_r = self.buf_r[self.idx_r];
        let damp_l = self.lp_l.process(out_l);
        let damp_r = self.lp_r.process(out_r);
        self.buf_l[self.idx_l] = in_l + damp_l * 0.22 + damp_r * 0.16;
        self.buf_r[self.idx_r] = in_r + damp_r * 0.24 + damp_l * 0.16;
        self.idx_l = (self.idx_l + 1) % DELAY_L;
        self.idx_r = (self.idx_r + 1) % DELAY_R;
        (out_l, out_r)
    }
}

enum VoiceKind {
    /// Low sine pitch drop (180 -> 55 Hz) + 15 ms band-passed click.
    Fire {
        phase: f32,
        harmonic_phase: f32,
        freq_start: f32,
        freq_end: f32,
        bp: BandPass,
        supercharged: bool,
    },
    /// Karplus-Strong plucked string / marimba burst for wall bounces.
    Karplus {
        buf: Box<[f32]>,
        pos: usize,
        prev: f32,
        decay: f32,
    },
    /// 2-operator FM bell snapped to the active pentatonic scale.
    FmBell {
        carrier_phase: f32,
        mod_phase: f32,
        carrier_hz: f32,
        mod_hz: f32,
        mod_index: f32,
        mod_decay: f32,
    },
    /// Layered low-pass noise crunch + resonant body tone.
    Impact {
        body_phase: f32,
        body_start: f32,
        body_end: f32,
        body_gain: f32,
        noise_gain: f32,
        lp: OnePoleLp,
        shimmer_phase: f32,
        shimmer_hz: f32,
        shimmer_gain: f32,
    },
    /// Warm band-passed sweeping resonant swell pitched to returning shell count.
    RecallHum {
        phase: f32,
        freq_start: f32,
        freq_end: f32,
        bp: BandPass,
    },
    /// Filtered air whoosh for dash / falling into a chasm.
    Whoosh {
        bp: BandPass,
        freq_start: f32,
        freq_end: f32,
    },
    /// Soothing multi-note pentatonic chord on clearing completion.
    Chord {
        phases: [f32; 4],
        freqs: [f32; 4],
        lp: OnePoleLp,
    },
}

/// A knock: a falling tone under a little filtered noise.
fn tap(from: f32, to: f32, noise: f32, cutoff: f32) -> VoiceKind {
    VoiceKind::Impact {
        body_phase: 0.0,
        body_start: from,
        body_end: to,
        body_gain: 0.8,
        noise_gain: noise,
        lp: OnePoleLp::new(cutoff),
        shimmer_phase: 0.0,
        shimmer_hz: 0.0,
        shimmer_gain: 0.0,
    }
}

fn bell(carrier_hz: f32, mod_hz: f32, mod_index: f32, mod_decay: f32) -> VoiceKind {
    VoiceKind::FmBell {
        carrier_phase: 0.0,
        mod_phase: 0.0,
        carrier_hz,
        mod_hz,
        mod_index,
        mod_decay,
    }
}

fn whoosh(freq_start: f32, freq_end: f32) -> VoiceKind {
    VoiceKind::Whoosh {
        bp: BandPass::new(freq_start, 0.38),
        freq_start,
        freq_end,
    }
}

fn swell(freq_start: f32, freq_end: f32) -> VoiceKind {
    VoiceKind::RecallHum {
        phase: 0.0,
        freq_start,
        freq_end,
        bp: BandPass::new(freq_start * 2.0, 0.34),
    }
}

struct Voice {
    kind: VoiceKind,
    age: f32,
    duration: f32,
    attack: f32,
    release_exp: f32,
    gain: f32,
    pan_l: f32,
    pan_r: f32,
    delay_send: f32,
    spawn_order: u64,
}

impl Voice {
    #[inline]
    fn is_done(&self) -> bool {
        self.age >= self.duration
    }

    #[inline]
    fn next_frame(&mut self, rng: &mut Rng) -> (f32, f32, f32) {
        let t = self.age;
        let progress = (t / self.duration).clamp(0.0, 1.0);
        let env = if t < self.attack && self.attack > 0.0 {
            t / self.attack
        } else {
            (-self.release_exp * (t - self.attack).max(0.0)).exp()
        };
        // Smooth tail fade in the final 10 ms so nothing clicks when retired.
        let tail = ((self.duration - t) / 0.010).clamp(0.0, 1.0);
        let amp = self.gain * env * tail;

        let mono = match &mut self.kind {
            VoiceKind::Fire {
                phase,
                harmonic_phase,
                freq_start,
                freq_end,
                bp,
                supercharged,
            } => {
                let sweep = (-t * 28.0).exp();
                let freq = *freq_end + (*freq_start - *freq_end) * sweep;
                *phase = (*phase + freq * INV_SR).fract();
                let mut s = (*phase * TAU).sin() * 0.85;
                if *supercharged {
                    *harmonic_phase = (*harmonic_phase + freq * 2.5 * INV_SR).fract();
                    s += (*harmonic_phase * TAU).sin() * 0.28 * (-t * 12.0).exp();
                }
                if t < 0.015 {
                    let click_env = (1.0 - t / 0.015) * (1.0 - t / 0.015);
                    s += bp.process(rng.noise()) * 1.45 * click_env;
                }
                s
            }
            VoiceKind::Karplus {
                buf,
                pos,
                prev,
                decay,
            } => {
                let cur = buf[*pos];
                let avg = 0.5 * (cur + *prev) * *decay;
                *prev = cur;
                buf[*pos] = avg;
                *pos = (*pos + 1) % buf.len();
                cur
            }
            VoiceKind::FmBell {
                carrier_phase,
                mod_phase,
                carrier_hz,
                mod_hz,
                mod_index,
                mod_decay,
            } => {
                let index = *mod_index * (-*mod_decay * t).exp();
                *mod_phase = (*mod_phase + *mod_hz * INV_SR).fract();
                *carrier_phase = (*carrier_phase + *carrier_hz * INV_SR).fract();
                (*carrier_phase * TAU + index * (*mod_phase * TAU).sin()).sin()
            }
            VoiceKind::Impact {
                body_phase,
                body_start,
                body_end,
                body_gain,
                noise_gain,
                lp,
                shimmer_phase,
                shimmer_hz,
                shimmer_gain,
            } => {
                let freq = *body_end + (*body_start - *body_end) * (-t * 16.0).exp();
                *body_phase = (*body_phase + freq * INV_SR).fract();
                let body = (*body_phase * TAU).sin() * *body_gain;
                let crunch = lp.process(rng.noise()) * *noise_gain * (-t * 11.0).exp();
                let shimmer = if *shimmer_gain > 0.0 {
                    *shimmer_phase = (*shimmer_phase + *shimmer_hz * INV_SR).fract();
                    (*shimmer_phase * TAU).sin() * *shimmer_gain * (-t * 6.5).exp()
                } else {
                    0.0
                };
                body + crunch + shimmer
            }
            VoiceKind::RecallHum {
                phase,
                freq_start,
                freq_end,
                bp,
            } => {
                let freq = *freq_start + (*freq_end - *freq_start) * progress;
                *phase = (*phase + freq * INV_SR).fract();
                bp.set((freq * 2.2).min(2_600.0), 0.34);
                let saw = triangle(*phase) * 0.6 + (*phase * TAU).sin() * 0.4;
                let swell = (progress * std::f32::consts::PI).sin();
                (bp.process(saw) * 0.72 + saw * 0.28) * swell
            }
            VoiceKind::Whoosh {
                bp,
                freq_start,
                freq_end,
            } => {
                let freq = *freq_start + (*freq_end - *freq_start) * progress;
                bp.set(freq, 0.38);
                let swell = (progress * std::f32::consts::PI).sin();
                bp.process(rng.noise()) * swell * 1.35
            }
            VoiceKind::Chord { phases, freqs, lp } => {
                let mut sum = 0.0;
                for i in 0..4 {
                    phases[i] = (phases[i] + freqs[i] * INV_SR).fract();
                    let p = phases[i];
                    sum += ((p * TAU).sin() * 0.65 + triangle(p) * 0.35) * 0.25;
                }
                let swell = (progress * std::f32::consts::PI).sin().sqrt();
                lp.process(sum) * swell
            }
        };

        self.age += INV_SR;
        let out = mono * amp;
        (out * self.pan_l, out * self.pan_r, out * self.delay_send)
    }
}

/// Complete real-time procedural audio engine.
pub struct SynthEngine {
    scale: Scale,
    gains: MixGains,
    smooth_master: f32,
    smooth_ambient: f32,
    smooth_sfx: f32,
    rng: Rng,
    streak: usize,
    streak_left: f32,
    next_order: u64,
    voices: Vec<Voice>,
    music: MusicEngine,
    delay: StereoDelay,
}

impl Default for SynthEngine {
    fn default() -> Self {
        Self::new(Scale::default())
    }
}

impl SynthEngine {
    pub fn new(scale: Scale) -> Self {
        let gains = MixGains::default();
        Self {
            scale,
            gains,
            smooth_master: gains.master,
            smooth_ambient: gains.ambient,
            smooth_sfx: gains.sfx,
            rng: Rng::new(0x5A17_C0DE),
            streak: 0,
            streak_left: 0.0,
            next_order: 0,
            voices: Vec::with_capacity(MAX_VOICES),
            music: MusicEngine::new(TrackId::SunkenCourtyard),
            delay: StereoDelay::new(),
        }
    }

    /// Advance the streak timer by `dt` seconds.
    fn tick_streak(&mut self, dt: f32) {
        if self.streak_left > 0.0 {
            self.streak_left = (self.streak_left - dt).max(0.0);
            if self.streak_left == 0.0 {
                self.streak = 0;
            }
        }
    }

    /// Pick the current ascending pentatonic degree and advance the streak.
    fn take_streak_note(&mut self, octave_shift: i32) -> f32 {
        let freq = self.scale.freq(self.streak, octave_shift);
        self.streak = (self.streak + 1).min(MAX_STREAK_STEP);
        self.streak_left = STREAK_WINDOW_SECS;
        freq
    }

    fn spawn(&mut self, mut voice: Voice) {
        self.next_order += 1;
        voice.spawn_order = self.next_order;
        if self.voices.len() >= MAX_VOICES {
            // Steal the oldest active voice to stay bounded.
            if let Some((idx, _)) = self
                .voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| v.spawn_order)
            {
                self.voices.swap_remove(idx);
            }
        }
        self.voices.push(voice);
    }

    fn make_karplus(&mut self, freq_hz: f32, decay: f32, brighten_hz: f32) -> VoiceKind {
        let len = (SR / freq_hz.max(45.0)).round() as usize;
        let len = len.clamp(24, KS_MAX_LEN);
        let mut buf = vec![0.0; len].into_boxed_slice();
        let mut lp = OnePoleLp::new(brighten_hz);
        let mut mean = 0.0;
        for sample in &mut buf {
            let v = lp.process(self.rng.noise());
            *sample = v;
            mean += v;
        }
        mean /= len as f32;
        for sample in &mut buf {
            *sample -= mean;
        }
        let prev = buf[len - 1];
        VoiceKind::Karplus {
            buf,
            pos: 0,
            prev,
            decay,
        }
    }

    /// One short voice, placed left to right.
    fn cue(&mut self, kind: VoiceKind, pan: f32, duration: f32, release_exp: f32, gain: f32) {
        let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
        self.spawn(Voice {
            kind,
            age: 0.0,
            duration,
            attack: 0.002,
            release_exp,
            gain,
            pan_l,
            pan_r,
            delay_send: 0.2,
            spawn_order: 0,
        });
    }

    pub fn handle(&mut self, event: SoundEvent) {
        match event {
            SoundEvent::SetScale(scale) => {
                self.scale = scale;
                // Transpose music gently relative to D (293.66 Hz) so region shifts feel natural.
                let semis = 12.0 * (scale.root_hz / 293.66).log2();
                self.music.set_transpose(semis.clamp(-5.0, 5.0));
            }
            SoundEvent::SetTrack(track) => {
                self.music.set_track(track);
            }
            SoundEvent::SetTension(tension) => {
                self.music.set_tension(tension);
            }
            SoundEvent::SetMix(gains) => {
                self.gains = MixGains {
                    master: gains.master.clamp(0.0, 1.0),
                    ambient: gains.ambient.clamp(0.0, 1.0),
                    sfx: gains.sfx.clamp(0.0, 1.0),
                    duck: gains.duck.clamp(0.0, 1.0),
                };
            }
            SoundEvent::Fired { pan, supercharged } => {
                let jitter = self.rng.humanize(0.035);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.72);
                self.spawn(Voice {
                    kind: VoiceKind::Fire {
                        phase: 0.0,
                        harmonic_phase: 0.0,
                        freq_start: (if supercharged { 225.0 } else { 180.0 }) * jitter,
                        freq_end: 55.0 * jitter,
                        bp: BandPass::new(if supercharged { 2_100.0 } else { 1_350.0 }, 0.45),
                        supercharged,
                    },
                    age: 0.0,
                    duration: if supercharged { 0.24 } else { 0.17 },
                    attack: 0.002,
                    release_exp: if supercharged { 14.0 } else { 20.0 },
                    gain: if supercharged { 0.44 } else { 0.36 },
                    pan_l,
                    pan_r,
                    delay_send: if supercharged { 0.32 } else { 0.16 },
                    spawn_order: 0,
                });
            }
            SoundEvent::Bounced { pan, speed } => {
                let strength = ((speed - 4.0) / 26.0).clamp(0.18, 1.0);
                let degree = (self.rng.next_u32() as usize) % 5;
                let freq = self.scale.freq(degree, 0) * self.rng.humanize(0.025);
                let kind =
                    self.make_karplus(freq, 0.986 + strength * 0.007, 1_800.0 + strength * 2_400.0);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                self.spawn(Voice {
                    kind,
                    age: 0.0,
                    duration: 0.42,
                    attack: 0.002,
                    release_exp: 8.5,
                    gain: 0.16 + strength * 0.30,
                    pan_l,
                    pan_r,
                    delay_send: 0.34,
                    spawn_order: 0,
                });
            }
            SoundEvent::Settled { pan } => {
                let freq = self.scale.freq(0, -1) * self.rng.humanize(0.04);
                let kind = self.make_karplus(freq, 0.972, 780.0);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.8);
                self.spawn(Voice {
                    kind,
                    age: 0.0,
                    duration: 0.18,
                    attack: 0.003,
                    release_exp: 16.0,
                    gain: 0.16,
                    pan_l,
                    pan_r,
                    delay_send: 0.14,
                    spawn_order: 0,
                });
            }
            SoundEvent::Recovered { pan } => {
                let freq = self.scale.freq(2, 0) * self.rng.humanize(0.02);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.65);
                self.spawn(Voice {
                    kind: VoiceKind::FmBell {
                        carrier_phase: 0.0,
                        mod_phase: 0.0,
                        carrier_hz: freq,
                        mod_hz: freq * 2.0,
                        mod_index: 1.4,
                        mod_decay: 9.0,
                    },
                    age: 0.0,
                    duration: 0.28,
                    attack: 0.004,
                    release_exp: 10.0,
                    gain: 0.14,
                    pan_l,
                    pan_r,
                    delay_send: 0.22,
                    spawn_order: 0,
                });
            }
            SoundEvent::RecallStarted { pan, count } => {
                let boost = count.clamp(1, 4) as f32;
                let base = self.scale.freq(0, -1) * (1.0 + (boost - 1.0) * 0.12);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.45);
                self.spawn(Voice {
                    kind: VoiceKind::RecallHum {
                        phase: 0.0,
                        freq_start: base * 0.82,
                        freq_end: base * 1.42,
                        bp: BandPass::new(base * 2.0, 0.34),
                    },
                    age: 0.0,
                    duration: 0.36 + boost * 0.04,
                    attack: 0.035,
                    release_exp: 2.2,
                    gain: 0.22 + boost * 0.04,
                    pan_l,
                    pan_r,
                    delay_send: 0.38,
                    spawn_order: 0,
                });
            }
            SoundEvent::Caught { pan } => {
                let freq = self.scale.freq(0, 0) * self.rng.humanize(0.02);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.6);
                self.spawn(Voice {
                    kind: VoiceKind::FmBell {
                        carrier_phase: 0.0,
                        mod_phase: 0.0,
                        carrier_hz: freq,
                        mod_hz: freq * 2.0,
                        mod_index: 1.6,
                        mod_decay: 8.5,
                    },
                    age: 0.0,
                    duration: 0.32,
                    attack: 0.003,
                    release_exp: 8.5,
                    gain: 0.22,
                    pan_l,
                    pan_r,
                    delay_send: 0.26,
                    spawn_order: 0,
                });
            }
            SoundEvent::PerfectCatch { pan } => {
                let f1 = self.take_streak_note(0);
                let f2 = f1 * 1.5;
                let (pan_l, pan_r) = equal_power_pan(pan * 0.55);
                for (freq, delay_gain, amp, mod_ratio) in
                    [(f1, 0.42, 0.29, 2.0), (f2, 0.48, 0.20, 2.76)]
                {
                    self.spawn(Voice {
                        kind: VoiceKind::FmBell {
                            carrier_phase: 0.0,
                            mod_phase: 0.0,
                            carrier_hz: freq,
                            mod_hz: freq * mod_ratio,
                            mod_index: 3.1,
                            mod_decay: 6.2,
                        },
                        age: 0.0,
                        duration: 0.92,
                        attack: 0.002,
                        release_exp: 4.1,
                        gain: amp,
                        pan_l,
                        pan_r,
                        delay_send: delay_gain,
                        spawn_order: 0,
                    });
                }
            }
            SoundEvent::Struck { pan } => {
                let freq = self.take_streak_note(0) * self.rng.humanize(0.02);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                self.spawn(Voice {
                    kind: VoiceKind::FmBell {
                        carrier_phase: 0.0,
                        mod_phase: 0.0,
                        carrier_hz: freq,
                        mod_hz: freq * 2.756,
                        mod_index: 2.8,
                        mod_decay: 7.4,
                    },
                    age: 0.0,
                    duration: 0.55,
                    attack: 0.002,
                    release_exp: 6.4,
                    gain: 0.24,
                    pan_l,
                    pan_r,
                    delay_send: 0.34,
                    spawn_order: 0,
                });
            }
            SoundEvent::Destroyed { pan } => {
                let freq = self.take_streak_note(0) * self.rng.humanize(0.02);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                // Resonant shatter bell + soft crunch body.
                self.spawn(Voice {
                    kind: VoiceKind::FmBell {
                        carrier_phase: 0.0,
                        mod_phase: 0.0,
                        carrier_hz: freq,
                        mod_hz: freq * 2.756,
                        mod_index: 3.4,
                        mod_decay: 5.5,
                    },
                    age: 0.0,
                    duration: 0.78,
                    attack: 0.002,
                    release_exp: 4.8,
                    gain: 0.27,
                    pan_l,
                    pan_r,
                    delay_send: 0.42,
                    spawn_order: 0,
                });
                let body_start = 145.0 * self.rng.humanize(0.04);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start,
                        body_end: 52.0,
                        body_gain: 0.55,
                        noise_gain: 0.72,
                        lp: OnePoleLp::new(1_650.0),
                        shimmer_phase: 0.0,
                        shimmer_hz: freq * 2.0,
                        shimmer_gain: 0.22,
                    },
                    age: 0.0,
                    duration: 0.34,
                    attack: 0.003,
                    release_exp: 9.0,
                    gain: 0.28,
                    pan_l,
                    pan_r,
                    delay_send: 0.24,
                    spawn_order: 0,
                });
            }
            SoundEvent::Slam { pan, heavy } => {
                let body_start = if heavy { 118.0 } else { 104.0 } * self.rng.humanize(0.04);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.6);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start,
                        body_end: if heavy { 32.0 } else { 40.0 },
                        body_gain: 0.95,
                        noise_gain: 0.4,
                        lp: OnePoleLp::new(if heavy { 900.0 } else { 700.0 }),
                        shimmer_phase: 0.0,
                        shimmer_hz: 0.0,
                        shimmer_gain: 0.0,
                    },
                    age: 0.0,
                    duration: if heavy { 0.55 } else { 0.32 },
                    attack: 0.002,
                    release_exp: if heavy { 5.5 } else { 7.5 },
                    gain: if heavy { 0.46 } else { 0.32 },
                    pan_l,
                    pan_r,
                    delay_send: if heavy { 0.3 } else { 0.12 },
                    spawn_order: 0,
                });
            }
            SoundEvent::Deflected { pan } => {
                let freq = self.scale.freq(4, 1) * self.rng.humanize(0.045);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                self.spawn(Voice {
                    kind: VoiceKind::FmBell {
                        carrier_phase: 0.0,
                        mod_phase: 0.0,
                        carrier_hz: freq,
                        mod_hz: freq * 3.17,
                        mod_index: 2.3,
                        mod_decay: 15.0,
                    },
                    age: 0.0,
                    duration: 0.16,
                    attack: 0.001,
                    release_exp: 22.0,
                    gain: 0.16,
                    pan_l,
                    pan_r,
                    delay_send: 0.20,
                    spawn_order: 0,
                });
            }
            SoundEvent::Smash { pan } => {
                let jitter = self.rng.humanize(0.05);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start: 130.0 * jitter,
                        body_end: 38.0 * jitter,
                        body_gain: 0.88,
                        noise_gain: 0.92,
                        lp: OnePoleLp::new(980.0),
                        shimmer_phase: 0.0,
                        shimmer_hz: 0.0,
                        shimmer_gain: 0.0,
                    },
                    age: 0.0,
                    duration: 0.42,
                    attack: 0.003,
                    release_exp: 7.2,
                    gain: 0.42,
                    pan_l,
                    pan_r,
                    delay_send: 0.28,
                    spawn_order: 0,
                });
            }
            SoundEvent::Blast { pan, radius } => {
                let size = (radius / 5.0).clamp(0.7, 1.45);
                let jitter = self.rng.humanize(0.04);
                let freq = self.scale.freq(3, 1);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.8);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start: 118.0 * jitter,
                        body_end: 32.0 * jitter,
                        body_gain: 0.92,
                        noise_gain: 1.05,
                        lp: OnePoleLp::new(1_350.0),
                        shimmer_phase: 0.0,
                        shimmer_hz: freq,
                        shimmer_gain: 0.28,
                    },
                    age: 0.0,
                    duration: 0.65 * size,
                    attack: 0.003,
                    release_exp: 4.8,
                    gain: 0.46,
                    pan_l,
                    pan_r,
                    delay_send: 0.42,
                    spawn_order: 0,
                });
            }
            SoundEvent::Fell { pan } => {
                let (pan_l, pan_r) = equal_power_pan(pan * 0.8);
                self.spawn(Voice {
                    kind: VoiceKind::Whoosh {
                        bp: BandPass::new(900.0, 0.42),
                        freq_start: 920.0,
                        freq_end: 180.0,
                    },
                    age: 0.0,
                    duration: 0.46,
                    attack: 0.02,
                    release_exp: 3.4,
                    gain: 0.26,
                    pan_l,
                    pan_r,
                    delay_send: 0.36,
                    spawn_order: 0,
                });
            }
            SoundEvent::ShotBroken { pan } => {
                let jitter = self.rng.humanize(0.05);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start: 420.0 * jitter,
                        body_end: 160.0,
                        body_gain: 0.35,
                        noise_gain: 0.65,
                        lp: OnePoleLp::new(2_800.0),
                        shimmer_phase: 0.0,
                        shimmer_hz: 0.0,
                        shimmer_gain: 0.0,
                    },
                    age: 0.0,
                    duration: 0.14,
                    attack: 0.002,
                    release_exp: 18.0,
                    gain: 0.18,
                    pan_l,
                    pan_r,
                    delay_send: 0.22,
                    spawn_order: 0,
                });
            }
            SoundEvent::ShotTurned {
                pan,
                converted: true,
            } => self.cue(bell(2_350.0, 3_320.0, 1.1, 10.0), pan, 0.45, 9.0, 0.15),
            SoundEvent::ShotTurned { pan, .. } => {
                self.cue(tap(380.0, 290.0, 0.2, 1_600.0), pan, 0.09, 34.0, 0.22);
            }
            SoundEvent::Committed { pan } => {
                self.cue(tap(980.0, 760.0, 0.18, 3_800.0), pan, 0.06, 60.0, 0.2);
            }
            SoundEvent::Attacked { pan, attack } => {
                let jitter = self.rng.humanize(0.04);
                let (kind, duration, release, gain) = match attack {
                    Attack::Darts => (whoosh(2_400.0 * jitter, 900.0), 0.14, 6.0, 0.2),
                    Attack::Chimes => (bell(880.0 * jitter, 1_230.0, 2.0, 7.0), 0.5, 8.0, 0.14),
                    Attack::Beam => (swell(150.0 * jitter, 430.0), 0.5, 3.0, 0.16),
                    Attack::Rush => (whoosh(280.0, 1_700.0 * jitter), 0.45, 2.0, 0.24),
                    Attack::Stones => (tap(150.0 * jitter, 58.0, 0.7, 900.0), 0.22, 14.0, 0.28),
                    Attack::Bank => (bell(440.0 * jitter, 880.0, 4.0, 18.0), 0.3, 12.0, 0.18),
                    Attack::Toss => (tap(270.0 * jitter, 130.0, 0.25, 1_200.0), 0.12, 24.0, 0.22),
                };
                self.cue(kind, pan, duration, release, gain);
            }
            SoundEvent::Collected { pan } => {
                let f1 = self.scale.freq(2, 1);
                let f2 = self.scale.freq(4, 1);
                let (pan_l, pan_r) = equal_power_pan(pan * 0.65);
                for (freq, amp) in [(f1, 0.20), (f2, 0.15)] {
                    self.spawn(Voice {
                        kind: VoiceKind::FmBell {
                            carrier_phase: 0.0,
                            mod_phase: 0.0,
                            carrier_hz: freq,
                            mod_hz: freq * 2.0,
                            mod_index: 1.8,
                            mod_decay: 7.0,
                        },
                        age: 0.0,
                        duration: 0.62,
                        attack: 0.003,
                        release_exp: 5.5,
                        gain: amp,
                        pan_l,
                        pan_r,
                        delay_send: 0.44,
                        spawn_order: 0,
                    });
                }
            }
            SoundEvent::PlayerHit { pan } => {
                let (pan_l, pan_r) = equal_power_pan(pan * 0.4);
                self.spawn(Voice {
                    kind: VoiceKind::Impact {
                        body_phase: 0.0,
                        body_start: 160.0,
                        body_end: 42.0,
                        body_gain: 0.85,
                        noise_gain: 0.48,
                        lp: OnePoleLp::new(720.0),
                        shimmer_phase: 0.0,
                        shimmer_hz: self.scale.freq(0, 0),
                        shimmer_gain: 0.18,
                    },
                    age: 0.0,
                    duration: 0.56,
                    attack: 0.005,
                    release_exp: 4.5,
                    gain: 0.42,
                    pan_l,
                    pan_r,
                    delay_send: 0.36,
                    spawn_order: 0,
                });
            }
            SoundEvent::RoomCleared => {
                let freqs = [
                    self.scale.freq(0, -1),
                    self.scale.freq(0, 0),
                    self.scale.freq(2, 0),
                    self.scale.freq(3, 0),
                ];
                let (pan_l, pan_r) = equal_power_pan(0.0);
                self.spawn(Voice {
                    kind: VoiceKind::Chord {
                        phases: [0.0; 4],
                        freqs,
                        lp: OnePoleLp::new(1_600.0),
                    },
                    age: 0.0,
                    duration: 2.8,
                    attack: 0.14,
                    release_exp: 0.9,
                    gain: 0.52,
                    pan_l,
                    pan_r,
                    delay_send: 0.52,
                    spawn_order: 0,
                });
            }
            SoundEvent::Dashed { pan } => {
                let (pan_l, pan_r) = equal_power_pan(pan * 0.65);
                self.spawn(Voice {
                    kind: VoiceKind::Whoosh {
                        bp: BandPass::new(520.0, 0.46),
                        freq_start: 420.0,
                        freq_end: 1_180.0,
                    },
                    age: 0.0,
                    duration: 0.19,
                    attack: 0.012,
                    release_exp: 9.0,
                    gain: 0.24,
                    pan_l,
                    pan_r,
                    delay_send: 0.18,
                    spawn_order: 0,
                });
            }
            SoundEvent::Broke { pan, material } => self.spawn_break(pan, material),
        }
    }

    /// A dry crack or thud, voiced by what the thing was made of, well under the combat cues.
    fn spawn_break(&mut self, pan: f32, material: Material) {
        let jitter = self.rng.humanize(0.12);
        let (pan_l, pan_r) = equal_power_pan(pan * 0.85);
        // Body pitch, body weight, grit, grit brightness, ring pitch, ring level, length.
        let (body, weight, grit, bright, ring, chime, duration) = match material {
            Material::Clay => (260.0, 0.22, 0.95, 3_800.0, 1_480.0, 0.20, 0.20),
            Material::Wood => (170.0, 0.70, 0.80, 1_500.0, 410.0, 0.10, 0.22),
            Material::Cloth => (105.0, 0.55, 0.70, 620.0, 0.0, 0.0, 0.24),
            Material::Stone => (125.0, 0.60, 1.00, 2_100.0, 0.0, 0.0, 0.28),
            Material::Metal => (190.0, 0.30, 0.45, 3_200.0, 720.0, 0.55, 0.46),
        };
        self.spawn(Voice {
            kind: VoiceKind::Impact {
                body_phase: 0.0,
                body_start: body * jitter,
                body_end: body * 0.45 * jitter,
                body_gain: weight,
                noise_gain: grit,
                lp: OnePoleLp::new(bright),
                shimmer_phase: 0.0,
                shimmer_hz: ring * jitter,
                shimmer_gain: chime,
            },
            age: 0.0,
            duration,
            attack: 0.002,
            release_exp: 3.0 / duration,
            gain: 0.22,
            pan_l,
            pan_r,
            delay_send: 0.16,
            spawn_order: 0,
        });
    }

    /// Render interleaved stereo samples (`[L0, R0, L1, R1, ...]`) into `out`.
    pub fn render_interleaved(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        self.tick_streak(frames as f32 * INV_SR);
        let gain_smooth = 0.0025;
        let target_master = self.gains.master;
        let target_ambient = self.gains.ambient * self.gains.duck;
        let target_sfx = self.gains.sfx * (0.45 + 0.55 * self.gains.duck);

        for frame in out.as_chunks_mut::<2>().0 {
            self.smooth_master += (target_master - self.smooth_master) * gain_smooth;
            self.smooth_ambient += (target_ambient - self.smooth_ambient) * gain_smooth;
            self.smooth_sfx += (target_sfx - self.smooth_sfx) * gain_smooth;

            let (raw_bed_l, raw_bed_r) = self.music.next_frame();
            let bed_l = raw_bed_l * 0.44;
            let bed_r = raw_bed_r * 0.44;
            let mut sfx_l = 0.0;
            let mut sfx_r = 0.0;
            let mut send_l = 0.0;
            let mut send_r = 0.0;

            let mut i = 0;
            while i < self.voices.len() {
                let (vl, vr, send) = self.voices[i].next_frame(&mut self.rng);
                sfx_l += vl;
                sfx_r += vr;
                send_l += send * self.voices[i].pan_l;
                send_r += send * self.voices[i].pan_r;
                if self.voices[i].is_done() {
                    self.voices.swap_remove(i);
                } else {
                    i += 1;
                }
            }

            let (echo_l, echo_r) = self
                .delay
                .process(send_l * self.smooth_sfx, send_r * self.smooth_sfx);
            let dry_l = bed_l * self.smooth_ambient + sfx_l * self.smooth_sfx;
            let dry_r = bed_r * self.smooth_ambient + sfx_r * self.smooth_sfx;

            let mix_l = (dry_l + echo_l * 0.42) * self.smooth_master * MASTER_DRIVE;
            let mix_r = (dry_r + echo_r * 0.42) * self.smooth_master * MASTER_DRIVE;
            frame[0] = mix_l.tanh();
            frame[1] = mix_r.tanh();
        }
    }

    #[cfg(test)]
    pub fn active_voices(&self) -> usize {
        self.voices.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()))
    }

    #[test]
    fn scale_snaps_to_pentatonic_frequencies() {
        let scale = Scale::from_region(293.66, &[0, 2, 4, 7, 9]);
        assert!((scale.freq(0, 0) - 293.66).abs() < 0.05);
        // Degree 3 is +7 semitones (perfect fifth).
        let fifth = 293.66 * 2.0_f32.powf(7.0 / 12.0);
        assert!((scale.freq(3, 0) - fifth).abs() < 0.05);
        // Wrapping degree 5 hits the octave.
        assert!((scale.freq(5, 0) - 293.66 * 2.0).abs() < 0.1);
    }

    #[test]
    fn all_cues_render_cleanly_within_limiter_bounds() {
        let mut engine = SynthEngine::default();
        let events = [
            SoundEvent::Fired {
                pan: -0.4,
                supercharged: true,
            },
            SoundEvent::Bounced {
                pan: 0.3,
                speed: 22.0,
            },
            SoundEvent::Settled { pan: 0.1 },
            SoundEvent::Recovered { pan: -0.2 },
            SoundEvent::RecallStarted { pan: 0.0, count: 3 },
            SoundEvent::Caught { pan: 0.0 },
            SoundEvent::PerfectCatch { pan: 0.2 },
            SoundEvent::Struck { pan: -0.6 },
            SoundEvent::Destroyed { pan: 0.7 },
            SoundEvent::Slam {
                pan: 0.7,
                heavy: true,
            },
            SoundEvent::Deflected { pan: -0.3 },
            SoundEvent::Smash { pan: 0.5 },
            SoundEvent::Blast {
                pan: 0.0,
                radius: 5.5,
            },
            SoundEvent::Fell { pan: -0.8 },
            SoundEvent::ShotBroken { pan: 0.4 },
            SoundEvent::ShotTurned {
                pan: 0.2,
                converted: true,
            },
            SoundEvent::ShotTurned {
                pan: -0.2,
                converted: false,
            },
            SoundEvent::Committed { pan: 0.1 },
            SoundEvent::Attacked {
                pan: 0.0,
                attack: Attack::Chimes,
            },
            SoundEvent::Collected { pan: 0.1 },
            SoundEvent::PlayerHit { pan: 0.0 },
            SoundEvent::RoomCleared,
            SoundEvent::Dashed { pan: -0.2 },
            SoundEvent::Broke {
                pan: 0.3,
                material: Material::Clay,
            },
            SoundEvent::Broke {
                pan: -0.3,
                material: Material::Metal,
            },
        ];
        for event in events {
            engine.handle(event);
        }
        let mut buf = vec![0.0; 2 * 4096];
        engine.render_interleaved(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(peak(&buf) > 0.05, "expected audible output");
    }

    #[test]
    fn stereo_delay_produces_canyon_echo_after_impulse() {
        let mut engine = SynthEngine::default();
        engine.handle(SoundEvent::SetMix(MixGains {
            master: 1.0,
            ambient: 0.0,
            sfx: 1.0,
            duck: 1.0,
        }));
        engine.handle(SoundEvent::Deflected { pan: -0.8 });

        // Render past the 160 ms dry hit into the 220–330 ms canyon echo tail.
        let mut early = vec![0.0; 2 * (SAMPLE_RATE as usize / 6)];
        let mut echo = vec![0.0; 2 * (SAMPLE_RATE as usize / 3)];
        engine.render_interleaved(&mut early);
        engine.render_interleaved(&mut echo);
        assert!(peak(&early) > 0.02);
        assert!(
            peak(&echo) > 0.002,
            "expected canyon delay echo after dry hit decayed"
        );
    }

    #[test]
    fn voice_pool_stays_bounded_under_burst() {
        let mut engine = SynthEngine::default();
        for i in 0..80 {
            engine.handle(SoundEvent::Destroyed {
                pan: ((i % 7) as f32 - 3.0) * 0.2,
            });
        }
        assert!(engine.active_voices() <= MAX_VOICES);
        let mut buf = vec![0.0; 2 * 1024];
        engine.render_interleaved(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    #[test]
    fn ambient_bed_is_soft_and_continuous() {
        let mut engine = SynthEngine::default();
        engine.handle(SoundEvent::SetMix(MixGains {
            master: 0.85,
            ambient: 0.8,
            sfx: 0.0,
            duck: 1.0,
        }));
        let mut buf = vec![0.0; 2 * 4096];
        engine.render_interleaved(&mut buf);
        let p = peak(&buf);
        assert!(p > 0.005 && p < 0.35, "ambient peak {p} out of calm range");
        assert!(buf.iter().all(|s| s.is_finite()));
    }
}
