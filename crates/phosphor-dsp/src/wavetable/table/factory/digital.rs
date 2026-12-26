//! Digital processes: fewer bits, a lower sample rate, a seeded "random"
//! spectrum, saturation (even and odd), phase distortion, wrap folding,
//! and a resonant peak walking up the series.

use std::f64::consts::{PI, TAU};

use phosphor_plugin::wavetable::Wavetable;

use super::{at_phase, bump, drawn, hash2, saw, series, sweep};
use crate::wavetable::table::build::from_harmonics;

/// A sine with fewer and fewer levels: 64 down to 2, where it is a square.
pub(super) fn bit_steps(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let half = 2f64.powf(6.0 - 5.0 * t) / 2.0;
        ((TAU * phase).sin() * half).round() / half
    })
}

/// A saw held in fewer and fewer steps a cycle — 128 down to 2 — as a
/// sample rate falling toward the note.
pub(super) fn rate_steps(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let steps = 2f64.powf(7.0 - 6.0 * t);
        2.0 * ((phase * steps).floor() / steps) - 1.0
    })
}

/// How many seeded spectra the "Hashed" table moves through.
const HASH_KEYS: u64 = 5;

/// Seeded spectra, one after another: each harmonic's level drawn from a
/// seed under a gentle fall, its phase fixed, the levels gliding from one
/// spectrum to the next across the table. Random to the ear, the same in
/// every build.
pub(super) fn hashed(name: &str, count: usize) -> Wavetable {
    let level = |key: u64, n: usize| (0.15 + 0.85 * hash2(key, n as u64)) / (n as f64).powf(0.8);
    let frames = sweep(count, |t| {
        let at = t * (HASH_KEYS - 1) as f64;
        let key = (at as u64).min(HASH_KEYS - 2);
        let toward = at - key as f64;
        series(|n| at_phase(level(key, n) * (1.0 - toward) + level(key + 1, n) * toward, hash2(99, n as u64)))
    });
    from_harmonics(name, &frames, true)
}

/// A sine driven ever harder into a smooth clipper, from clean to nearly a
/// square: the odd harmonics of saturation.
pub(super) fn tanh_drive(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let drive = 1.0 + 19.0 * t;
        (drive * (TAU * phase).sin()).tanh() / drive.tanh()
    })
}

/// The same with the clipper leaning to one side, as a diode does: even
/// harmonics join the odd.
pub(super) fn diode(name: &str, count: usize) -> Wavetable {
    const LEAN: f64 = 0.4;
    drawn(name, count, |t, phase| {
        let drive = 1.0 + 11.0 * t;
        (drive * ((TAU * phase).sin() + LEAN)).tanh() - (drive * LEAN).tanh()
    })
}

/// Phase distortion's saw: a cosine read through a phase that rushes the
/// first half of the cycle into a shrinking part of it, 50 % to 2 %.
pub(super) fn pd_saw(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let knee = 0.5 - 0.48 * t;
        let bent = if phase < knee { 0.5 * phase / knee } else { 0.5 + 0.5 * (phase - knee) / (1.0 - knee) };
        -(TAU * bent).cos()
    })
}

/// Phase distortion's square: each half cycle a half cosine that swings
/// sooner and sooner and then holds, from a sine-like wave to a square.
pub(super) fn pd_square(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let swing = 1.0 - 0.95 * t;
        let within = (phase * 2.0).fract();
        let half = (PI * (within / swing).min(1.0)).cos();
        if phase < 0.5 { half } else { -half }
    })
}

/// A triangle driven past the rails and wrapped back, again and again:
/// harder edges than the sine folder.
pub(super) fn wrap_fold(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        // A triangle in a sine's phase: 0 at the start, 1 a quarter in.
        let triangle = 4.0 * ((phase - 0.25).rem_euclid(1.0) - 0.5).abs() - 1.0;
        let x = (1.0 + 5.0 * t) * triangle;
        ((x + 1.0).rem_euclid(4.0) - 2.0).abs() - 1.0
    })
}

/// A saw with a resonant peak walking up it, from the second harmonic to
/// the sixteenth — the peak a band of harmonics rather than one, so the
/// walk is smooth. It stops at the sixteenth: a loud narrow peak higher
/// than that sits at the top of a pyramid level on middle notes, where the
/// reader's leak is worst (−84 dB measured at the thirty-second, against
/// the −85 dB every table keeps).
pub(super) fn peak_walk(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let centre = 2.0 * 8f64.powf(t);
        series(|n| saw(n) * (0.3 + 3.0 * bump(n, centre, 0.25)))
    });
    from_harmonics(name, &frames, true)
}
