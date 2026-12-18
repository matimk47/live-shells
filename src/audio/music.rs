//! Adaptive ambient classical-inspired procedural music engine.
//!
//! Focuses on lower-register instruments that synthesize warmly and naturally in pure Rust
//! (felt piano, mellow wooden marimba, soft vibraphone, low cello sub, warm heavily-filtered
//! string/choir wash, and distant deep timpani) inside a dark, cavernous sandstone hall reverb.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::dsp::SAMPLE_RATE;

const SR: f32 = SAMPLE_RATE as f32;
const INV_SR: f32 = 1.0 / SR;
const MAX_NOTES: usize = 48;
const STEPS_PER_LOOP: usize = 128; // 8 bars * 16 sixteenth notes

/// Large, velvety temple/hall reverb delay lengths (dark high damping hides synthetic edges).
const COMB_LEN_L: [usize; 4] = [1657, 1913, 2143, 2389];
const COMB_LEN_R: [usize; 4] = [1693, 1949, 2179, 2423];
const AP_LEN_L: [usize; 2] = [317, 479];
const AP_LEN_R: [usize; 2] = [349, 509];
const PREDELAY_LEN: usize = (SAMPLE_RATE as usize * 28) / 1000;

/// Selectable adaptive ambient soundtracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackId {
    /// 78 BPM warm sunlit felt-piano & cello ambient theme (D major / Lydian).
    #[default]
    SunkenCourtyard,
    /// 84 BPM intimate dusk piano & marimba ambient theme (A minor / Dorian).
    AmberDusk,
}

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

    fn noise(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn humanize(&mut self, amt: f32) -> f32 {
        1.0 + self.noise() * amt
    }
}

#[inline]
fn midi_hz(note: f32) -> f32 {
    440.0 * 2.0_f32.powf((note - 69.0) / 12.0)
}

#[inline]
fn equal_power_pan(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * FRAC_PI_2;
    (a.cos(), a.sin())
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

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Debug, Clone, Copy, Default)]
struct OnePoleLp {
    y: f32,
    c: f32,
}

impl OnePoleLp {
    fn new(cutoff_hz: f32) -> Self {
        let mut f = Self::default();
        f.set(cutoff_hz);
        f
    }

    fn set(&mut self, cutoff_hz: f32) {
        let fc = cutoff_hz.clamp(25.0, SR * 0.45);
        self.c = (1.0 - (-TAU * fc * INV_SR).exp()).clamp(0.0, 1.0);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.y += self.c * (x - self.y);
        self.y
    }
}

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
        let fc = freq_hz.clamp(40.0, SR * 0.22);
        self.f = (2.0 * (PI * fc * INV_SR).sin()).clamp(0.001, 0.9);
        self.q = q.clamp(0.1, 1.2);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let high = x - self.low - self.q * self.band;
        self.band += self.f * high;
        self.low += self.f * self.band;
        self.band
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    lp: OnePoleLp,
    feedback: f32,
}

impl CombFilter {
    fn new(len: usize, feedback: f32, damp_hz: f32) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
            lp: OnePoleLp::new(damp_hz),
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let out = self.buf[self.idx];
        let damp = self.lp.process(out);
        self.buf[self.idx] = input + damp * self.feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct AllPass {
    buf: Vec<f32>,
    idx: usize,
    gain: f32,
}

impl AllPass {
    fn new(len: usize, gain: f32) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
            gain,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buf[self.idx];
        let out = -input + buf_out;
        self.buf[self.idx] = input + buf_out * self.gain;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

/// Deep, dark, cavernous temple reverb that blends piano, marimba, and pads into warm air.
struct HallReverb {
    predelay_l: Vec<f32>,
    predelay_r: Vec<f32>,
    pd_idx: usize,
    pre_lp_l: OnePoleLp,
    pre_lp_r: OnePoleLp,
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    ap_l: [AllPass; 2],
    ap_r: [AllPass; 2],
}

impl HallReverb {
    fn new() -> Self {
        Self {
            predelay_l: vec![0.0; PREDELAY_LEN],
            predelay_r: vec![0.0; PREDELAY_LEN],
            pd_idx: 0,
            pre_lp_l: OnePoleLp::new(2_600.0),
            pre_lp_r: OnePoleLp::new(2_550.0),
            combs_l: [
                CombFilter::new(COMB_LEN_L[0], 0.87, 2_250.0),
                CombFilter::new(COMB_LEN_L[1], 0.86, 2_050.0),
                CombFilter::new(COMB_LEN_L[2], 0.88, 1_850.0),
                CombFilter::new(COMB_LEN_L[3], 0.85, 1_700.0),
            ],
            combs_r: [
                CombFilter::new(COMB_LEN_R[0], 0.87, 2_200.0),
                CombFilter::new(COMB_LEN_R[1], 0.86, 2_000.0),
                CombFilter::new(COMB_LEN_R[2], 0.88, 1_800.0),
                CombFilter::new(COMB_LEN_R[3], 0.85, 1_650.0),
            ],
            ap_l: [
                AllPass::new(AP_LEN_L[0], 0.5),
                AllPass::new(AP_LEN_L[1], 0.5),
            ],
            ap_r: [
                AllPass::new(AP_LEN_R[0], 0.5),
                AllPass::new(AP_LEN_R[1], 0.5),
            ],
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let pd_l = self.predelay_l[self.pd_idx];
        let pd_r = self.predelay_r[self.pd_idx];
        self.predelay_l[self.pd_idx] = in_l;
        self.predelay_r[self.pd_idx] = in_r;
        self.pd_idx = (self.pd_idx + 1) % PREDELAY_LEN;

        let xl = self.pre_lp_l.process(pd_l * 0.62 + pd_r * 0.38);
        let xr = self.pre_lp_r.process(pd_r * 0.62 + pd_l * 0.38);
        let mut ol = 0.0;
        let mut or = 0.0;
        for c in &mut self.combs_l {
            ol += c.process(xl);
        }
        for c in &mut self.combs_r {
            or += c.process(xr);
        }
        ol *= 0.25;
        or *= 0.25;
        for ap in &mut self.ap_l {
            ol = ap.process(ol);
        }
        for ap in &mut self.ap_r {
            or = ap.process(or);
        }
        (ol, or)
    }
}

enum InstKind {
    /// Intimate felt piano: slightly detuned string pair, fast-decaying warm harmonics, soft felt hammer thump.
    FeltPiano {
        phase_a: f32,
        phase_b: f32,
        freq: f32,
        lp: OnePoleLp,
        hammer_lp: OnePoleLp,
        brightness: f32,
    },
    /// Warm wooden marimba bar (fundamental + damped 4x woody overtone).
    Marimba {
        phase_f: f32,
        phase_o: f32,
        freq: f32,
        lp: OnePoleLp,
    },
    /// Soft trembling vibraphone tone for distant ambient shimmer.
    Vibraphone {
        phase_f: f32,
        phase_o: f32,
        trem_phase: f32,
        freq: f32,
    },
    /// Deep bowed-like sub/cello swell (pure low warmth, zero sawtooth buzz).
    DeepBass {
        phase: f32,
        freq: f32,
        lp: OnePoleLp,
    },
    /// Distant soft felt timpani / heartbeat drum.
    LowDrum {
        phase: f32,
        f_start: f32,
        f_end: f32,
        lp: OnePoleLp,
    },
}

struct InstVoice {
    kind: InstKind,
    age: f32,
    duration: f32,
    attack: f32,
    decay_exp: f32,
    gain: f32,
    pan_l: f32,
    pan_r: f32,
    hall_send: f32,
}

impl InstVoice {
    #[inline]
    fn is_done(&self) -> bool {
        self.age >= self.duration
    }

    #[inline]
    fn sample(&mut self, rng: &mut Rng) -> (f32, f32, f32) {
        let t = self.age;
        let env = if t < self.attack && self.attack > 0.0 {
            t / self.attack
        } else {
            (-self.decay_exp * (t - self.attack).max(0.0)).exp()
        };
        let tail = ((self.duration - t) / 0.030).clamp(0.0, 1.0);
        let amp = self.gain * env * tail;

        let mono = match &mut self.kind {
            InstKind::FeltPiano {
                phase_a,
                phase_b,
                freq,
                lp,
                hammer_lp,
                brightness,
            } => {
                // Real piano unison strings sit ~1.2 cents apart for warm singing shimmer.
                *phase_a = (*phase_a + *freq * 0.9993 * INV_SR).fract();
                *phase_b = (*phase_b + *freq * 1.0007 * INV_SR).fract();
                let pa = *phase_a * TAU;
                let pb = *phase_b * TAU;
                // Natural piano string partial decay: upper harmonics fade faster than fundamental.
                let h1 = 0.5 * (pa.sin() + pb.sin());
                let h2 = 0.5
                    * ((pa * 2.0).sin() + (pb * 2.0).sin())
                    * (0.28 * *brightness)
                    * (-t * 2.2).exp();
                let h3 = 0.5
                    * ((pa * 3.0).sin() + (pb * 3.0).sin())
                    * (0.11 * *brightness)
                    * (-t * 4.2).exp();
                // Soft felt hammer thud on key strike (the magic ingredient of felt piano!).
                let hammer = if t < 0.022 {
                    hammer_lp.process(rng.noise()) * 0.28 * (1.0 - t / 0.022).powi(2)
                } else {
                    0.0
                };
                lp.process(h1 * 0.86 + h2 + h3 + hammer)
            }
            InstKind::Marimba {
                phase_f,
                phase_o,
                freq,
                lp,
            } => {
                *phase_f = (*phase_f + *freq * INV_SR).fract();
                *phase_o = (*phase_o + *freq * 4.0 * INV_SR).fract();
                let body = (*phase_f * TAU).sin() * 0.88 + triangle(*phase_f) * 0.12;
                let bar = (*phase_o * TAU).sin() * 0.16 * (-t * 16.0).exp();
                lp.process(body + bar)
            }
            InstKind::Vibraphone {
                phase_f,
                phase_o,
                trem_phase,
                freq,
            } => {
                *trem_phase = (*trem_phase + 3.4 * INV_SR).fract();
                let trem = 0.82 + 0.18 * (*trem_phase * TAU).sin();
                *phase_f = (*phase_f + *freq * INV_SR).fract();
                *phase_o = (*phase_o + *freq * 2.0 * INV_SR).fract();
                ((*phase_f * TAU).sin() * 0.84 + (*phase_o * TAU).sin() * 0.16 * (-t * 3.0).exp())
                    * trem
            }
            InstKind::DeepBass { phase, freq, lp } => {
                *phase = (*phase + *freq * INV_SR).fract();
                let tone = (*phase * TAU).sin() * 0.82 + triangle(*phase) * 0.18;
                lp.process(tone)
            }
            InstKind::LowDrum {
                phase,
                f_start,
                f_end,
                lp,
            } => {
                let freq = *f_end + (*f_start - *f_end) * (-t * 14.0).exp();
                *phase = (*phase + freq * INV_SR).fract();
                let body = (*phase * TAU).sin();
                let felt = if t < 0.025 {
                    rng.noise() * 0.14 * (1.0 - t / 0.025)
                } else {
                    0.0
                };
                lp.process(body + felt)
            }
        };

        self.age += INV_SR;
        let out = mono * amp;
        (out * self.pan_l, out * self.pan_r, out * self.hall_send)
    }
}

/// Lush lower-register piano harmony (one chord per 2 bars).
#[derive(Clone, Copy)]
struct Chord {
    bass: f32,
    pad: [f32; 4],
    /// Warm mid/low-mid piano chord voicings (MIDI ~48..69 — mellow, never shrill).
    piano: [f32; 4],
    arp: [f32; 5],
}

/// **Sunken Courtyard** — warm, grounded D major / Lydian (`Dmaj9 -> Bm11 -> Gmaj9 -> Asus4(9)`).
const COURTYARD_CHORDS: [Chord; 4] = [
    Chord {
        bass: 38.0, // D2 (73 Hz)
        pad: [45.0, 50.0, 54.0, 57.0],
        piano: [50.0, 54.0, 57.0, 64.0], // D3 F#3 A3 E4
        arp: [54.0, 57.0, 62.0, 64.0, 66.0],
    },
    Chord {
        bass: 35.0, // B1 (62 Hz)
        pad: [47.0, 50.0, 54.0, 57.0],
        piano: [47.0, 54.0, 57.0, 62.0], // B2 F#3 A3 D4
        arp: [50.0, 54.0, 57.0, 62.0, 64.0],
    },
    Chord {
        bass: 43.0, // G2 (98 Hz)
        pad: [43.0, 50.0, 55.0, 59.0],
        piano: [50.0, 55.0, 59.0, 62.0], // D3 G3 B3 D4
        arp: [55.0, 59.0, 62.0, 64.0, 66.0],
    },
    Chord {
        bass: 33.0, // A1 (55 Hz)
        pad: [45.0, 50.0, 52.0, 59.0],
        piano: [45.0, 52.0, 57.0, 62.0], // A2 E3 A3 D4
        arp: [52.0, 57.0, 59.0, 62.0, 64.0],
    },
];

/// Sparse, singing alto/tenor felt-piano melody for **Sunken Courtyard** (`F#3..E4`!).
const COURTYARD_MELODY: &[(usize, f32, usize)] = &[
    (0, 66.0, 8),    // F#4
    (10, 64.0, 6),   // E4
    (18, 62.0, 10),  // D4
    (32, 62.0, 8),   // D4
    (42, 59.0, 6),   // B3
    (50, 57.0, 10),  // A3
    (64, 59.0, 8),   // B3
    (74, 62.0, 6),   // D4
    (82, 66.0, 10),  // F#4
    (96, 64.0, 8),   // E4
    (106, 62.0, 6),  // D4
    (114, 59.0, 10), // B3
];

/// **Amber Dusk** — wistful, intimate A minor / Dorian (`Am9 -> Fmaj9 -> Dm9 -> Em11`).
const DUSK_CHORDS: [Chord; 4] = [
    Chord {
        bass: 33.0, // A1 (55 Hz)
        pad: [45.0, 48.0, 52.0, 55.0],
        piano: [45.0, 52.0, 55.0, 59.0], // A2 E3 G3 B3
        arp: [52.0, 55.0, 59.0, 60.0, 64.0],
    },
    Chord {
        bass: 29.0, // F1 (44 Hz)
        pad: [41.0, 45.0, 48.0, 52.0],
        piano: [48.0, 52.0, 55.0, 57.0], // C3 E3 G3 A3
        arp: [48.0, 52.0, 55.0, 57.0, 60.0],
    },
    Chord {
        bass: 38.0, // D2 (73 Hz)
        pad: [45.0, 50.0, 53.0, 57.0],
        piano: [50.0, 53.0, 57.0, 64.0], // D3 F3 A3 E4
        arp: [50.0, 53.0, 57.0, 60.0, 64.0],
    },
    Chord {
        bass: 40.0, // E2 (82 Hz)
        pad: [47.0, 52.0, 55.0, 59.0],
        piano: [47.0, 52.0, 55.0, 62.0], // B2 E3 G3 D4
        arp: [52.0, 55.0, 59.0, 62.0, 64.0],
    },
];

/// Tender, lower-register melody for **Amber Dusk** (`A3..E4`).
const DUSK_MELODY: &[(usize, f32, usize)] = &[
    (0, 64.0, 8),    // E4
    (10, 62.0, 6),   // D4
    (18, 59.0, 12),  // B3
    (32, 60.0, 8),   // C4
    (42, 57.0, 6),   // A3
    (50, 60.0, 10),  // C4
    (64, 62.0, 8),   // D4
    (74, 60.0, 6),   // C4
    (82, 57.0, 10),  // A3
    (96, 59.0, 8),   // B3
    (106, 55.0, 6),  // G3
    (114, 59.0, 12), // B3
];

/// Adaptive ambient procedural music engine.
pub struct MusicEngine {
    track: TrackId,
    target_tension: f32,
    tension: f32,
    step: usize,
    samples_to_step: f32,
    pad_phases: [f32; 4],
    pad_freqs: [f32; 4],
    pad_detunes: [f32; 4],
    pad_lp: OnePoleLp,
    wind_bp: BandPass,
    wind_lp: OnePoleLp,
    wind_lfo: f32,
    wind_step: u8,
    wind_gain: f32,
    master_lp_l: OnePoleLp,
    master_lp_r: OnePoleLp,
    voices: Vec<InstVoice>,
    hall: HallReverb,
    rng: Rng,
    transpose: f32,
}

impl Default for MusicEngine {
    fn default() -> Self {
        Self::new(TrackId::SunkenCourtyard)
    }
}

impl MusicEngine {
    pub fn new(track: TrackId) -> Self {
        let initial = match track {
            TrackId::SunkenCourtyard => COURTYARD_CHORDS[0],
            TrackId::AmberDusk => DUSK_CHORDS[0],
        };
        Self {
            track,
            target_tension: 0.2,
            tension: 0.2,
            step: 0,
            samples_to_step: 0.0,
            pad_phases: [0.0; 4],
            pad_freqs: initial.pad.map(midi_hz),
            pad_detunes: [-0.0022, 0.0020, -0.0016, 0.0024],
            pad_lp: OnePoleLp::new(480.0),
            wind_bp: BandPass::new(340.0, 0.50),
            wind_lp: OnePoleLp::new(720.0),
            wind_lfo: 0.0,
            wind_step: 0,
            wind_gain: 0.032,
            // Warm velvety rolloff keeps everything smooth and natural on any speakers.
            master_lp_l: OnePoleLp::new(4_800.0),
            master_lp_r: OnePoleLp::new(4_800.0),
            voices: Vec::with_capacity(MAX_NOTES),
            hall: HallReverb::new(),
            rng: Rng::new(0x4F1A_2026),
            transpose: 0.0,
        }
    }

    fn step_secs(&self) -> f32 {
        let bpm = match self.track {
            TrackId::SunkenCourtyard => 78.0,
            TrackId::AmberDusk => 84.0,
        };
        60.0 / (bpm * 4.0)
    }

    pub fn set_track(&mut self, track: TrackId) {
        if self.track != track {
            self.track = track;
            self.step = 0;
            self.samples_to_step = 0.0;
        }
    }

    pub fn set_tension(&mut self, tension: f32) {
        self.target_tension = tension.clamp(0.0, 1.0);
    }

    #[cfg(test)]
    pub fn set_tension_immediate(&mut self, tension: f32) {
        let t = tension.clamp(0.0, 1.0);
        self.target_tension = t;
        self.tension = t;
    }

    pub fn set_transpose(&mut self, semitones: f32) {
        self.transpose = semitones.clamp(-5.0, 5.0);
    }

    fn note_hz(&self, midi: f32) -> f32 {
        midi_hz(midi + self.transpose)
    }

    fn spawn(&mut self, voice: InstVoice) {
        if self.voices.len() >= MAX_NOTES {
            self.voices.remove(0);
        }
        self.voices.push(voice);
    }

    fn spawn_piano(&mut self, midi: f32, dur_s: f32, gain: f32, pan: f32, brightness: f32) {
        let hz = self.note_hz(midi) * self.rng.humanize(0.0008);
        let (pl, pr) = equal_power_pan(pan);
        self.spawn(InstVoice {
            kind: InstKind::FeltPiano {
                phase_a: 0.0,
                phase_b: 0.13,
                freq: hz,
                lp: OnePoleLp::new(980.0 + brightness * 1_150.0),
                hammer_lp: OnePoleLp::new(420.0 + brightness * 380.0),
                brightness,
            },
            age: 0.0,
            duration: dur_s,
            attack: 0.008,
            decay_exp: 1.05,
            gain,
            pan_l: pl,
            pan_r: pr,
            hall_send: 0.56,
        });
    }

    fn trigger_step(&mut self) {
        let step = self.step;
        let bar = step / 16;
        let local = step % 16;
        let step_s = self.step_secs();
        let chord_idx = (step / 32) % 4;
        let t = self.tension;
        let flow = smoothstep(0.08, 0.55, t);
        let tense = smoothstep(0.45, 0.96, t);

        let (chord, melody) = match self.track {
            TrackId::SunkenCourtyard => (COURTYARD_CHORDS[chord_idx], COURTYARD_MELODY),
            TrackId::AmberDusk => (DUSK_CHORDS[chord_idx], DUSK_MELODY),
        };
        let is_dusk = self.track == TrackId::AmberDusk;

        // 1) Deep Cello / Sub-Bass breathing under every chord (gentle rhythmic pulse when tense).
        if local == 0 && bar.is_multiple_of(2) {
            let hz = self.note_hz(chord.bass);
            let (pl, pr) = equal_power_pan(0.0);
            self.spawn(InstVoice {
                kind: InstKind::DeepBass {
                    phase: 0.0,
                    freq: hz,
                    lp: OnePoleLp::new(155.0 + tense * 120.0),
                },
                age: 0.0,
                duration: step_s * 30.0,
                attack: 0.22,
                decay_exp: 0.42,
                gain: 0.30 + flow * 0.05,
                pan_l: pl,
                pan_r: pr,
                hall_send: 0.14,
            });
        }
        if tense > 0.12 && (local == 0 || local == 4 || local == 8 || local == 12) {
            let hz = self.note_hz(chord.bass + if local == 12 { 7.0 } else { 0.0 });
            let (pl, pr) = equal_power_pan(0.0);
            self.spawn(InstVoice {
                kind: InstKind::DeepBass {
                    phase: 0.0,
                    freq: hz,
                    lp: OnePoleLp::new(210.0 + tense * 150.0),
                },
                age: 0.0,
                duration: step_s * 4.5,
                attack: 0.025,
                decay_exp: 2.2,
                gain: 0.18 * tense,
                pan_l: pl,
                pan_r: pr,
                hall_send: 0.12,
            });
        }

        // 2) Warm Felt Piano rolled chords at the top of each 2-bar phrase.
        if bar.is_multiple_of(2) && local < 4 {
            let note = chord.piano[local];
            let pan = -0.34 + local as f32 * 0.22;
            let vel = 0.115 + (local == 3) as u8 as f32 * 0.025 + flow * 0.02;
            self.spawn_piano(note, step_s * 24.0, vel, pan, 0.38 + tense * 0.38);
        }

        // 3) Gentle broken-chord piano / wooden marimba pulse (expands naturally with tension).
        let calm_arp = local == 8 && !bar.is_multiple_of(2);
        let flow_arp = local == 0 || local == 4 || local == 8 || local == 12;
        let tense_arp = local.is_multiple_of(2);
        if calm_arp || (flow > 0.15 && flow_arp) || (tense > 0.32 && tense_arp) {
            let idx = (step / 2 + bar) % chord.arp.len();
            let midi = chord.arp[idx];
            let pan = if idx.is_multiple_of(2) { -0.40 } else { 0.40 };
            if is_dusk || (tense > 0.4 && local % 4 == 2) {
                let hz = self.note_hz(midi) * self.rng.humanize(0.0012);
                let (pl, pr) = equal_power_pan(pan);
                let gain = if calm_arp {
                    0.12
                } else if flow_arp {
                    0.11 * flow + 0.04 * tense
                } else {
                    0.09 * tense
                };
                self.spawn(InstVoice {
                    kind: InstKind::Marimba {
                        phase_f: 0.0,
                        phase_o: 0.0,
                        freq: hz,
                        lp: OnePoleLp::new(1_250.0 + tense * 900.0),
                    },
                    age: 0.0,
                    duration: step_s * 9.0,
                    attack: 0.004,
                    decay_exp: 3.1,
                    gain,
                    pan_l: pl,
                    pan_r: pr,
                    hall_send: 0.54,
                });
            } else {
                let gain = if calm_arp {
                    0.11
                } else if flow_arp {
                    0.10 * flow + 0.03 * tense
                } else {
                    0.075 * tense
                };
                self.spawn_piano(midi, step_s * 12.0, gain, pan, 0.30 + tense * 0.35);
            }
        }

        // 4) Sparse singing alto/tenor felt-piano melody (always low & intimate, never piercing).
        if let Some(&(_, midi, dur)) = melody.iter().find(|&&(s, _, _)| s == step) {
            let dur_s = step_s * (dur as f32 + 9.0);
            self.spawn_piano(
                midi,
                dur_s,
                0.15 + flow * 0.03 + tense * 0.03,
                -0.12,
                0.52 + tense * 0.42,
            );
            // Soft warm octave-below shadow in Tense adds emotional gravity.
            if tense > 0.38 {
                self.spawn_piano(midi - 12.0, dur_s, 0.11 * tense, 0.18, 0.35);
            }
        }

        // 5) Distant shimmering vibraphone fifths (blooms gently in the dark hall).
        if (local == 8 && bar.is_multiple_of(2))
            || (tense > 0.45 && local == 12 && !bar.is_multiple_of(2))
        {
            let hz = self.note_hz(chord.arp[4]);
            let (pl, pr) = equal_power_pan(0.36);
            self.spawn(InstVoice {
                kind: InstKind::Vibraphone {
                    phase_f: 0.0,
                    phase_o: 0.0,
                    trem_phase: 0.0,
                    freq: hz,
                },
                age: 0.0,
                duration: step_s * 16.0,
                attack: 0.012,
                decay_exp: 1.5,
                gain: 0.085 + tense * 0.045,
                pan_l: pl,
                pan_r: pr,
                hall_send: 0.68,
            });
        }

        // 6) Deep distant felt drum / heartbeat (only in Flow & Tense — zero clicky snares!).
        if flow > 0.18 {
            let drum_flow = local == 0 && bar.is_multiple_of(2);
            let drum_tense =
                tense > 0.25 && (local == 0 || local == 10 || (bar % 2 == 1 && local == 14));
            if drum_flow || drum_tense {
                let f = self.note_hz(chord.bass).clamp(48.0, 96.0);
                let (pl, pr) = equal_power_pan(0.0);
                self.spawn(InstVoice {
                    kind: InstKind::LowDrum {
                        phase: 0.0,
                        f_start: f * 1.45,
                        f_end: f * 0.96,
                        lp: OnePoleLp::new(260.0 + tense * 180.0),
                    },
                    age: 0.0,
                    duration: 0.85,
                    attack: 0.008,
                    decay_exp: 3.8,
                    gain: 0.24 * flow + 0.18 * tense,
                    pan_l: pl,
                    pan_r: pr,
                    hall_send: 0.45,
                });
            }
        }

        self.step = (self.step + 1) % STEPS_PER_LOOP;
    }

    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        self.tension += (self.target_tension - self.tension) * 0.00008;

        if self.samples_to_step <= 0.0 {
            self.trigger_step();
            self.samples_to_step += self.step_secs() * SR;
        }
        self.samples_to_step -= 1.0;

        // Velvety low-passed chord pad wash underneath the piano & marimba.
        let chord_idx = (self.step.saturating_sub(1) / 32) % 4;
        let chord = match self.track {
            TrackId::SunkenCourtyard => COURTYARD_CHORDS[chord_idx],
            TrackId::AmberDusk => DUSK_CHORDS[chord_idx],
        };
        let glide = 0.00022;
        self.pad_lp.set(390.0 + self.tension * 420.0);
        let mut pad_l = 0.0;
        let mut pad_r = 0.0;
        for i in 0..4 {
            let target_hz = self.note_hz(chord.pad[i]);
            self.pad_freqs[i] += (target_hz - self.pad_freqs[i]) * glide;
            let f = self.pad_freqs[i] * (1.0 + self.pad_detunes[i]);
            self.pad_phases[i] = (self.pad_phases[i] + f * INV_SR).fract();
            let p = self.pad_phases[i];
            let voice = (p * TAU).sin() * 0.72 + triangle(p) * 0.28;
            let (pl, pr) = equal_power_pan(if i.is_multiple_of(2) { -0.45 } else { 0.45 });
            let amp = if i == 0 { 0.30 } else { 0.22 };
            pad_l += voice * amp * pl;
            pad_r += voice * amp * pr;
        }
        let pad_mid = self.pad_lp.process((pad_l + pad_r) * 0.5);
        let pad_diff = (pad_l - pad_r) * 0.45;
        let pad_gain = 0.26 + self.tension * 0.07;
        let bed_l = (pad_mid + pad_diff) * pad_gain;
        let bed_r = (pad_mid - pad_diff) * pad_gain;

        // Soft drifting canyon air.
        self.wind_lfo = (self.wind_lfo + 0.065 * INV_SR).fract();
        if self.wind_step == 0 {
            let swell = 0.5 + 0.5 * (self.wind_lfo * TAU).sin();
            self.wind_bp.set(240.0 + swell * 200.0, 0.52);
            self.wind_gain = 0.026 + swell * 0.020;
        }
        self.wind_step = (self.wind_step + 1) & 31;
        let wind = self.wind_lp.process(self.wind_bp.process(self.rng.noise())) * self.wind_gain;
        let (wl, wr) = equal_power_pan((self.wind_lfo * TAU).sin() * 0.25);

        let mut dry_l = bed_l + wind * wl;
        let mut dry_r = bed_r + wind * wr;
        let mut send_l = bed_l * 0.45;
        let mut send_r = bed_r * 0.45;

        let mut i = 0;
        while i < self.voices.len() {
            let (vl, vr, hs) = self.voices[i].sample(&mut self.rng);
            dry_l += vl;
            dry_r += vr;
            send_l += hs * self.voices[i].pan_l;
            send_r += hs * self.voices[i].pan_r;
            if self.voices[i].is_done() {
                self.voices.swap_remove(i);
            } else {
                i += 1;
            }
        }

        let (hl, hr) = self.hall.process(send_l, send_r);
        let out_l = self.master_lp_l.process((dry_l + hl * 0.58) * 1.48);
        let out_r = self.master_lp_r.process((dry_r + hr * 0.58) * 1.48);
        (out_l, out_r)
    }

    #[cfg(test)]
    pub fn render_interleaved(&mut self, out: &mut [f32]) {
        for frame in out.as_chunks_mut::<2>().0 {
            let (l, r) = self.next_frame();
            frame[0] = l;
            frame[1] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn write_wav(path: &Path, stereo: &[f32]) {
        let num_channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let byte_rate = SAMPLE_RATE * num_channels as u32 * bits_per_sample as u32 / 8;
        let block_align = num_channels * bits_per_sample / 8;
        let data_bytes = (stereo.len() * 2) as u32;
        let mut bytes = Vec::with_capacity(44 + data_bytes as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&num_channels.to_le_bytes());
        bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        bytes.extend_from_slice(&byte_rate.to_le_bytes());
        bytes.extend_from_slice(&block_align.to_le_bytes());
        bytes.extend_from_slice(&bits_per_sample.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in stereo {
            let clamped = (s * 1.1).tanh().clamp(-1.0, 1.0);
            let pcm = (clamped * i16::MAX as f32) as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        std::fs::write(path, bytes).expect("failed to write wav sample");
    }

    fn apply_fade(stereo: &mut [f32], fade_secs: f32) {
        let fade_frames = (fade_secs * SR) as usize;
        let total_frames = stereo.len() / 2;
        for (i, frame) in stereo.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let fin = if i < fade_frames {
                i as f32 / fade_frames as f32
            } else {
                1.0
            };
            let rem = total_frames.saturating_sub(i);
            let fout = if rem < fade_frames {
                rem as f32 / fade_frames as f32
            } else {
                1.0
            };
            let g = fin.min(fout);
            frame[0] *= g;
            frame[1] *= g;
        }
    }

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn both_tracks_stay_finite_and_gain_energy_with_tension() {
        for track in [TrackId::SunkenCourtyard, TrackId::AmberDusk] {
            let mut calm = MusicEngine::new(track);
            calm.set_tension_immediate(0.0);
            let mut calm_buf = vec![0.0; 2 * SAMPLE_RATE as usize * 4];
            calm.render_interleaved(&mut calm_buf);

            let mut tense = MusicEngine::new(track);
            tense.set_tension_immediate(1.0);
            let mut tense_buf = vec![0.0; 2 * SAMPLE_RATE as usize * 4];
            tense.render_interleaved(&mut tense_buf);

            assert!(calm_buf.iter().all(|s| s.is_finite()));
            assert!(tense_buf.iter().all(|s| s.is_finite()));
            let calm_rms = rms(&calm_buf);
            let tense_rms = rms(&tense_buf);
            assert!(calm_rms > 0.01, "{track:?} calm rms too quiet: {calm_rms}");
            assert!(
                tense_rms > calm_rms * 1.12,
                "{track:?} tense rms ({tense_rms}) should clearly rise above calm ({calm_rms})"
            );
        }
    }

    #[test]
    fn optionally_render_audition_wav_samples() {
        let Ok(out_dir) = std::env::var("RENDER_MUSIC_SAMPLES") else {
            return;
        };
        let dir = Path::new(&out_dir);
        std::fs::create_dir_all(dir).expect("create sample output dir");

        for (track, name) in [
            (TrackId::SunkenCourtyard, "sunken_courtyard"),
            (TrackId::AmberDusk, "amber_dusk"),
        ] {
            for (level, label) in [(0.0, "calm"), (0.52, "flow"), (1.0, "tense")] {
                let mut engine = MusicEngine::new(track);
                engine.set_tension_immediate(level);
                let mut buf = vec![0.0; 2 * SAMPLE_RATE as usize * 18];
                engine.render_interleaved(&mut buf);
                apply_fade(&mut buf, 1.0);
                write_wav(&dir.join(format!("{name}_{label}.wav")), &buf);
            }

            let total_secs = 36usize;
            let mut engine = MusicEngine::new(track);
            engine.set_tension_immediate(0.0);
            let mut buf = vec![0.0; 2 * SAMPLE_RATE as usize * total_secs];
            for (i, frame) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let sec = i as f32 * INV_SR;
                let tension = if sec < 8.0 {
                    0.0
                } else if sec < 17.0 {
                    0.52
                } else if sec < 27.0 {
                    1.0
                } else {
                    0.0
                };
                engine.set_tension(tension);
                let (l, r) = engine.next_frame();
                frame[0] = l;
                frame[1] = r;
            }
            apply_fade(&mut buf, 1.2);
            write_wav(&dir.join(format!("{name}_adaptive_arc.wav")), &buf);
        }
    }
}
