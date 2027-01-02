//! A synthetic singer with a known pitch, for the tests of everything that
//! listens to a voice: the pitch tracker and Tune.
//!
//! Glottal pulses — a raised-sine opening and a quarter-sine closing, the
//! shape of Rosenberg's flow derivative — with jitter, shimmer, breath and,
//! for a rough voice, alternate periods of two loudnesses (diplophonia),
//! through five formant resonators gliding between vowels. The melody is
//! sung the way people sing: each note a little off, scooped into from
//! below, a vibrato growing after a quarter second, glides between some
//! notes, a fricative before others, breaths between phrases. The pitch
//! it meant is kept sample by sample beside the sound, so a test knows
//! exactly what it should have heard. Deterministic: a seed, no files.

use std::f64::consts::{PI, TAU};

/// One sung note.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Note {
    /// When, and for how long, seconds.
    pub start: f64,
    pub dur: f64,
    /// The note meant, as a MIDI number.
    pub midi: f64,
    /// How far off it is sung, cents.
    pub off: f64,
    /// Scooped into from this many cents below.
    pub scoop: f64,
    /// Vibrato extent, cents either way; none at 0.
    pub vibrato: f64,
    pub vowel: usize,
    /// A fricative before the note, seconds.
    pub fricative: f64,
    /// A legato glide from the note before, seconds, in place of a jump.
    pub glide: f64,
}

/// A singer's voice.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Voice {
    /// The formants, as a multiple of a man's.
    pub formants: f64,
    /// Breath noise beside the pulse: 0 clean, 0.3 breathy.
    pub breath: f64,
    /// Alternate periods' loudness differs by this fraction.
    pub rough: f64,
    /// Period jitter and amplitude shimmer, fractions.
    pub jitter: f64,
    pub shimmer: f64,
}

pub(crate) const CLEAN: Voice = Voice { formants: 1.0, breath: 0.02, rough: 0.0, jitter: 0.004, shimmer: 0.03 };

/// What was sung: the sound, and the pitch meant at every sample (hertz, 0
/// where unvoiced).
pub(crate) struct Sung {
    pub x: Vec<f32>,
    pub f0: Vec<f64>,
}

/// F1..F5 of five vowels for a man's voice, hertz (a i u e o), and their
/// bandwidths.
const VOWELS: [[f64; 5]; 5] = [
    [730.0, 1090.0, 2440.0, 3400.0, 4200.0],
    [270.0, 2290.0, 3010.0, 3500.0, 4300.0],
    [300.0, 870.0, 2240.0, 3300.0, 4100.0],
    [530.0, 1840.0, 2480.0, 3450.0, 4250.0],
    [570.0, 840.0, 2410.0, 3350.0, 4150.0],
];
const BANDWIDTHS: [f64; 5] = [80.0, 90.0, 120.0, 150.0, 200.0];

/// A small, fast, deterministic noise.
struct Dice(u64);

impl Dice {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Roughly normal, unit variance.
    fn normal(&mut self) -> f64 {
        (self.uniform() + self.uniform() + self.uniform() + self.uniform() - 2.0) * 1.732
    }
}

pub(crate) fn midi_hz(m: f64) -> f64 {
    440.0 * ((m - 69.0) / 12.0).exp2()
}

pub(crate) fn hz_midi(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// A phrase in a register from `base` (a MIDI number): twelve notes with
/// a singer's errors, in C major when `base` is a C.
pub(crate) fn melody(base: f64) -> Vec<Note> {
    /// Semitones, seconds, off, scoop, vibrato, vowel, fricative, glide.
    type Spec = (f64, f64, f64, f64, f64, usize, f64, f64);
    const PHRASE: [Spec; 12] = [
        (0.0, 0.40, 12.0, 80.0, 0.0, 0, 0.0, 0.0),
        (2.0, 0.30, -25.0, 0.0, 0.0, 3, 0.0, 0.08),
        (4.0, 0.90, 18.0, 60.0, 55.0, 0, 0.06, 0.0),
        (7.0, 0.35, -35.0, 0.0, 0.0, 1, 0.0, 0.10),
        (5.0, 0.30, 30.0, 0.0, 0.0, 4, 0.0, 0.06),
        (4.0, 1.20, -15.0, 100.0, 70.0, 2, 0.08, 0.0),
        (0.0, 0.30, 40.0, 0.0, 0.0, 0, 0.0, 0.0),
        (9.0, 0.60, -10.0, 150.0, 40.0, 1, 0.05, 0.0),
        (7.0, 0.30, 20.0, 0.0, 0.0, 3, 0.0, 0.12),
        (4.0, 0.30, -20.0, 0.0, 0.0, 0, 0.0, 0.05),
        (2.0, 0.35, 10.0, 0.0, 0.0, 4, 0.0, 0.05),
        (0.0, 1.40, -8.0, 60.0, 60.0, 0, 0.07, 0.0),
    ];
    let mut t = 0.2;
    let mut notes = Vec::new();
    for (i, &(semis, dur, off, scoop, vibrato, vowel, fricative, glide)) in PHRASE.iter().enumerate() {
        notes.push(Note { start: t, dur, midi: base + semis, off, scoop, vibrato, vowel, fricative, glide });
        // A breath after the sixth and the ninth.
        t += dur + if i == 5 || i == 8 { 0.15 } else { 0.0 };
    }
    notes
}

/// The notes sung by `voice` at `fs`, from `seed`.
pub(crate) fn sing(notes: &[Note], voice: Voice, fs: f64, seed: u64) -> Sung {
    let n = ((notes.iter().map(|n| n.start + n.dur).fold(0.0, f64::max) + 0.2) * fs) as usize;
    let mut dice = Dice(seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407) | 1);
    let (f0, vowel) = contour(notes, n, fs, &mut dice);
    let x = render(notes, &f0, &vowel, voice, fs, &mut dice);
    Sung { x, f0 }
}

/// The pitch meant and the vowel at every sample.
fn contour(notes: &[Note], n: usize, fs: f64, dice: &mut Dice) -> (Vec<f64>, Vec<f64>) {
    let (mut f0, mut vowel) = (vec![0.0; n], vec![0.0; n]);
    let mut drift = 0.0f64;
    for (i, note) in notes.iter().enumerate() {
        let from = ((note.start + note.fricative) * fs) as usize;
        let to = (((note.start + note.dur) * fs) as usize).min(n);
        let before = i.checked_sub(1).map(|p| notes[p]);
        let rate = 5.2 + dice.uniform() * 1.2;
        for s in from..to {
            let t = (s - from) as f64 / fs;
            let mut cents = note.off;
            match before.filter(|_| note.glide > 0.0 && t < note.glide) {
                Some(p) => {
                    let w = 0.5 - 0.5 * (PI * t / note.glide).cos();
                    cents = ((p.midi - note.midi) * 100.0 + p.off) * (1.0 - w) + note.off * w;
                }
                // Prepared from below, with a small overshoot.
                None if note.scoop != 0.0 => cents -= note.scoop * (-t / 0.06).exp() * (1.0 - 0.6 * (t / 0.03).min(1.0)),
                None => {}
            }
            if note.vibrato > 0.0 && t > 0.25 {
                cents += note.vibrato * ((t - 0.25) / 0.3).min(1.0) * (TAU * rate * t).sin();
            }
            drift = (drift + dice.normal() * 0.02 - drift * 0.0005).clamp(-10.0, 10.0);
            f0[s] = midi_hz(note.midi + (cents + drift) / 100.0);
            vowel[s] = note.vowel as f64;
        }
        // The vowel glides from the last one over 60 ms.
        if let Some(p) = before {
            let g = ((0.06 * fs) as usize).min(to.saturating_sub(from));
            for k in 0..g {
                let w = k as f64 / g as f64;
                vowel[from + k] = p.vowel as f64 * (1.0 - w) + note.vowel as f64 * w;
            }
        }
    }
    (f0, vowel)
}

/// The pulses through the formants, the fricatives beside them, peaking
/// at −6 dBFS.
fn render(notes: &[Note], f0: &[f64], vowel: &[f64], voice: Voice, fs: f64, dice: &mut Dice) -> Vec<f32> {
    let n = f0.len();
    let mut source = vec![0.0f64; n];
    let (mut phase, mut stretch, mut amp, mut periods, mut env) = (1.0f64, 1.0f64, 1.0f64, 0u64, 0.0f64);
    for s in 0..n {
        let on = f0[s] > 0.0;
        env += (f64::from(u8::from(on)) - env) / (0.004 * fs);
        if env < 1.0e-4 && !on {
            phase = 1.0;
            continue;
        }
        let hz = if on { f0[s] } else { f0[s.saturating_sub(1)].max(100.0) };
        phase += hz * stretch / fs;
        if phase >= 1.0 {
            phase -= 1.0;
            periods += 1;
            stretch = 1.0 + voice.jitter * dice.normal();
            amp = (1.0 + voice.shimmer * dice.normal()) * if periods % 2 == 0 { 1.0 } else { 1.0 - voice.rough };
        }
        // Open over 40 % of the period, closing over the next 16 %.
        let (open, close) = (0.40, 0.16);
        let pulse = if phase < open {
            (PI * phase / open).sin() * PI / open * 0.5
        } else if phase < open + close {
            -(PI / 2.0 * (phase - open) / close).sin() * PI / (2.0 * close)
        } else {
            0.0
        };
        let glottis = if phase < open + close { 1.0 } else { 0.3 };
        source[s] = env * amp * (pulse * 0.05 + voice.breath * glottis * dice.normal() * 0.08);
    }
    let mut hiss = vec![0.0f64; n];
    for note in notes.iter().filter(|n| n.fricative > 0.0) {
        let (a, b) = ((note.start * fs) as usize, (((note.start + note.fricative) * fs) as usize).min(n));
        for (s, h) in hiss.iter_mut().enumerate().take(b).skip(a) {
            *h = dice.normal() * 0.05 * (PI * (s - a) as f64 / (b - a) as f64).sin();
        }
    }
    let mut state = [[0.0f64; 2]; 5];
    let mut diff = [0.0f64; 2];
    let mut x = vec![0.0f32; n];
    for s in 0..n {
        let (v0, w) = (vowel[s].floor() as usize, vowel[s] - vowel[s].floor());
        let v1 = (v0 + 1).min(4);
        let mut y = source[s];
        for k in 0..5 {
            let f = (VOWELS[v0][k] * (1.0 - w) + VOWELS[v1][k] * w) * voice.formants;
            let r = (-PI * BANDWIDTHS[k] / fs).exp();
            let c = 2.0 * r * (TAU * f / fs).cos();
            let o = (1.0 - c + r * r) * y + c * state[k][0] - r * r * state[k][1];
            state[k] = [o, state[k][0]];
            y = o;
        }
        // The fricative high-passed by two differences.
        let h1 = hiss[s] - diff[0];
        diff[0] = hiss[s];
        let h2 = h1 - diff[1];
        diff[1] = h1;
        x[s] = (y + 1.5 * h2) as f32;
    }
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1.0e-9);
    x.iter_mut().for_each(|v| *v *= 0.5 / peak);
    x
}
