//! Tests 8 (idle), 9 to 12 and 14: the whole processor — its null, its
//! feedback, its tails, its dry path and its rates.

use phosphor_plugin::TransportInfo;

use super::super::*;
use super::*;
use crate::testkit::{peak, rms, tone_amplitude};

const HOST: f64 = 48_000.0;

/// A processor at `rate` with `settings` written and settled.
pub(super) fn processor(rate: f64, settings: &[(usize, f32)]) -> TimeProcessor {
    let mut tp = TimeProcessor::new(rate);
    for &(index, value) in settings {
        tp.set_param_natural(index, value);
    }
    tp.snap();
    tp
}

/// Run a mono signal through in blocks of `block`, both sides fed the same,
/// with the song stopped.
pub(super) fn run(tp: &mut TimeProcessor, input: impl Fn(usize) -> f64, n: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
    run_at(tp, input, n, block, None)
}

/// The same, with the song playing from `from_beats` at 120 BPM when asked:
/// every block told where the song is at its start, as the mixer tells it.
pub(super) fn run_at(tp: &mut TimeProcessor, input: impl Fn(usize) -> f64, n: usize, block: usize, from_beats: Option<f64>) -> (Vec<f32>, Vec<f32>) {
    let rate = tp.sample_rate;
    let mut left: Vec<f32> = (0..n).map(|i| input(i) as f32).collect();
    let mut right = left.clone();
    for (index, (l, r)) in left.chunks_mut(block).zip(right.chunks_mut(block)).enumerate() {
        let transport = from_beats.map_or_else(TransportInfo::default, |beats| {
            let start = TransportInfo { playing: true, beats, seconds: beats / 2.0, ..TransportInfo::default() };
            start.ahead((index * block) as f64 / rate)
        });
        tp.process(l, r, &transport);
    }
    (left, right)
}

fn host_sine(hz: f64, amplitude: f64) -> impl Fn(usize) -> f64 {
    move |i| amplitude * (TAU * hz * i as f64 / HOST).sin()
}

/// Inserted at a static delay with both lines alike and in the middle, the
/// wet alone sits within 0.2 dB of the dry at 1 kHz: bypass against insert
/// is a fair comparison.
#[test]
fn the_wet_is_level_with_the_dry() {
    let mut tp = processor(HOST, &[(PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_DELAY_B, 7.0), (PARAM_SPREAD, 0.0), (PARAM_MIX, 100.0)]);
    let n = HOST as usize;
    let (out, _) = run(&mut tp, host_sine(1_000.0, 0.25), n, 256);
    let level = db(tone_amplitude(&out[n / 2..], 1_000.0, HOST) / 0.25);
    println!("wet against dry at 1 kHz: {level:+.3} dB");
    assert!(level.abs() <= 0.2);
}

/// **Test 9.** Two lines at the same delay, B's phase inverted, both in the
/// middle and level: the through-zero null, at least the manual's 90 dB.
/// The maths of the two lines is identical, so all that is left is their
/// two hisses, and the expander, hearing almost nothing, takes even that
/// down.
#[test]
fn two_lines_in_antiphase_cancel_by_ninety_decibels() {
    for delay in [0.7, 5.0, 30.0] {
        let mut tp = processor(
            HOST,
            &[(PARAM_DELAY_A, delay), (PARAM_DELAY_B, delay), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_PHASE_B, 1.0), (PARAM_SPREAD, 0.0), (PARAM_MIX, 100.0)],
        );
        let n = HOST as usize;
        let (out, _) = run(&mut tp, host_sine(440.0, 0.5), n, 128);
        let null = db(rms(&out[n / 2..]) / (0.5 * std::f64::consts::FRAC_1_SQRT_2));
        println!("{delay} ms: null {null:.1} dB");
        assert!(null <= -90.0, "{delay} ms nulls only {null} dB");
    }
}

/// **Test 10.** At 95, 100 and 105% feedback with a 0.7 tone, then a minute
/// of silence, the output at 0 dB stays within full scale but for 4% at the
/// tone's onset; 95% dies away to
/// exact silence, and 105% settles into a steady song about 6 dB under full
/// scale rather than a climb.
#[test]
fn the_feedback_is_bounded_and_105_percent_sings_steadily() {
    for feedback in [95.0, 100.0, 105.0] {
        let mut tp = processor(HOST, &[(PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_FEEDBACK, feedback), (PARAM_MIX, 100.0)]);
        let tone = (0.5 * HOST) as usize;
        let n = 61 * HOST as usize;
        let (out, _) = run(&mut tp, |i| if i < tone { host_sine(700.0, 0.7)(i) } else { 0.0 }, n, 512);
        let loudest = peak(&out);
        let second = |s: usize| rms(&out[s * HOST as usize..(s + 1) * HOST as usize]);
        let song = peak(&out[30 * HOST as usize..]);
        println!(
            "{feedback}%: peak {loudest:.3}, song peak {song:.3} ({:.1} dBFS), rms at 2 s {:.2e}, 30 s {:.2e}, 60 s {:.2e}",
            db(song),
            second(2),
            second(30),
            second(60)
        );
        assert!(out.iter().all(|v| v.is_finite()));
        // The only moment past full scale is the tone's onset, 37 ms in: a
        // −3 dBFS tone with the loop's half on top drives the stages to
        // their clip while the compander's averaging detectors — the chip's
        // own, symmetric — are still finding the level, and the expander
        // lets 4% of overshoot through. Nothing steady passes full scale.
        assert!(loudest <= 1.05, "{feedback}% reached {loudest}");
        assert!(song <= 1.0);
        if feedback > 100.0 {
            assert!((0.35..0.71).contains(&song), "105% sings at {song}, not about -6 dBFS");
        }
        if feedback < 100.0 {
            assert!(out[n - HOST as usize..].iter().all(|&v| v == 0.0), "95% never came to rest");
        }
        if feedback > 100.0 {
            let (a, b) = (second(30), second(60));
            assert!(a > 0.05, "105% did not sing: {a}");
            assert!(db(b / a).abs() < 1.0, "105% drifted from {a} to {b}");
        }
    }
}

/// **A route change makes no click.** A tone through 30 ms lines, switched
/// from parallel to series and back: the wet fades out, waits out the new
/// route's transit, and fades in, so no sample steps further from the last
/// than the tone itself does.
#[test]
fn a_route_change_makes_no_click() {
    let mut tp = processor(HOST, &[(PARAM_DELAY_A, 30.0), (PARAM_DELAY_B, 30.0), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_MIX, 100.0)]);
    let tone = host_sine(300.0, 0.5);
    let second = HOST as usize;
    let (steady, _) = run(&mut tp, &tone, second, 256);
    let step = |x: &[f32]| x.windows(2).map(|w| f64::from((w[1] - w[0]).abs())).fold(0.0, f64::max);
    let before = step(&steady[second / 2..]);
    let mut worst = 0.0f64;
    for (k, route) in [1.0, 0.0].into_iter().enumerate() {
        tp.set_param_natural(PARAM_ROUTE, route);
        let offset = (k + 1) * second;
        let (after, _) = run(&mut tp, |i| tone(i + offset), second, 256);
        worst = worst.max(step(&after));
    }
    println!("biggest step across the route changes {worst:.5}, the tone's own {before:.5}");
    assert!(worst <= before * 1.02, "a route change clicked: {worst} against {before}");
}

/// **Test 11.** The knob torture: every control that moves the loop,
/// flicked every 20 ms under a tone — delays end to end, feedback to its
/// top, the phase switches, the route — and the output stays finite and
/// bounded; then silence, and the tail dies to exact zero.
#[test]
fn knob_torture_leaves_a_tail_that_dies() {
    let mut tp = processor(HOST, &[(PARAM_MIX, 100.0)]);
    let flick = (0.020 * HOST) as usize;
    let tortured = 3 * HOST as usize;
    let mut worst = 0.0f64;
    let mut buffer = vec![0.0f32; flick];
    let tone = host_sine(330.0, 0.8);
    for step in 0..tortured / flick {
        let odd = step % 2 == 1;
        tp.set_param_natural(PARAM_DELAY_A, if odd { 0.5 } else { 50.0 });
        tp.set_param_natural(PARAM_DELAY_B, if odd { 50.0 } else { 0.5 });
        tp.set_param_natural(PARAM_FEEDBACK, if step % 3 == 0 { 105.0 } else { 98.0 });
        tp.set_param_natural(PARAM_PHASE_A, (step % 2) as f32);
        tp.set_param_natural(PARAM_PHASE_B, (step / 2 % 2) as f32);
        tp.set_param_natural(PARAM_ROUTE, (step % 3) as f32);
        for (k, v) in buffer.iter_mut().enumerate() {
            *v = tone(step * flick + k) as f32;
        }
        tp.set_param_natural(PARAM_DEPTH_A, if odd { 100.0 } else { 0.0 });
        tp.set_param_natural(PARAM_DEPTH_B, (step * 37 % 101) as f32);
        tp.set_param_natural(PARAM_RATE, if odd { 20.0 } else { 0.02 });
        tp.set_param_natural(PARAM_WAVE, (step % Wave::ALL.len()) as f32);
        tp.set_param_natural(PARAM_SWEEP_B, (step / 3 % 2) as f32);
        let mut right = buffer.clone();
        tp.process(&mut buffer, &mut right, &TransportInfo::default());
        worst = worst.max(peak(&buffer)).max(peak(&right));
        assert!(buffer.iter().chain(&right).all(|v| v.is_finite()));
    }
    tp.set_param_natural(PARAM_FEEDBACK, 60.0);
    let (tail, _) = run(&mut tp, |_| 0.0, 20 * HOST as usize, 512);
    let windows: Vec<f64> = tail.chunks(HOST as usize).map(rms).collect();
    println!("tortured peak {worst:.3}; tail rms per second {windows:?}");
    assert!(worst <= 2.5);
    assert!(tail[tail.len() - HOST as usize..].iter().all(|&v| v == 0.0), "the tail never died");
}

/// **Test 12.** A loud burst into full feedback, then a minute of silence:
/// nothing that comes out is subnormal.
#[test]
fn a_long_tail_never_turns_subnormal() {
    let _ = long_tail_block_times();
}

/// A loud burst into full feedback, then a minute of silence, a block at a
/// time: how long each silent block took, with nothing subnormal out.
fn long_tail_block_times() -> Vec<f64> {
    let mut tp = processor(HOST, &[(PARAM_FEEDBACK, 100.0), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_MIX, 100.0)]);
    let (burst, _) = run(&mut tp, host_sine(220.0, 0.9), (0.2 * HOST) as usize, 512);
    assert!(burst.iter().all(|v| v.is_finite()));
    let mut times = Vec::new();
    let (mut left, mut right) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    for _ in 0..(60.0 * HOST / 512.0) as usize {
        left.fill(0.0);
        right.fill(0.0);
        let start = std::time::Instant::now();
        tp.process(&mut left, &mut right, &TransportInfo::default());
        times.push(start.elapsed().as_secs_f64());
        assert!(left.iter().chain(&right).all(|v| *v == 0.0 || v.abs() >= f32::MIN_POSITIVE), "a subnormal came out");
    }
    times
}

/// The same tail: no block takes much longer than the typical one — a
/// memory falling into subnormal numbers would. Timed, which a loaded
/// machine can't promise, so it runs on purpose:
/// `cargo test --release -p phosphor-dsp a_long_tail_never_slows_down -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run alone in a release build"]
fn a_long_tail_never_slows_down() {
    let times = long_tail_block_times();
    // The median of the last ten seconds against the first ten: a memory
    // falling into subnormal numbers slows the end of a tail, and a median
    // shrugs off the odd block another test running alongside stole.
    let median = |span: &[f64]| {
        let mut sorted = span.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() / 2]
    };
    let tenth = times.len() / 6;
    let (early, late) = (median(&times[..tenth]), median(&times[times.len() - tenth..]));
    println!("per block: median {:.1} µs early in the tail, {:.1} µs at its end", early * 1e6, late * 1e6);
    assert!(late < 3.0 * early.max(2.0e-6));
}

/// **Test 14.** At a mix of zero the output is the input, bit for bit,
/// whatever the lines are doing.
#[test]
fn a_mix_of_zero_is_the_input_bit_for_bit() {
    let mut tp = processor(HOST, &[(PARAM_MIX, 0.0), (PARAM_FEEDBACK, 105.0), (PARAM_INPUT_DB, 12.0)]);
    let input = |i: usize| ((i * 7_919) % 2_003) as f64 / 1_001.5 - 1.0;
    let (out, _) = run(&mut tp, input, 20_000, 333);
    assert!(out.iter().enumerate().all(|(i, &v)| v == input(i) as f32));
}

/// The phase of `hz` in a window, by one DFT bin.
fn phase_of(x: &[f32], hz: f64, rate: f64) -> f64 {
    let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, &v)| {
        let w = TAU * hz * i as f64 / rate;
        (re + f64::from(v) * w.cos(), im - f64::from(v) * w.sin())
    });
    im.atan2(re)
}

/// **Test 14, the rates.** The delay is the delay at every rate a session
/// runs at — the group delay between two tones 40 Hz apart, through one
/// line, is the same in milliseconds within 0.1 ms, the oversampler's few
/// samples and the filters' own delay included — and odd rates and odd
/// block sizes do not panic. (A pulse's centre will not do here: the
/// compander reshapes a pulse, which is what a compander is for.)
#[test]
fn the_delay_holds_at_every_rate() {
    let mut centres = Vec::new();
    for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        let mut tp = processor(rate, &[(PARAM_DELAY_A, 10.0), (PARAM_DELAY_B, 10.0), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_SPREAD, 0.0), (PARAM_MIX, 100.0)]);
        let (f1, f2) = (1_000.0, 1_040.0);
        let input = move |i: usize| 0.2 * ((TAU * f1 * i as f64 / rate).sin() + (TAU * f2 * i as f64 / rate).sin());
        let n = rate as usize;
        let (out, _) = run(&mut tp, input, n, 100);
        let source: Vec<f32> = (0..n).map(|i| input(i) as f32).collect();
        let window = n / 2..n / 2 + rate as usize / 4;
        let lag = |hz: f64| phase_of(&source[window.clone()], hz, rate) - phase_of(&out[window.clone()], hz, rate);
        let difference = (lag(f2) - lag(f1)).rem_euclid(TAU);
        let centre_ms = difference / (TAU * (f2 - f1)) * 1000.0;
        println!("{rate} Hz: group delay {centre_ms:.4} ms");
        centres.push(centre_ms);
    }
    let spread = centres.iter().copied().fold(f64::MIN, f64::max) - centres.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread < 0.1, "{centres:?}");
    assert!(centres.iter().all(|c| (c - 10.0).abs() < 0.15), "{centres:?}");
    for rate in [8_000.0, 22_050.0, 384_000.0] {
        let mut tp = processor(rate, &[(PARAM_FEEDBACK, 100.0)]);
        for block in [0, 1, 3, 4_097] {
            let (out, _) = run(&mut tp, host_sine(100.0, 0.5), block, block.max(1));
            assert!(out.iter().all(|v| v.is_finite()));
        }
    }
}

/// **Test 8, the rest.** Silence after audio: the output is exact zero
/// within a quarter of a second of the sound leaving the lines — the
/// transit, 50 ms, and the output coupling capacitors draining — stays so
/// for a minute, and what the rest cuts off is under −100 dBFS.
#[test]
fn an_idle_processor_is_exactly_silent() {
    let delay_ms = 20.0;
    let mut tp = processor(HOST, &[(PARAM_DELAY_A, delay_ms as f32), (PARAM_DELAY_B, delay_ms as f32), (PARAM_MIX, 100.0)]);
    let tone = HOST as usize / 2;
    let n = tone + 61 * HOST as usize;
    let (out, _) = run(&mut tp, |i| if i < tone { host_sine(500.0, 0.5)(i) } else { 0.0 }, n, 256);
    let last = out.iter().rposition(|&v| v != 0.0).unwrap_or(0);
    let after_ms = (last - tone) as f64 / HOST * 1000.0;
    println!("last sound {after_ms:.1} ms after the input stopped");
    // The longest transit at this sweep is 20 ms and 15% of the half-span.
    assert!(after_ms <= delay_ms + 0.15 * 24.75 + 250.0, "{after_ms} ms");
    assert!(out[last + 1..].iter().all(|&v| v == 0.0));
    let cut = f64::from(out[last].abs());
    println!("the rest cut off {:.1} dBFS", db(cut));
    assert!(cut <= 1.0e-5);
}
