//! Synthesized drums at frames the test knows, so a detector can be graded
//! against the truth rather than against itself.
//!
//! The voices are built to be the hard version of each drum: the kick has a
//! beater click that reaches the snare band, the snare has a 190 Hz body that
//! reaches the kick band, and the hats are noise. A band that picks the right
//! hits out of this picks them out of the easy cases too.

use std::f64::consts::FRAC_1_SQRT_2;

use phosphor_dsp::filter::{Svf, SvfCoeffs};
use phosphor_plugin::sample::SamplePcm;

pub const SR: f32 = 48_000.0;

/// A steady sine, for the filter tests.
pub fn sine(hz: f32, seconds: f32, rate: f32) -> SamplePcm {
    let n = (seconds * rate) as usize;
    let data = (0..n)
        .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate).sin())
        .collect();
    SamplePcm { data, channels: 1, sample_rate: rate }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drum {
    Kick,
    Snare,
    Hat,
}

/// Deterministic white noise in -1..1: the same break every run.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Add one drum into `out` starting at `at`, scaled by `gain`.
fn strike(out: &mut [f32], at: usize, drum: Drum, gain: f32, rate: f32, noise: &mut Noise) {
    let sr = f64::from(rate);
    // The snare's wires darkened above 6 kHz; the hat is two sections of
    // high pass at 7 kHz, which is where a real hat's energy lives.
    let wires = SvfCoeffs::new(6_000.0, FRAC_1_SQRT_2, sr);
    let shimmer = SvfCoeffs::new(7_000.0, FRAC_1_SQRT_2, sr);
    let (mut f1, mut f2) = (Svf::new(), Svf::new());
    let mut phase = 0.0f32;
    for (i, sample) in out.iter_mut().enumerate().skip(at) {
        let t = (i - at) as f32 / rate;
        let s = match drum {
            Drum::Kick => {
                if t > 0.4 {
                    break;
                }
                // Pitch falls 160 → 50 Hz over 30 ms, the shape every kick has.
                let hz = 50.0 + 110.0 * (-t / 0.012).exp();
                phase += std::f32::consts::TAU * hz / rate;
                // The beater: a millisecond of noise, which is what reaches
                // the snare's band.
                let click = if t < 0.001 { 0.2 * noise.next() } else { 0.0 };
                0.9 * phase.sin() * (-t / 0.15).exp() + click
            }
            Drum::Snare => {
                if t > 0.3 {
                    break;
                }
                phase += std::f32::consts::TAU * 190.0 / rate;
                let wire = f1.tick_with(f64::from(noise.next()), wires).0 as f32;
                0.35 * phase.sin() * (-t / 0.05).exp() + 0.6 * wire * (-t / 0.08).exp()
            }
            Drum::Hat => {
                if t > 0.08 {
                    break;
                }
                let once = f1.tick_with(f64::from(noise.next()), shimmer).2;
                0.4 * f2.tick_with(once, shimmer).2 as f32 * (-t / 0.02).exp()
            }
        };
        *sample += s * gain;
    }
}

/// A one-bar boom-bap pattern at 90 BPM, sixteenth steps: which drums hit on
/// which step. Steps 3, 10 and 14 are hats alone, 7 and 10 carry a kick
/// the snare never shares, and the snares land on the backbeat.
pub const PATTERN: &[(usize, &[Drum])] = &[
    (0, &[Drum::Kick, Drum::Hat]),
    (2, &[Drum::Hat]),
    (4, &[Drum::Snare, Drum::Hat]),
    (6, &[Drum::Hat]),
    (7, &[Drum::Kick]),
    (8, &[Drum::Hat]),
    (10, &[Drum::Kick, Drum::Hat]),
    (12, &[Drum::Snare, Drum::Hat]),
    (14, &[Drum::Hat]),
];

/// Frames per sixteenth at 90 BPM.
pub fn step_frames(rate: f32) -> usize {
    (rate * 60.0 / 90.0 / 4.0) as usize
}

/// Silence before the first hit, so a detector has to find the start rather
/// than being handed it at frame zero.
pub fn lead_frames(rate: f32) -> usize {
    (rate * 0.1) as usize
}

/// The pattern rendered, with the frame each step lands on. One bar plus a
/// tail for the last hits to ring out.
pub fn boom_bap(rate: f32) -> (SamplePcm, Vec<(usize, &'static [Drum])>) {
    let step = step_frames(rate);
    let lead = lead_frames(rate);
    let mut out = vec![0.0f32; lead + step * 16 + (rate * 0.4) as usize];
    let mut noise = Noise(0x1234_5678);
    let mut hits = Vec::new();
    for &(index, drums) in PATTERN {
        let at = lead + index * step;
        for &drum in drums {
            strike(&mut out, at, drum, 1.0, rate, &mut noise);
        }
        hits.push((at, drums));
    }
    (SamplePcm { data: out, channels: 1, sample_rate: rate }, hits)
}

/// The pattern played `bars` times at `bpm`, cut to exactly that many bars
/// and starting on its first hit — a loop the way a sample pack ships one.
pub fn loop_at(bpm: f64, bars: usize, rate: f32) -> SamplePcm {
    let step = f64::from(rate) * 60.0 / bpm / 4.0;
    let mut out = vec![0.0f32; (step * 16.0 * bars as f64).round() as usize];
    let mut noise = Noise(0x1234_5678);
    for bar in 0..bars {
        for &(index, drums) in PATTERN {
            let at = ((bar * 16 + index) as f64 * step).round() as usize;
            for &drum in drums {
                strike(&mut out, at, drum, 1.0, rate, &mut noise);
            }
        }
    }
    SamplePcm { data: out, channels: 1, sample_rate: rate }
}

/// The frames of the steps that carry `drum`.
pub fn frames_with(hits: &[(usize, &[Drum])], drum: Drum) -> Vec<usize> {
    hits.iter().filter(|(_, d)| d.contains(&drum)).map(|&(f, _)| f).collect()
}

/// `pcm` with white noise mixed under it, `snr_db` below the recording's
/// own mean level: the hiss of a cheap interface, a room, a tape.
pub fn with_noise(pcm: &SamplePcm, snr_db: f32) -> SamplePcm {
    let power = pcm.data.iter().map(|s| s * s).sum::<f32>() / pcm.data.len().max(1) as f32;
    // White noise in -1..1 has a mean square of a third.
    let gain = (power / 10f32.powf(snr_db / 10.0) * 3.0).sqrt();
    let mut noise = Noise(0x2545_f491);
    let data = pcm.data.iter().map(|s| s + gain * noise.next()).collect();
    SamplePcm { data, ..pcm.clone() }
}

/// How a chord progression is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voicing {
    /// Each chord held into the next at the same level, no gap: a pad, an
    /// organ. The notes the two share carry straight on.
    Legato,
    /// Each chord plucked and left to ring down: a guitar, a harp.
    Plucked,
    /// Each chord struck afresh, its notes stopping just before the next:
    /// a piano played in time.
    Restruck,
}

/// C, Am, F, G, Em, Dm — the notes of each, MIDI.
pub const PROGRESSION: [[u8; 3]; 6] = [[60, 64, 67], [57, 60, 64], [53, 57, 60], [55, 59, 62], [52, 55, 59], [50, 53, 57]];

/// The progression, a chord every half second after a tenth of silence,
/// played `voicing` — and the frame each chord begins.
pub fn chords(rate: f32, voicing: Voicing) -> (SamplePcm, Vec<usize>) {
    let lead = lead_frames(rate);
    let each = (rate * 0.5) as usize;
    let mut out = vec![0.0f32; lead + each * PROGRESSION.len() + (rate * 0.3) as usize];
    let mut starts = Vec::new();
    for (i, chord) in PROGRESSION.iter().enumerate() {
        let at = lead + i * each;
        starts.push(at);
        let length = match voicing {
            Voicing::Restruck => each - (rate * 0.02) as usize,
            _ => each,
        };
        for &note in chord {
            let hz = 440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0);
            // Held legato, every note keeps the one phase the whole way, so
            // a note the next chord keeps carries on unbroken, as on an
            // organ; one it drops is let go over 10 ms rather than cut.
            let legato = voicing == Voicing::Legato;
            let phase0 = if legato { std::f32::consts::TAU * hz * (at - lead) as f32 / rate } else { 0.0 };
            let kept = legato && PROGRESSION.get(i + 1).is_some_and(|next| next.contains(&note));
            // A legato note that was not already sounding speaks over 5 ms,
            // as an organ's key does: the music has no corner of its own.
            let carried = legato && i > 0 && PROGRESSION[i - 1].contains(&note);
            let release = (rate * 0.01) as usize;
            let attack = (rate * 0.005) as usize;
            for n in 0..length.min(out.len() - at) {
                let t = n as f32 / rate;
                let tail = if kept { 1.0 } else { ((length - n) as f32 / release as f32).min(1.0) };
                let tail = if legato && !carried { tail * (n as f32 / attack as f32).min(1.0) } else { tail };
                let envelope = tail * match voicing {
                    Voicing::Legato => 1.0,
                    Voicing::Plucked => (-t / 0.25).exp(),
                    Voicing::Restruck => (-t / 0.6).exp() * (1.0 - (-t / 0.002).exp()),
                };
                let tone: f32 = (1..=6)
                    .map(|h| (phase0 * h as f32 + std::f32::consts::TAU * hz * h as f32 * t).sin() / h as f32)
                    .sum();
                out[at + n] += 0.1 * envelope * tone;
            }
        }
    }
    (SamplePcm { data: out, channels: 1, sample_rate: rate }, starts)
}

// ── The engine, as the app ships pads to it ──

/// The audio thread's block size the engine is run at here.
pub const BLOCK: usize = 512;

/// The sampler engine holding pads `pads` of `state` exactly as the app
/// would send them, at `rate`.
pub fn engine_for(state: &crate::sampler::SamplerState, pads: std::ops::Range<usize>, rate: f32) -> phosphor_dsp::sampler::Sampler {
    use phosphor_plugin::Plugin;
    let mut engine = phosphor_dsp::sampler::Sampler::new();
    engine.init(f64::from(rate), BLOCK);
    for pad in pads {
        if let Some(shipped) = state.engine_pad(pad) {
            engine.set_sampler_pad(pad as u8, &shipped.config, &shipped.layers);
        }
    }
    engine
}

/// `frames` of the engine's left output, with each `(frame, note)` struck
/// at full velocity in turn.
pub fn play(engine: &mut phosphor_dsp::sampler::Sampler, strikes: &[(usize, u8)], frames: usize) -> Vec<f32> {
    use phosphor_plugin::{MidiEvent, Plugin};
    let mut out = Vec::with_capacity(frames);
    let mut at = 0;
    while at < frames {
        let n = BLOCK.min(frames - at);
        let events: Vec<MidiEvent> = strikes
            .iter()
            .filter(|&&(f, _)| (at..at + n).contains(&f))
            .map(|&(f, note)| MidiEvent { sample_offset: (f - at) as u32, status: 0x90, data1: note, data2: 127 })
            .collect();
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        engine.process(&[], &mut [&mut l[..], &mut r[..]], &events);
        out.extend_from_slice(&l);
        at += n;
    }
    out
}

/// How alike two stretches of sound are, whatever their level: 1.0 is the
/// same shape.
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    dot / (norm(a) * norm(b)).max(1e-12)
}

/// A slice as the engine's output stage hands it on: through its DC
/// blocker, a one-pole high pass at 10 Hz. At a kick's 50 Hz that is an
/// 11° phase shift — enough on its own to hold a raw comparison under
/// 0.99 — so a reference goes through the same pole.
pub fn as_the_engine_hears(slice: &[f32], rate: f32) -> Vec<f32> {
    let r = 1.0 - std::f32::consts::TAU * 10.0 / rate;
    let (mut x1, mut y1) = (0.0f32, 0.0f32);
    slice
        .iter()
        .map(|&x| {
            y1 = x - x1 + r * y1;
            x1 = x;
            y1
        })
        .collect()
}

/// A single drum hit at `at` in a buffer of `len` frames, at `gain`.
pub fn one_hit(drum: Drum, at: usize, len: usize, gain: f32, rate: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; len];
    strike(&mut out, at, drum, gain, rate, &mut Noise(0x9e37_79b9));
    out
}
