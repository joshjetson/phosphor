//! The high-pass after the voice sum, and the chorus, measured.

use std::f64::consts::TAU;

use super::super::super::chorus::{BbdChorus, ChorusTable};
use super::super::circuits::{OutputHpf, CHORUS, HPF_CORNERS};
use super::render::RATE;

/// The magnitude in decibels of an impulse response at `hz`.
fn db_at(response: &[f64], hz: f64) -> f64 {
    let w = TAU * hz / RATE;
    let (re, im) = response
        .iter()
        .enumerate()
        .fold((0.0, 0.0), |(re, im), (n, v)| (re + v * (w * n as f64).cos(), im - v * (w * n as f64).sin()));
    10.0 * (re * re + im * im).log10()
}

fn hpf_response(position: usize) -> Vec<f64> {
    let mut hpf = OutputHpf::new(RATE);
    (0..1 << 16).map(|n| hpf.process(if n == 0 { 1.0 } else { 0.0 }, position)).collect()
}

#[test]
fn hpf_position_0_boosts_the_bass() {
    // The fit to a unit: +10.5 dB at the bottom, +1.4 dB at the top.
    let shelf = hpf_response(0);
    let (bottom, at_30, top) = (db_at(&shelf, 5.0), db_at(&shelf, 30.0), db_at(&shelf, 5_000.0));
    assert!((bottom - 10.5).abs() < 0.3, "{bottom:.2} dB at the bottom");
    assert!((at_30 - 10.5).abs() < 1.0, "{at_30:.2} dB at 30 Hz");
    assert!((top - 1.4).abs() < 0.5, "{top:.2} dB at 5 kHz");
    // Position 1 passes everything untouched.
    let mut hpf = OutputHpf::new(RATE);
    assert_eq!(hpf.process(0.37, 1), 0.37);
}

#[test]
fn hpf_positions_2_and_3_cut_at_their_corners() {
    for (position, corner) in [(2usize, HPF_CORNERS[0]), (3, HPF_CORNERS[1])] {
        let response = hpf_response(position);
        let passband = db_at(&response, 15_000.0);
        // Where the response crosses -3 dB, against the corner.
        let crossing = (100..4_000).map(f64::from).find(|&hz| db_at(&response, hz) - passband > -3.0).unwrap();
        assert!((crossing / corner - 1.0).abs() < 0.05, "position {position}: -3 dB at {crossing} Hz, corner {corner}");
    }
}

/// The delay of each line through `table`, sampled by clicks: a click every
/// `spacing` samples, and where its echo's weight falls on each side.
fn delays_ms(table: &ChorusTable, seconds: f64, spacing: usize) -> Vec<(f64, f64)> {
    let mut chorus = BbdChorus::new(RATE);
    let total = (seconds * RATE) as usize;
    let mut out = Vec::with_capacity(total);
    for n in 0..total {
        let input = if n % spacing == 0 { 1.0 } else { 0.0 };
        let (l, r) = chorus.run(input, table, RATE);
        // The delayed signal alone: the output less the dry part.
        out.push((f64::from(l - input * table.dry), f64::from(r - input * table.dry)));
    }
    (spacing..total - spacing)
        .step_by(spacing)
        .map(|click| {
            let window = &out[click + 1..click + spacing];
            let centroid = |side: fn(&(f64, f64)) -> f64| {
                let (weight, moment) = window
                    .iter()
                    .enumerate()
                    .fold((0.0, 0.0), |(w, m), (k, s)| (w + side(s).abs(), m + side(s).abs() * (k + 1) as f64));
                moment / weight / RATE * 1000.0
            };
            (centroid(|s| s.0), centroid(|s| s.1))
        })
        .collect()
}

#[test]
fn the_chorus_sweeps_the_measured_delays() {
    // Centre 3.30 ms; swing ±2.13 (I), ±1.71 (II), ±0.24 (I+II); the two
    // lines in antiphase; the rates 0.514, 0.842 and 7.85 Hz.
    for (mode, swing, rate, spacing) in [(0usize, 2.13, 0.514, 288), (1, 1.71, 0.842, 288), (2, 0.24, 7.85, 192)] {
        // Timed without the hiss, which would pull every click's centroid
        // toward the middle of its window.
        let table = &ChorusTable { hiss: 0.0, ..CHORUS[mode] };
        let delays = delays_ms(table, 3.0 / rate + 0.1, spacing);
        let left: Vec<f64> = delays.iter().map(|d| d.0).collect();
        let (lo, hi) = left.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &d| (lo.min(d), hi.max(d)));
        assert!(((hi + lo) / 2.0 - 3.30).abs() < 0.05, "mode {mode}: centred on {:.3} ms", (hi + lo) / 2.0);
        assert!(((hi - lo) / 2.0 - swing).abs() < swing * 0.05 + 0.01, "mode {mode}: swings ±{:.3} ms", (hi - lo) / 2.0);
        for (l, r) in &delays {
            assert!((l + r - 6.60).abs() < 0.05, "mode {mode}: the lines are not in antiphase ({l:.3}, {r:.3})");
        }
        // The rate, from the times the left delay crosses its centre going up.
        let ups: Vec<usize> = (1..left.len()).filter(|&k| left[k - 1] < 3.30 && left[k] >= 3.30).collect();
        let period = (ups[ups.len() - 1] - ups[0]) as f64 * spacing as f64 / (ups.len() - 1) as f64 / RATE;
        assert!((1.0 / period / rate - 1.0).abs() < 0.03, "mode {mode}: sweeps at {:.3} Hz", 1.0 / period);
    }
}

#[test]
fn the_lines_hiss_quietly_while_they_carry_sound() {
    // A signal far below the hiss, so what comes out is the hiss.
    let whisper = 1e-9;
    let mut chorus = BbdChorus::new(RATE);
    let (left, right): (Vec<f32>, Vec<f32>) = (0..48_000).map(|_| chorus.run(whisper, &CHORUS[0], RATE)).unzip();
    let rms = |s: &[f32]| (s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    let level = 20.0 * rms(&left).log10();
    assert!((-100.0..-70.0).contains(&level), "the hiss is at {level:.1} dB");
    assert_ne!(left, right, "both lines hiss the same noise");
    // Once the sound stops, the hiss is gone within a line's length.
    let after: Vec<f32> = (0..2_000).map(|_| chorus.run(0.0, &CHORUS[0], RATE).0).collect();
    assert!(after[1_000..].iter().all(|&v| v == 0.0), "an idle chorus still hisses");
}
