//! The harmonizer measured: its splices are blind on purpose and warble on
//! purpose, so what is held to account is that the warble is bounded and
//! is its own sound, that the feedback spirals as it should and always
//! dies away, that the detuned pair lands either side, and that the delay
//! is the delay asked for.

use super::meter::{off_band_db, peak_hz, peak_hz_within, power, N};
use super::*;

const HARMONIZER: f32 = 1.0;

/// **Bounded, and its own sound**: on a chord a fifth up and a fourth
/// down, what the blind splices put away from the wanted notes stays 10 dB
/// under them, and it is plainly not tape's.
#[test]
fn the_warble_is_bounded_and_not_tapes() {
    let chord = [261.63, 329.63, 392.0];
    for semi in [7.0f32, -5.0] {
        let ratio = (f64::from(semi) / 12.0).exp2();
        let wanted: Vec<f64> = chord.iter().map(|f| f * ratio).collect();
        let level = |mode: f32| {
            let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, semi)]);
            let frames = p.latency() + N + FS as usize / 2;
            let x: Vec<f32> = (0..frames).map(|i| (chord.iter().map(|f| (TAU * f * i as f64 / FS).sin()).sum::<f64>() / 12.0) as f32).collect();
            off_band_db(&power(&mono(&mut p, &x, 512)), &wanted, FS)
        };
        let (harmonizer, tape) = (level(HARMONIZER), level(0.0));
        println!("{semi:+} st: harmonizer off-band {harmonizer:.1} dB, tape {tape:.1} dB");
        assert!(harmonizer <= -10.0, "{semi:+}: the harmonizer's warble is {harmonizer:.1} dB");
        assert!(harmonizer >= tape + 3.0, "{semi:+}: the harmonizer ({harmonizer:.1}) is no rougher than tape ({tape:.1})");
    }
}

/// **The spiral**: a short burst fed back a semitone down comes round again
/// and again, each pass a semitone lower — the endlessly falling snare.
#[test]
fn the_feedback_falls_a_step_each_pass() {
    let delay_ms = 80.0f32;
    let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_SEMI, -1.0), (PARAM_FEEDBACK, 80.0), (PARAM_DELAY, delay_ms), (PARAM_MIX, 100.0)]);
    let pass = p.latency() + (f64::from(delay_ms) * FS / 1000.0) as usize;
    let burst = FS as usize / 25;
    let mut x = sine(1_000.0, 0.5, burst, FS);
    x.resize(pass * 6, 0.0);
    let y = mono(&mut p, &x, 256);
    let ratio = (-1.0f64 / 12.0).exp2();
    let energy = |s: &[f32]| s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    for k in 1..=3 {
        // The k-th pass: the burst's length of output holding the most of
        // it near where it comes round (the heads' delay drifts as they
        // sweep, so a pass comes round a little early or late), padded to
        // the spectrum's length.
        let near = k * pass;
        let at = (near - pass / 4..near + pass / 4).step_by(16).max_by(|&a, &b| energy(&y[a..a + burst]).total_cmp(&energy(&y[b..b + burst]))).unwrap();
        let mut echo = y[at..at + burst].to_vec();
        echo.resize(N, 0.0);
        let want = 1_000.0 * ratio.powi(k as i32);
        let got = peak_hz(&power(&echo), want, FS);
        println!("pass {k}: {got:.1} Hz, a semitone a pass gives {want:.1}");
        assert!((got / want - 1.0).abs() < 0.01, "pass {k} came round at {got:.1} Hz, not {want:.1}");
    }
}

/// **The knob torture**: feedback at its top, a full-scale chord in, then
/// silence. The loop never runs away — its gain is the feedback alone,
/// under one — and it dies to exact zero, the line's floor keeping
/// subnormal numbers out of it.
#[test]
fn full_feedback_is_bounded_and_dies_to_nothing() {
    let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_SEMI, 7.0), (PARAM_FEEDBACK, 95.0), (PARAM_DELAY, 5.0), (PARAM_MIX, 100.0)]);
    let mut x: Vec<f32> = (0..FS as usize)
        .map(|i| (0.33 * [220.0, 277.18, 329.63].iter().map(|f| (TAU * f * i as f64 / FS).sin()).sum::<f64>()) as f32)
        .collect();
    x.resize(FS as usize * 40, 0.0);
    let y = mono(&mut p, &x, 512);
    let loudest = y.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    println!("at full feedback the loudest sample is {loudest:.3}");
    assert!(loudest < 4.0, "the loop ran away to {loudest}");
    let tail = &y[y.len() - FS as usize..];
    assert!(tail.iter().all(|&v| v == 0.0), "forty seconds on, the tail has not died to nothing");
}

/// **The pair lands either side**: detuned 20 cents, a tone comes out on
/// the left with a twin 20 cents under it and on the right 20 cents over.
#[test]
fn the_detuned_pair_lands_either_side() {
    let cents = 20.0f32;
    let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_DETUNE, cents), (PARAM_MIX, 100.0)]);
    let frames = p.latency() + N + FS as usize / 2;
    let x = sine(1_000.0, 0.4, frames, FS);
    let (l, r) = run(&mut p, &x, &x, 512);
    let spread = (f64::from(cents) / 1200.0).exp2();
    // Within half a percent: the centre sits a little over one percent away.
    let twin = |side: &[f32], at: f64| peak_hz_within(&power(side), at, 0.005, FS);
    let (lower, upper) = (twin(&l, 1_000.0 / spread), twin(&r, 1_000.0 * spread));
    println!("left's twin {lower:.2} Hz, right's {upper:.2} Hz");
    assert!((lower - 1_000.0 / spread).abs() < 1.5, "the left twin is at {lower:.2} Hz");
    assert!((upper - 1_000.0 * spread).abs() < 1.5, "the right twin is at {upper:.2} Hz");
}

/// **The delay is the delay asked for**, on top of the declared latency.
#[test]
fn the_delay_is_on_top_of_the_latency() {
    for delay_ms in [0.0f32, 25.0, 100.0] {
        let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_DELAY, delay_ms), (PARAM_MIX, 100.0)]);
        let late = p.latency() + (f64::from(delay_ms) * FS / 1000.0) as usize;
        let mut x = vec![0.0f32; late + 4_096];
        x[1_000] = 1.0;
        let at = super::meter::onset(&mono(&mut p, &x, 256)).expect("the click came out");
        assert_eq!(at, 1_000 + late, "a delay of {delay_ms} ms");
    }
}

#[test]
fn the_harmonizer_takes_a_square_on_the_pitch() {
    super::clicks::a_square_on_the_pitch_does_not_click(HARMONIZER);
}

#[test]
fn the_harmonizer_renders_the_same_in_any_blocks() {
    super::render::blocks_agree(HARMONIZER, &[(PARAM_FEEDBACK, 50.0), (PARAM_DELAY, 30.0), (PARAM_DETUNE, 10.0)]);
}

#[test]
fn the_harmonizer_keeps_mono_mono_without_detune() {
    super::stereo::mono_stays_mono(HARMONIZER, 0.0);
}
