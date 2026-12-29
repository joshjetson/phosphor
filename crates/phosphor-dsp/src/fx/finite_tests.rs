//! One bad sample is one bad moment, never the rest of the song.
//!
//! A NaN let into an effect with memory used to stay there: every sample
//! after it NaN, and the master's safety limiter, given a NaN, silences the
//! whole mix. Every effect with memory built in this push, and the delay
//! and the vintage sampler before them, takes a bad sample as silence at
//! the door. Each is held here
//! to it: a NaN (and an infinity) at sample 100, then a clean sine, and
//! everything from the next block on is a number.

use std::f64::consts::TAU;

const FS: f64 = 48_000.0;
const BLOCK: usize = 256;

/// A clean sine with a NaN at sample 100 and an infinity at 300.
fn poisoned() -> Vec<f32> {
    let mut x: Vec<f32> = (0..FS as usize).map(|i| (0.5 * (TAU * 220.0 * i as f64 / FS).sin()) as f32).collect();
    x[100] = f32::NAN;
    x[300] = f32::INFINITY;
    x
}

/// Run `process` over the poisoned signal in blocks; answer how many
/// samples after the second block are not numbers.
fn bad_after(mut process: impl FnMut(&mut [f32], &mut [f32])) -> usize {
    let input = poisoned();
    let mut bad = 0;
    for (b, chunk) in input.chunks(BLOCK).enumerate() {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        process(&mut l, &mut r);
        if b >= 2 {
            bad += l.iter().chain(&r).filter(|v| !v.is_finite()).count();
        }
    }
    bad
}

#[test]
fn the_filter_plays_on_after_a_bad_sample() {
    let mut f = super::filter::Filter::new(FS);
    f.set_param_natural(super::filter::PARAM_CUTOFF, 800.0);
    f.set_param_natural(super::filter::PARAM_RESONANCE, 70.0);
    f.snap();
    let transport = phosphor_plugin::TransportInfo::default();
    assert_eq!(bad_after(|l, r| f.process(l, r, &transport, None)), 0);
}

#[test]
fn the_saturator_plays_on_after_a_bad_sample() {
    let mut s = super::saturator::Saturator::new(FS);
    s.set_param_natural(super::saturator::PARAM_RATE, 12_000.0);
    s.set_param_natural(super::saturator::PARAM_MIX, 50.0);
    s.snap();
    assert_eq!(bad_after(|l, r| s.process(l, r)), 0);
}

#[test]
fn the_vintage_sampler_plays_on_after_a_bad_sample() {
    let mut v = super::vintage_sampler::VintageSampler::new(FS);
    assert_eq!(bad_after(|l, r| v.process(l, r)), 0);
}

#[test]
fn the_delay_plays_on_after_a_bad_sample() {
    let mut d = super::delay::Delay::new(FS);
    d.set_param_natural(super::delay::PARAM_FEEDBACK, 60.0);
    d.snap();
    assert_eq!(bad_after(|l, r| d.process(l, r, 120.0)), 0);
}

#[test]
fn the_gate_plays_on_after_a_bad_sample() {
    let mut g = super::gate::Gate::new(FS);
    g.set_param_natural(super::gate::PARAM_HIGH_PASS, 100.0);
    g.snap();
    assert_eq!(bad_after(|l, r| g.process(l, r, None)), 0);
}

#[test]
fn the_utility_plays_on_after_a_bad_sample() {
    let mut u = super::utility::Utility::new(FS);
    u.set_param_natural(super::utility::PARAM_DC, 1.0);
    u.set_param_natural(super::utility::PARAM_BASS_MONO, 1.0);
    u.snap();
    assert_eq!(bad_after(|l, r| u.process(l, r)), 0);
}
