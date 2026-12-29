//! Self-oscillation: at the top of the resonance travel every resonant type
//! rings on its own, in tune with the cutoff and at a level, from 110 Hz to
//! 3.5 kHz — the range a filter is played as an instrument over.

use super::*;
use crate::testkit::crossing_hz;

/// A burst to start the ring, then two seconds of silence; the ring's
/// pitch and peak over its last half second.
fn ring(kind: Kind, hz: f32) -> (f64, f64) {
    let mut f = filter(&[(PARAM_TYPE, type_index(kind)), (PARAM_CUTOFF, hz), (PARAM_RESONANCE, 100.0)]);
    let n = 2 * FS as usize;
    let mut input = vec![0.0f32; n];
    for (i, x) in input.iter_mut().take(64).enumerate() {
        *x = if i % 2 == 0 { 0.5 } else { -0.5 };
    }
    let out = render(&mut f, &input, 256);
    let tail = &out[n - n / 4..];
    (crossing_hz(tail, FS), crate::testkit::peak(tail))
}

fn cents(heard: f64, asked: f64) -> f64 {
    1200.0 * (heard / asked).log2()
}

/// The state-variable types ring at the cutoff to within a few cents: the
/// bilinear prewarp puts the undamped pole exactly on it, and the
/// saturator holding the ring moves it very little.
#[test]
fn the_state_variable_types_ring_in_tune() {
    for kind in [Kind::Lp12, Kind::Lp24, Kind::Hp12, Kind::Bp12, Kind::Peak] {
        let mut worst = 0.0f64;
        for hz in [110.0f32, 220.0, 440.0, 880.0, 1_760.0, 3_520.0] {
            let (heard, peak) = ring(kind, hz);
            let off = cents(heard, f64::from(hz));
            println!("{kind:?} {hz:>6} Hz: rings at {heard:8.2} Hz ({off:+.2} cents), {:.1} dBFS", db(peak));
            worst = worst.max(off.abs());
            assert!(peak > 0.05 && peak < 1.5, "{kind:?} at {hz}: peak {peak}");
        }
        assert!(worst < 5.0, "{kind:?} strays {worst:.2} cents");
    }
}

/// The ladder rings too, its half-sample loop delay corrected as the
/// Junos' is, to within a fifth of a semitone across the same range.
#[test]
fn the_ladder_rings_in_tune() {
    for hz in [110.0f32, 220.0, 440.0, 880.0, 1_760.0, 3_520.0] {
        let (heard, peak) = ring(Kind::Ladder, hz);
        let off = cents(heard, f64::from(hz));
        println!("ladder {hz:>6} Hz: rings at {heard:8.2} Hz ({off:+.2} cents), {:.1} dBFS", db(peak));
        assert!(off.abs() < 20.0, "the ladder at {hz} is {off:.1} cents out");
        assert!(peak > 0.02 && peak < 1.5, "ladder at {hz}: peak {peak}");
    }
}

/// Below the knee nothing rings: a resonance of 85 % on a burst is gone
/// within a second.
#[test]
fn below_the_knee_the_ring_dies() {
    for kind in [Kind::Lp12, Kind::Lp24, Kind::Ladder] {
        let mut f = filter(&[(PARAM_TYPE, type_index(kind)), (PARAM_CUTOFF, 440.0), (PARAM_RESONANCE, 85.0)]);
        let mut input = vec![0.0f32; FS as usize];
        input[0] = 1.0;
        let out = render(&mut f, &input, 256);
        let tail = crate::testkit::peak(&out[out.len() - 4_800..]);
        assert!(tail < 1.0e-4, "{kind:?} still rings at {tail}");
    }
}

/// Bounded whatever it is given: the top of the resonance, the top of the
/// drive and a signal four times full scale, every type, for two seconds.
#[test]
fn nothing_runs_away() {
    for &kind in &TYPES {
        let mut f = filter(&[(PARAM_TYPE, type_index(kind)), (PARAM_CUTOFF, 700.0), (PARAM_RESONANCE, 100.0), (PARAM_DRIVE, 24.0)]);
        let input: Vec<f32> = (0..2 * FS as usize).map(|i| 4.0 * crate::noise::white_noise(i as u64) as f32).collect();
        let out = render(&mut f, &input, 512);
        let peak = crate::testkit::peak(&out);
        assert!(out.iter().all(|x| x.is_finite()) && peak < 4.0, "{kind:?} reached {peak}");
    }
}
