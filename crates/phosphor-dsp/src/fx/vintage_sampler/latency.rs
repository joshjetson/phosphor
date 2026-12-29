//! The delay the sampler declares is the delay its converter has: what a
//! cross-correlation measures, less the two 6-pole filters' and the hold's
//! own, at three rates and three bandwidths.

use super::*;

/// Where `out` lines up with `input`, to a fraction of a sample: the peak
/// of the cross-correlation, read between samples by a parabola.
fn measured_lag(input: &[f32], out: &[f32]) -> f64 {
    let c = |lag: usize| -> f64 { input.iter().zip(&out[lag..]).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum() };
    let best = (1..63).max_by(|&a, &b| c(a).total_cmp(&c(b))).unwrap();
    let (y0, y1, y2) = (c(best - 1), c(best), c(best + 1));
    best as f64 + 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2)
}

/// Low-passed noise, its energy well under every bandwidth, so the
/// filters' delay is their delay at rest.
fn low_noise(n: usize) -> Vec<f32> {
    let mut z = 0.0;
    (0..n)
        .map(|i| {
            z += 0.02 * (white_noise(i as u64 * 7 + 3) - z);
            (0.05 * z) as f32
        })
        .collect()
}

/// **Bypassed, it keeps its delay**: once the switch lands, the input held
/// back by exactly [`LATENCY`], to the bit.
#[test]
fn a_bypassed_sampler_keeps_its_delay() {
    let input = low_noise(20_000);
    let mut s = super::tests::quiet(48_000.0, &[]);
    s.set_bypassed(true);
    s.snap();
    let out = super::tests::render(&mut s, &input);
    for i in LATENCY..input.len() {
        assert_eq!(out[i].to_bits(), input[i - LATENCY].to_bits(), "sample {i}");
    }
}

#[test]
fn the_declared_delay_is_the_converters() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for bandwidth in [6_000.0, 10_000.0, 19_200.0] {
            let input = low_noise(65_536);
            let mut s = super::tests::quiet(fs, &[(PARAM_BANDWIDTH_HZ, bandwidth as f32)]);
            let out = super::tests::render(&mut s, &input);
            let lag = measured_lag(&input[..input.len() - 64], &out);
            // A 6-pole Butterworth's delay at rest is (2 sin 15° + 2 sin 45°
            // + 2 sin 75°) / ωc; two of them, and half a clock period held.
            let six_pole = 2.0 * (15.0f64.to_radians().sin() + 45.0f64.to_radians().sin() + 75.0f64.to_radians().sin()) / (std::f64::consts::TAU * bandwidth);
            let tone = (2.0 * six_pole + 0.5 / clock_hz(bandwidth)) * fs;
            println!("{fs} Hz, bw {bandwidth}: lines up at {lag:.2}, the tone's {tone:.2}, the rest {:.2}", lag - tone);
            assert!((lag - tone - LATENCY as f64).abs() < 0.75,"{fs} Hz, bw {bandwidth}: {lag:.2} less {tone:.2}");
        }
    }
}
