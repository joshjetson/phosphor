//! Voices: a glottal saw's harmonics lifted by three formants, moving
//! through the vowels A E I O U at a low and a high pitch, and a mouth
//! opening and closing on one formant.
//!
//! The vowels are the formant filter's own (`wavetable::formant`, Peterson
//! and Barney's published averages), so a table and the filter say the
//! same vowel.

use phosphor_plugin::wavetable::Wavetable;

use super::{saw, series, sweep};
use crate::wavetable::formant::{bands, damping, MORPH_SPAN};
use crate::wavetable::table::build::{from_harmonics, Harmonics};

/// How sharp the formants stand, on the formant filter's scale (0..1).
const SHARPNESS: f64 = 0.4;

/// A two-pole band-pass's level at `hz`, centred on `centre`: 1 there,
/// falling away either side.
fn formant(hz: f64, centre: f64, q: f64) -> f64 {
    let off = hz / centre - centre / hz;
    1.0 / (1.0 + q * q * off * off).sqrt()
}

/// A voice at `pitch` hertz through `formants` (centre, gain): each
/// harmonic of the saw lifted by the three bands at its frequency.
fn voiced(pitch: f64, formants: &[(f64, f64)]) -> Harmonics {
    let q = 1.0 / damping(SHARPNESS);
    series(|n| {
        let hz = pitch * n as f64;
        saw(n) * formants.iter().map(|&(centre, gain)| gain * formant(hz, centre, q)).sum::<f64>()
    })
}

/// A voice at `pitch` hertz moving through the five vowels.
fn vowel_sweep(name: &str, count: usize, pitch: f64) -> Wavetable {
    let frames = sweep(count, |t| voiced(pitch, &bands(t * MORPH_SPAN)));
    from_harmonics(name, &frames, true)
}

/// A low voice (110 Hz) through A E I O U.
pub(super) fn vowels(name: &str, count: usize) -> Wavetable {
    vowel_sweep(name, count, 110.0)
}

/// A high voice (330 Hz): the same vowels on fewer, wider-spaced
/// harmonics.
pub(super) fn vowels_high(name: &str, count: usize) -> Wavetable {
    vowel_sweep(name, count, 330.0)
}

/// A mouth opening: the first formant held, the second rising from 800 Hz
/// to 2400 Hz — the "wow" of a talk box.
pub(super) fn talk(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| voiced(110.0, &[(500.0, 1.0), (800.0 * 3f64.powf(t), 0.5)]));
    from_harmonics(name, &frames, true)
}
