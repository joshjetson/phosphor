//! The harmonizer measured: that a held note lands on its note at its
//! level, that what its short splices put beside a chord is bounded, that
//! the feedback spirals as it should and always dies away, that the
//! detuned pair lands either side, and that the delay is the delay asked
//! for.

use super::meter::{off_band_db, peak_hz, peak_hz_within, power, N};
use super::*;

const HARMONIZER: f32 = 1.0;

/// **Bounded**: on a chord a fifth up and a fourth down, what the splices
/// put away from the wanted notes stays 30 dB under them. Joined blind it
/// sat only 10 dB under, rougher than tape by design — and the roughness
/// was the held notes landing beside their pitch (see
/// [`the_harmonizer_lands_on_the_note`]), not a sound worth keeping. Its
/// own character is in the loop, the delay and the pair.
#[test]
fn the_warble_on_a_chord_is_bounded() {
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
        assert!(harmonizer <= -30.0, "{semi:+}: the harmonizer's warble is {harmonizer:.1} dB");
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

/// Full-scale white noise, the same every run.
fn noise(frames: usize) -> Vec<f32> {
    let mut state = 0x2545_f491_u32;
    (0..frames)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(state >> 8) / f64::from(1u32 << 23) - 1.0) as f32
        })
        .collect()
}

/// How much louder the loop may make the harmonizer at any setting: the
/// input and the half of full scale the loop gives back at most, both
/// through the same filters — half as loud again, +3.5 dB over the same
/// path with no feedback, with a whisker for the filters' ringing.
const LOOP_GAIN: f32 = 1.55;

/// The loudest sample of `x` through the harmonizer at `feedback` and the
/// other `settings`, both sides.
fn loudest(feedback: f32, settings: &[(usize, f32)], x: &[f32]) -> f32 {
    let mut p = shifter(FS, settings);
    p.set_param_natural(PARAM_FEEDBACK, feedback);
    p.snap();
    let (l, r) = run(&mut p, x, x, 512);
    l.iter().chain(&r).fold(0.0f32, |a, v| if v.is_finite() { a.max(v.abs()) } else { f32::INFINITY })
}

/// **The knob torture at no shift**: at 95% feedback and no shift the loop
/// is a comb, which unbent built a held tone to twenty times its level.
/// Full-scale noise and full-scale tones, at no shift, a few cents off,
/// detuned and delayed, come out no more than [`LOOP_GAIN`] times as loud
/// as with no feedback at all: a tone at full scale peaks under 1.5.
#[test]
fn full_feedback_at_no_shift_stays_under_the_ceiling() {
    let settings: [(f32, f32, f32); 7] =
        [(0.0, 0.0, 0.0), (5.0, 0.0, 0.0), (-50.0, 0.0, 0.0), (0.0, 5.0, 0.0), (0.0, 50.0, 0.0), (0.0, 0.0, 5.0), (0.0, 0.0, 100.0)];
    let frames = FS as usize * 3 / 2;
    let signals = [noise(frames), sine(1_000.0, 1.0, frames, FS), sine(220.0, 1.0, frames, FS)];
    let mut worst = 0.0f32;
    for (cents, detune, delay) in settings {
        let at = [(PARAM_MODE, HARMONIZER), (PARAM_CENTS, cents), (PARAM_DETUNE, detune), (PARAM_DELAY, delay), (PARAM_MIX, 100.0)];
        for x in &signals {
            let (fed, plain) = (loudest(95.0, &at, x), loudest(0.0, &at, x));
            assert!(fed <= LOOP_GAIN * plain, "{cents:+} c, detune {detune}, delay {delay} ms: {fed:.2} against {plain:.2} with no feedback");
            worst = worst.max(fed / plain);
        }
    }
    println!("at 95% feedback and no shift the loop makes it at most {worst:.3} times as loud");
}

/// **The knob torture, turning**: every control of the harmonizer thrown
/// to a new place each block while full-scale noise plays. Nothing runs
/// away, nothing comes out that is not a number, and nothing is louder
/// than [`LOOP_GAIN`] times the noise's own loudest through the filters.
#[test]
fn knobs_thrown_every_block_never_run_away() {
    let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_MIX, 100.0)]);
    let x = noise(FS as usize * 2);
    let mut state = 7u32;
    let mut pick = |most: f32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        most * (state >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut worst = 0.0f32;
    for block in x.chunks(256) {
        for (param, most) in [(PARAM_FEEDBACK, 95.0), (PARAM_DELAY, 100.0), (PARAM_DETUNE, 50.0)] {
            p.set_param_natural(param, pick(most));
        }
        p.set_param_natural(PARAM_CENTS, pick(20.0) - 10.0);
        p.set_param_natural(PARAM_SEMI, if pick(1.0) < 0.7 { 0.0 } else { (pick(4.0) - 2.0).round() });
        let (mut l, mut r) = (block.to_vec(), block.to_vec());
        p.process(&mut l, &mut r);
        worst = l.iter().chain(&r).fold(worst, |a, v| if v.is_finite() { a.max(v.abs()) } else { f32::INFINITY });
    }
    let plain = loudest(0.0, &[(PARAM_MODE, HARMONIZER), (PARAM_MIX, 100.0)], &x);
    println!("knobs thrown every block, the loudest sample is {worst:.3}, the noise alone {plain:.3}");
    assert!(worst <= LOOP_GAIN * plain, "the loop ran to {worst}");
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

/// **A held note lands on its note.** Joined blind, a head jumped back a
/// whole window each time whatever the waveform was doing there, and a
/// held note came out on a grid of lines the splice rate apart rather than
/// at its pitch: measured, a 220 Hz tone a fourth up came out at 287.2 Hz
/// (39 cents flat) and an octave down at 120 Hz (150 cents sharp), a
/// little quieter too. Every head now joins where the waveform already
/// matches the other, so the pitch is the resampler's own.
#[test]
fn the_harmonizer_lands_on_the_note() {
    for hz in [82.41, 110.0, 220.0, 440.0, 3_000.0] {
        super::accuracy::worst_error(Mode::Harmonizer, hz);
    }
}

/// **And keeps its level**: a held tone shifted anywhere comes out within
/// half a decibel of its own level.
#[test]
fn the_harmonizer_keeps_a_held_note_at_its_level() {
    let rms = |y: &[f32]| (y.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / y.len() as f64).sqrt();
    for semi in [-12.0f32, -5.0, 5.0, 12.0] {
        let mut p = shifter(FS, &[(PARAM_MODE, HARMONIZER), (PARAM_SEMI, semi), (PARAM_MIX, 100.0)]);
        let x = sine(220.0, 0.4, FS as usize * 2, FS);
        let y = mono(&mut p, &x, 512);
        let tail = &y[y.len() - FS as usize..];
        let db = 20.0 * (rms(tail) / rms(&x[x.len() - FS as usize..])).log10();
        println!("{semi:+} st: {db:+.2} dB");
        assert!(db.abs() < 0.5, "{semi:+} st: a held note came out {db:+.2} dB from its level");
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
