//! The tables hold what they promise ([`pyramid`]), and playing them does
//! not alias or step ([`playing`]).

mod playing;
mod pyramid;

use phosphor_plugin::wavetable::Wavetable;
use rustfft::num_complex::Complex;

use super::build::{Harmonics, SILENCE};
use super::read::{read, Band, Frames, Lanes};

/// One read, its lanes made for the band on the spot.
fn play(table: &Wavetable, band: Band, frames: Frames, phase: u32) -> f32 {
    read(table, &Lanes::new(table, band), frames, phase)
}

/// The falling saw the tests play: every harmonic at `1/n`.
fn saw() -> Harmonics {
    let mut h = SILENCE;
    for (n, slot) in h.iter_mut().enumerate().skip(1) {
        *slot = Complex::new(0.0, -1.0 / n as f64);
    }
    h
}

/// A deterministic spread of `count` phases across the cycle.
fn phases(count: usize) -> impl Iterator<Item = u32> {
    (0..count as u64).map(|seed| ((crate::noise::white_noise(seed) * 0.5 + 0.5) * 4_294_967_295.0) as u32)
}

/// How far `got` is from `want`, as the error's power under the signal's.
fn error_db(got: &[f32], want: &[f64]) -> f64 {
    let (mut err, mut sig) = (0.0f64, 0.0f64);
    for (&g, &w) in got.iter().zip(want) {
        err += (f64::from(g) - w).powi(2);
        sig += w * w;
    }
    10.0 * (err.max(1e-300) / sig).log10()
}

fn midi_hz(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}
