//! Tests 4 (the sweep's pitch) and 13: the modulator's shapes, its limits,
//! and a render that is the same render however it is cut and wherever it
//! starts.

use super::super::*;
use super::stereo::{processor, run, run_at};
use super::*;
use crate::testkit::fm_deviation;

const HOST: f64 = 48_000.0;

/// **Test 4, the sweep.** A triangle moves the delay at a steady rate, so
/// its pitch is a square: flat at e^−r on the way up and e^+r on the way
/// down, r the rate the delay moves — measured within 3% of the deviation
/// in the middle of each half.
#[test]
fn a_triangle_sweep_is_a_square_of_pitch() {
    let mut tp = processor(
        HOST,
        &[(PARAM_DELAY_A, 10.0), (PARAM_DEPTH_A, 20.0), (PARAM_WAVE, 1.0), (PARAM_RATE, 1.0), (PARAM_SPREAD, 100.0), (PARAM_MIX, 100.0)],
    );
    let n = 3 * HOST as usize;
    let carrier = 2_000.0;
    let (out, _) = run(&mut tp, |i| 0.3 * (TAU * carrier * i as f64 / HOST).sin(), n, 256);
    let deviation = fm_deviation(&out, carrier, HOST);
    let rate: f64 = 0.2 * 24.75 * 4.0 / 1000.0;
    let mean = |from: f64, to: f64| {
        let span = &deviation[(from * HOST) as usize..(to * HOST) as usize];
        span.iter().sum::<f64>() / span.len() as f64
    };
    // The triangle starts at its bottom and rises for the first half.
    let rising = mean(1.15, 1.35);
    let falling = mean(1.65, 1.85);
    let (want_rising, want_falling) = ((-rate).exp() - 1.0, rate.exp() - 1.0);
    println!("rising {rising:+.5} (want {want_rising:+.5}), falling {falling:+.5} (want {want_falling:+.5})");
    assert!((rising / want_rising - 1.0).abs() < 0.03);
    assert!((falling / want_falling - 1.0).abs() < 0.03);
}

/// The sweep's shapes, written out for the audio thread, are the
/// instruments' own, point for point across the cycle.
#[test]
fn the_sweep_shapes_are_the_instruments_shapes() {
    use super::super::modulation::level;
    use crate::synth::Wave as Shape;
    let pairs = [
        (Wave::Sine, Shape::Sine),
        (Wave::Triangle, Shape::Triangle),
        (Wave::Exp, Shape::Triangle),
        (Wave::Square, Shape::Square),
        (Wave::RampUp, Shape::SawUp),
        (Wave::RampDown, Shape::SawDown),
    ];
    for (wave, shape) in pairs {
        for k in 0..1000 {
            let phase = k as f64 / 1000.0;
            assert_eq!(level(wave, phase), shape.at(phase, 0), "{wave:?} at {phase}");
        }
    }
}

/// The panel's readout of a sweep — its range and its limit lights — from
/// the same formula the sound uses.
#[test]
fn the_sweep_reads_its_range_and_its_limits() {
    let mut params = default_natural_params();
    let (lo, hi, low_limit, high_limit) = sweep_ms(&params, 0);
    assert!((lo - 3.2875).abs() < 1e-4 && (hi - 10.7125).abs() < 1e-4 && !low_limit && !high_limit, "{lo} {hi}");
    params[PARAM_DELAY_A] = 2.0;
    params[PARAM_DEPTH_A] = 50.0;
    let (lo, _, low_limit, high_limit) = sweep_ms(&params, 0);
    assert!(lo == SHORTEST_MS && low_limit && !high_limit);
    // The exponential shape at full depth from 5 ms: 0.5 to 50, evenly in
    // octaves, touching both ends without passing them.
    params[PARAM_WAVE] = 3.0;
    params[PARAM_DELAY_B] = 5.0;
    params[PARAM_DEPTH_B] = 100.0;
    let (lo, hi, low_limit, high_limit) = sweep_ms(&params, 1);
    assert!((lo - 0.5).abs() < 1e-4 && (hi - 50.0).abs() < 1e-3 && !low_limit && !high_limit, "{lo} {hi}");
}

/// **Test 13.** The same render at any block size — one sample, seven, 64,
/// 511, 4096 — to the bit, with the sweep synced and the song playing.
#[test]
fn every_block_size_renders_the_same_bits() {
    let input = |i: usize| 0.4 * (TAU * 330.0 * i as f64 / HOST).sin() + 0.1 * (TAU * 4_100.0 * i as f64 / HOST).sin();
    let settings = [(PARAM_SYNC, 1.0), (PARAM_DIVISION, 11.0), (PARAM_FEEDBACK, 70.0), (PARAM_DEPTH_A, 40.0)];
    let n = HOST as usize;
    let reference = run_at(&mut processor(HOST, &settings), input, n, 4_096, Some(0.0));
    for block in [1, 7, 64, 511] {
        let other = run_at(&mut processor(HOST, &settings), input, n, block, Some(0.0));
        assert!(reference == other, "block size {block} rendered differently");
    }
}

/// **Test 13, from a bar.** A render that starts at bar 2 sweeps as the
/// playback that reached bar 2 from the top did: once the lines and the
/// compander have filled with the same sound, all that differs is the two
/// renders' hiss, which is a stream of its own in each — under −60 dB. The
/// control is the same render with the song stopped, its sweep starting
/// from the top of its own cycle: that one is out by more than −40 dB, so
/// the measurement can see a sweep in the wrong place.
#[test]
fn a_render_from_a_bar_matches_playback_from_that_bar() {
    // A dotted half: three beats a cycle, so bar 2 lands a third of the
    // way into one, and the control's sweep from the top is in the wrong
    // place.
    let settings = [(PARAM_SYNC, 1.0), (PARAM_DIVISION, 4.0), (PARAM_DEPTH_A, 30.0), (PARAM_DEPTH_B, 30.0), (PARAM_MIX, 100.0)];
    let input = |i: usize| 0.4 * (TAU * 440.0 * i as f64 / HOST).sin();
    let bar = 2 * HOST as usize; // one 4/4 bar at 120 BPM
    let whole = run_at(&mut processor(HOST, &settings), input, 3 * bar, 512, Some(0.0)).0;
    let settle = (0.5 * HOST) as usize;
    let gap = |from: Option<f64>| {
        let late = run_at(&mut processor(HOST, &settings), |i| input(i + bar), 2 * bar, 512, from).0;
        let (a, b) = (&whole[bar + settle..2 * bar], &late[settle..bar]);
        let residual: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
        db(crate::testkit::rms(&residual) / crate::testkit::rms(a))
    };
    let (seated, control) = (gap(Some(4.0)), gap(None));
    println!("from bar 2 against through bar 2: {seated:.1} dB; unseated control {control:.1} dB");
    assert!(seated < -60.0);
    assert!(control > -40.0);
}
