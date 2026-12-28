//! Test 1: the pitch lands on the note — every semitone from an octave
//! down to an octave up and the half-semitones either side of none, from a
//! low E to 3 kHz, and each harmonic of a saw.
//!
//! The meter is the parabolic peak of a 65 536-point Hann spectrum near the
//! wanted partial (see `meter`). The target is one cent; the stretcher's
//! own transpose measured 43 cents sharp on the low E an octave down, which
//! this would fail.

use super::meter::{cents, peak_hz, power, N};
use super::*;

/// The shifts measured: every semitone across the range, and the cents
/// either side of none.
fn shifts() -> Vec<(f32, f32)> {
    let mut all: Vec<(f32, f32)> = (-12..=12).map(|s| (s as f32, 0.0)).collect();
    all.extend([(0.0, 50.0), (0.0, -50.0), (5.0, 50.0), (-7.0, -50.0)]);
    all
}

/// A mode's worst pitch error in cents over every shift, on a sine at `hz`.
pub(super) fn worst_error(mode: Mode, hz: f64) -> f64 {
    let mut worst = 0.0f64;
    for (semi, cent) in shifts() {
        let index = Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32;
        let mut p = shifter(FS, &[(PARAM_MODE, index), (PARAM_SEMI, semi), (PARAM_CENTS, cent)]);
        let frames = p.latency() + N + FS as usize / 2;
        let y = mono(&mut p, &sine(hz, 0.4, frames, FS), 512);
        let want = hz * (f64::from(semi) / 12.0 + f64::from(cent) / 1200.0).exp2();
        let error = cents(peak_hz(&power(&y), want, FS), want);
        worst = if error.abs() > worst.abs() { error } else { worst };
        assert!(error.abs() <= 1.0, "{mode:?}: {hz} Hz shifted {semi:+} st {cent:+} c lands {error:+.2} cents off");
    }
    println!("{mode:?} at {hz} Hz: worst {worst:+.3} cents over {} shifts", shifts().len());
    worst
}

/// **No drift over seconds.** The spectrum's peak is good to a fraction of
/// a cent; the time between the first and last zero crossing over five
/// seconds is good to a hundredth of one, and it is what would show a join
/// that leaned the same way every time (as a margin inside the search's
/// peak once did: 1.4 cents on a low tone an octave down).
pub(super) fn no_drift(mode: Mode) {
    let index = Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32;
    for (hz, semi, cent) in [(110.0, -12.0f32, 0.0f32), (82.41, -11.0, 0.0), (440.0, 7.0, 0.0), (3_000.0, 0.0, -50.0)] {
        let mut p = shifter(FS, &[(PARAM_MODE, index), (PARAM_SEMI, semi), (PARAM_CENTS, cent)]);
        let frames = p.latency() + 4 * N + FS as usize / 2;
        let y = mono(&mut p, &sine(hz, 0.4, frames, FS), 512);
        let want = hz * (f64::from(semi) / 12.0 + f64::from(cent) / 1200.0).exp2();
        let drift = cents(crate::testkit::crossing_hz(&y[y.len() - 4 * N..], FS), want);
        println!("{mode:?} {hz} Hz {semi:+} st {cent:+} c: {drift:+.4} cents over five seconds");
        assert!(drift.abs() < 0.02, "{mode:?}: {hz} Hz {semi:+} st {cent:+} c drifts {drift:+.4} cents");
    }
}

#[test]
fn tape_does_not_drift() {
    no_drift(Mode::Tape);
}

#[test]
fn tape_lands_on_the_note_at_a_low_e() {
    worst_error(Mode::Tape, 82.41);
}

#[test]
fn tape_lands_on_the_note_at_110() {
    worst_error(Mode::Tape, 110.0);
}

#[test]
fn tape_lands_on_the_note_at_440() {
    worst_error(Mode::Tape, 440.0);
}

#[test]
fn tape_lands_on_the_note_at_3k() {
    worst_error(Mode::Tape, 3_000.0);
}

/// A 30-harmonic saw at 110 Hz shifted up a whole tone and down a fifth:
/// every harmonic from the second to the twentieth lands within a cent,
/// as the fundamental does — the stretcher's own transpose had the
/// fundamental 18 cents sharp with the upper harmonics right.
pub(super) fn saw_harmonics(mode: Mode) {
    let index = Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32;
    for semi in [2.0f32, -7.0] {
        let mut p = shifter(FS, &[(PARAM_MODE, index), (PARAM_SEMI, semi)]);
        let frames = p.latency() + N + FS as usize / 2;
        let saw: Vec<f32> = (0..frames)
            .map(|i| (1..=30).map(|h| (TAU * 110.0 * f64::from(h) * i as f64 / FS).sin() / f64::from(h)).sum::<f64>() as f32 * 0.25)
            .collect();
        let spectrum = power(&mono(&mut p, &saw, 512));
        let ratio = (f64::from(semi) / 12.0).exp2();
        let errors: Vec<f64> = (1..=20).map(|h| cents(peak_hz(&spectrum, 110.0 * f64::from(h) * ratio, FS), 110.0 * f64::from(h) * ratio)).collect();
        let worst = errors.iter().copied().fold(0.0f64, |a, e| if e.abs() > a.abs() { e } else { a });
        println!("{mode:?} saw {semi:+} st: worst harmonic {worst:+.3} cents");
        for (h, e) in errors.iter().enumerate() {
            assert!(e.abs() <= 1.0, "{mode:?} saw {semi:+}: harmonic {} is {e:+.2} cents off", h + 1);
        }
    }
}

#[test]
fn tape_lands_every_harmonic_of_a_saw() {
    saw_harmonics(Mode::Tape);
}
