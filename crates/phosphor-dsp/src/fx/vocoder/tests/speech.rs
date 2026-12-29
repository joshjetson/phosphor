//! A synthetic sentence: formant vowels on a falling glottal pitch, noise
//! fricatives and stop bursts, the same samples every run — speech enough
//! to measure a vocoder by, with no recording in the repository.
//!
//! The vowels are a band-limited glottal pulse (a saw, tilted down 6 dB an
//! octave) through three formant resonators at the textbook formants of an
//! adult male (Peterson and Barney); the fricatives are noise shaped as
//! /s/ (above 5 kHz), /ʃ/ (around 2.8 kHz) and /f/ (broad and weak); a
//! stop is a short silence and an 8 ms burst. Formants glide 30 ms into
//! each vowel and every segment fades in and out over 12 ms.

use super::FS;
use crate::blit::BlitOsc;
use crate::filter::{OnePole, Svf, SvfCoeffs};
use crate::noise::Noise;

#[derive(Debug, Clone, Copy)]
enum Sound {
    Vowel([f64; 3]),
    Fricative { hz: f64, q: f64, high: bool, level: f64 },
    Stop,
    Silence,
}

const A: Sound = Sound::Vowel([730.0, 1_090.0, 2_440.0]);
const I: Sound = Sound::Vowel([270.0, 2_290.0, 3_010.0]);
const U: Sound = Sound::Vowel([300.0, 870.0, 2_240.0]);
const E: Sound = Sound::Vowel([530.0, 1_840.0, 2_480.0]);
const O: Sound = Sound::Vowel([570.0, 840.0, 2_410.0]);
const S: Sound = Sound::Fricative { hz: 5_500.0, q: 0.7, high: true, level: 0.35 };
const SH: Sound = Sound::Fricative { hz: 2_800.0, q: 2.0, high: false, level: 0.35 };
const F: Sound = Sound::Fricative { hz: 1_800.0, q: 0.6, high: true, level: 0.12 };

/// The sentence: "see to a shoe, fe — so to a", near enough.
const SENTENCE: [(Sound, f64); 16] = [
    (Sound::Silence, 0.10),
    (S, 0.12),
    (I, 0.20),
    (Sound::Stop, 0.06),
    (U, 0.18),
    (A, 0.22),
    (SH, 0.14),
    (U, 0.20),
    (F, 0.10),
    (E, 0.22),
    (Sound::Silence, 0.08),
    (S, 0.10),
    (O, 0.25),
    (Sound::Stop, 0.05),
    (A, 0.24),
    (Sound::Silence, 0.12),
];

/// The sentence at [`FS`], peaking near −6 dBFS.
pub(super) fn sentence() -> Vec<f32> {
    let mut out = Vec::new();
    let mut glottis = BlitOsc::new(FS);
    let mut tilt = OnePole::default();
    let tilt_a = OnePole::coefficient(300.0, FS);
    let mut noise = Noise::new(0x005b_eec4);
    let mut formants = [Svf::new(); 3];
    let mut shaper = Svf::new();
    let mut previous = [500.0, 1_500.0, 2_500.0];
    let total: f64 = SENTENCE.iter().map(|(_, d)| d).sum();
    let mut elapsed = 0.0;
    for &(sound, seconds) in &SENTENCE {
        let frames = (seconds * FS) as usize;
        let fade = (0.012 * FS) as usize;
        let glide = (0.030 * FS) as usize;
        for n in 0..frames {
            let t = elapsed + n as f64 / FS;
            // The pitch falls from 130 to 100 Hz over the sentence.
            let f0 = 130.0 - 30.0 * t / total;
            let envelope = (n.min(frames - n) as f64 / fade as f64).min(1.0);
            let x = match sound {
                Sound::Vowel(target) => {
                    let w = (n as f64 / glide as f64).min(1.0);
                    let pulse = tilt.low(glottis.tick(f0).0, tilt_a);
                    let mut y = 0.0;
                    for (k, state) in formants.iter_mut().enumerate() {
                        let hz = previous[k] + w * (target[k] - previous[k]);
                        // Wider and quieter up the formants, as a voice's are.
                        let q = [8.0, 10.0, 12.0][k];
                        y += [1.0, 0.5, 0.25][k] * state.tick_with(pulse, SvfCoeffs::new(hz, q, FS)).1;
                    }
                    1.6 * y
                }
                Sound::Fricative { hz, q, high, level } => {
                    let (_, band, hp) = shaper.tick_with(noise.tick(), SvfCoeffs::new(hz, q, FS));
                    level * if high { hp } else { band }
                }
                Sound::Stop => {
                    let burst = (0.040 * FS) as usize..(0.048 * FS) as usize;
                    if burst.contains(&n) {
                        0.4 * shaper.tick_with(noise.tick(), SvfCoeffs::new(3_000.0, 1.0, FS)).1
                    } else {
                        0.0
                    }
                }
                Sound::Silence => 0.0,
            };
            out.push((x * envelope) as f32);
        }
        if let Sound::Vowel(target) = sound {
            previous = target;
        }
        elapsed += seconds;
    }
    let peak = crate::testkit::peak(&out).max(1e-9);
    let scale = (0.5 / peak) as f32;
    out.iter_mut().for_each(|x| *x *= scale);
    out
}
