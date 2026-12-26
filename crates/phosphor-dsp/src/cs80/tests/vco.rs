//! The oscillator and the waveshaper, measured.

use super::super::vco::{Shapes, Vco};
use super::*;
use crate::testkit::{crossing_hz, tone_amplitude};

const PULSE: Shapes = Shapes { saw: false, square: true };

/// The pulse's duty, from its high samples, at 100 Hz.
fn duty_of(duty: f64) -> f64 {
    let mut vco = Vco::new(0.0);
    let dt = 100.0 / RATE;
    let samples: Vec<f64> = (0..48_000).map(|_| vco.tick(dt, duty, PULSE).0).collect();
    let (low, high) = samples.iter().fold((f64::MAX, f64::MIN), |(l, h), &s| (l.min(s), h.max(s)));
    let middle = 0.5 * (low + high);
    samples.iter().filter(|&&s| s > middle).count() as f64 / samples.len() as f64
}

#[test]
fn the_pulse_runs_from_square_to_ninety_percent() {
    assert!((duty_of(0.5) - 0.5).abs() < 0.002);
    assert!((duty_of(0.9) - 0.9).abs() < 0.002);
}

/// The pulse's average is taken off, as its coupling capacitor does.
#[test]
fn the_pulse_carries_no_direct_current() {
    let mut vco = Vco::new(0.0);
    let dt = 100.0 / RATE;
    let mean = (0..48_000).map(|_| vco.tick(dt, 0.9, PULSE).0).sum::<f64>() / 48_000.0;
    assert!(mean.abs() < 1e-3, "{mean}");
}

/// The shaped sine: about one percent of third harmonic, nothing even.
#[test]
fn the_sine_is_nearly_pure() {
    let mut vco = Vco::new(0.0);
    let dt = 200.0 / RATE;
    let sine: Vec<f32> = (0..48_000).map(|_| vco.tick(dt, 0.5, PULSE).1 as f32).collect();
    let first = tone_amplitude(&sine, 200.0, RATE);
    let third = tone_amplitude(&sine, 600.0, RATE) / first;
    let second = tone_amplitude(&sine, 400.0, RATE) / first;
    assert!((0.003..0.03).contains(&third), "third harmonic {third}");
    assert!(second < 1e-3, "second harmonic {second}");
}

/// A footage is an exact ratio: 5⅓' sounds a fifth above 8'.
#[test]
fn the_footages_sound_their_ratios() {
    let sine_only = |feet: usize| {
        let mut p = still();
        p[P_MIX] = 0.0;
        p[ch(0, C_VCF_LEVEL)] = 0.0;
        p[ch(0, C_SINE)] = 1.0;
        p[ch(0, C_FEET)] = crate::switch::knob_for(feet, 6);
        let out = note(p, 57, 100, 1.0, 1.0);
        crossing_hz(&out[9_600..], RATE)
    };
    let eight = sine_only(1);
    assert!((eight - 220.0).abs() < 0.1, "{eight}");
    assert!((sine_only(2) / eight - 1.5).abs() < 1e-4);
    assert!((sine_only(0) / eight - 0.5).abs() < 1e-4);
}
