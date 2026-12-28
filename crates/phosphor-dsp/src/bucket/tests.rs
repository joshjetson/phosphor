//! The bare line: its delay, its pitch, and the handover between its two
//! ways of computing one thing.

use std::f64::consts::TAU;

use super::*;
use crate::testkit::{crossing_hz, rms};

/// The doubled rate a 48 kHz session runs the line at.
const FS: f64 = 96_000.0;
const STAGES: usize = 2048;
const RING: usize = 16_384;

fn line() -> Bucket {
    Bucket::new(STAGES, RING, FS)
}

fn ms(samples_ms: f64) -> f64 {
    samples_ms * FS / 1000.0
}

/// Run a signal through at a delay schedule.
fn run(line: &mut Bucket, input: impl Fn(usize) -> f64, delay: impl Fn(usize) -> f64, n: usize) -> Vec<f32> {
    (0..n).map(|i| line.tick(input(i), delay(i), |v| v) as f32).collect()
}

/// **Test 1.** A pulse comes out centred where it was asked to — the first
/// moment of what comes out, at every regime: half a millisecond (smooth,
/// 43 ticks a sample), the handover's neighbourhood, and the slowest clock
/// (tick by tick, under half a tick a sample). The carry's own delay, a
/// twentieth of a tick, is the only thing allowed beyond the ask, and it is
/// well inside half a sample. The pulse is a raised cosine with nothing
/// above half the slowest clock, as the anti-alias filter leaves the line:
/// a bare one-sample click would fold at 50 ms, which is the line being a
/// sampler, not a fault in its timing.
#[test]
fn a_pulse_comes_out_centred_on_the_delay() {
    const WIDTH: usize = 64;
    let pulse = |i: usize, start: usize| {
        let k = i.wrapping_sub(start);
        if k < WIDTH { (1.0 - (TAU * k as f64 / WIDTH as f64).cos()) / WIDTH as f64 } else { 0.0 }
    };
    for delay_ms in [0.5, 2.0, 5.33, 10.0, 26.5, 50.0] {
        let delay = ms(delay_ms);
        let mut l = line();
        l.reset(delay);
        let start = 2_000;
        let centre_in = start as f64 + (WIDTH as f64) / 2.0;
        let out = run(&mut l, |i| pulse(i, start), |_| delay, start + delay as usize + 4_000);
        let (moment, area) = out
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(m, a), (i, &v)| (m + i as f64 * f64::from(v), a + f64::from(v)));
        let centre = moment / area - centre_in;
        println!("{delay_ms:>6} ms: asked {delay:9.3} samples, centred at {centre:9.3}, area {area:.6}");
        assert!((centre - delay).abs() < 0.5, "{delay_ms} ms came out at {centre}, not {delay}");
        assert!((area - 1.0).abs() < 1.0e-3, "{delay_ms} ms lost level: {area}");
    }
}

/// **Test 4.** A delay that grows at a steady rate `r` — a straight ramp of
/// the control voltage — gives one pitch, exactly: the clock at a sample's
/// exit over the clock at its entry is `e^−r`, whatever the delay, since
/// `∫ dt/d(t)` over the transit is one queue. Measured to a tenth of a cent
/// on both sides of the handover.
#[test]
fn a_steady_ramp_of_the_clock_is_one_pitch() {
    for (from_ms, rate) in [(10.0, 0.002), (1.0, 0.0005), (20.0, -0.004)] {
        let mut l = line();
        let from = ms(from_ms);
        l.reset(from);
        let n = FS as usize * 2;
        let out = run(&mut l, |i| (TAU * 1_000.0 * i as f64 / FS).sin(), |i| from + rate * i as f64, n);
        let measured = crossing_hz(&out[n / 2..], FS) / 1_000.0;
        let cents = 1200.0 * measured.log2();
        let expected = 1200.0 * (-rate).exp().log2();
        println!("from {from_ms} ms at {rate}: {cents:+.4} cents against {expected:+.4}");
        assert!((cents - expected).abs() < 0.1, "{cents} against {expected}");
    }
}

/// **Test 4, the step.** The clock jumping to twice its rate is a glide in
/// what comes out, not a click: the biggest step from one sample to the
/// next, after the jump, stays within the line's own biggest step before it
/// times the ratio of the two clocks — the pitch doubles, and that is all.
/// A delay with a moving read would jump by the whole difference of two
/// points a delay apart.
#[test]
fn a_step_in_the_clock_is_a_glide_not_a_click() {
    for (from_ms, to_ms) in [(10.0, 5.0), (40.0, 20.0), (2.0, 1.0)] {
        let mut l = line();
        l.reset(ms(from_ms));
        let n = FS as usize / 4;
        let out = run(&mut l, |i| (TAU * 1_000.0 * i as f64 / FS).sin(), |i| if i < n / 2 { ms(from_ms) } else { ms(to_ms) }, n);
        let worst = |span: &[f32]| span.windows(2).map(|w| f64::from((w[1] - w[0]).abs())).fold(0.0, f64::max);
        let before = worst(&out[n / 4..n / 2]);
        let after = worst(&out[n / 2..]);
        let bound = before * (from_ms / to_ms) * 1.02;
        println!("{from_ms} → {to_ms} ms: worst step {before:.5} before, {after:.5} after, bound {bound:.5}");
        assert!(after <= bound, "{after} past {bound}");
    }
}

/// **Test 5.** Swept back and forth across the handover with a 1 kHz tone,
/// the line differs from the same line held tick by tick by less than
/// −80 dBc throughout, and its level never steps by more than 0.05 dB.
#[test]
fn the_handover_cannot_be_heard() {
    let (mut hybrid, mut ticked) = (line(), line());
    ticked.force_ticks = true;
    let n = FS as usize * 2;
    let sweep = |i: usize| ms(5.33 + 1.2 * (TAU * 0.5 * i as f64 / FS).sin());
    hybrid.reset(sweep(0));
    ticked.reset(sweep(0));
    let tone = |i: usize| 0.5 * (TAU * 1_000.0 * i as f64 / FS).sin();
    let a = run(&mut hybrid, tone, sweep, n);
    let b = run(&mut ticked, tone, sweep, n);
    let residual: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
    let window = 960 * 8;
    let mut worst = -300.0f64;
    let mut worst_step = 0.0f64;
    let mut last_level: Option<f64> = None;
    for start in (window..n - window).step_by(window / 2) {
        let span = start..start + window;
        let level = 20.0 * rms(&a[span.clone()]).log10();
        let res = 20.0 * (rms(&residual[span.clone()]) / rms(&b[span])).log10();
        worst = worst.max(res);
        if let Some(previous) = last_level {
            worst_step = worst_step.max((level - previous).abs());
        }
        last_level = Some(level);
    }
    println!("worst residual {worst:.1} dBc, worst level step {worst_step:.4} dB");
    assert!(worst < -80.0, "the handover is heard at {worst} dBc");
    assert!(worst_step < 0.05, "the level stepped {worst_step} dB");
}

/// **Test 5, fast.** A 20 Hz square throws the clock across the handover
/// forty times a second, each throw landing deep on the other side, under
/// a 12 kHz tone, where the hold's droop differs most between the two
/// reads. Against the same line held tick by tick it stays within −50 dBc,
/// and its biggest step from one sample to the next is no bigger than the
/// tick-by-tick line's: the handovers make no clicks of their own.
#[test]
fn a_fast_sweep_across_the_handover_cannot_be_heard_either() {
    let (mut hybrid, mut ticked) = (line(), line());
    ticked.force_ticks = true;
    let n = FS as usize;
    let sweep = |i: usize| if (i as f64 * 20.0 / FS).fract() < 0.5 { ms(2.0) } else { ms(9.0) };
    hybrid.reset(sweep(0));
    ticked.reset(sweep(0));
    let tone = |i: usize| 0.5 * (TAU * 12_000.0 * i as f64 / FS).sin();
    let a = run(&mut hybrid, tone, sweep, n);
    let b = run(&mut ticked, tone, sweep, n);
    let settled = &a[n / 4..];
    let residual: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
    let gap = 20.0 * (rms(&residual[n / 4..]) / rms(&b[n / 4..])).log10();
    let step = |x: &[f32]| x.windows(2).map(|w| f64::from((w[1] - w[0]).abs())).fold(0.0, f64::max);
    let (hybrid_step, ticked_step) = (step(settled), step(&b[n / 4..]));
    println!("fast handovers: residual {gap:.1} dBc, biggest step {hybrid_step:.4} against {ticked_step:.4}");
    assert!(gap < -50.0);
    assert!(hybrid_step <= ticked_step * 1.02);
}

/// The line is a function of what went in and nothing else: two lines fed
/// the same are the same to the bit, and a reset makes a line new again.
#[test]
fn the_line_is_deterministic_and_a_reset_is_complete() {
    let (mut a, mut b) = (line(), line());
    let input = |i: usize| ((i * 7_919) % 1_013) as f64 / 506.5 - 1.0;
    let delay = |i: usize| ms(3.0 + 2.5 * (TAU * 3.0 * i as f64 / FS).sin());
    a.reset(delay(0));
    b.reset(delay(0));
    let first = run(&mut a, input, delay, 20_000);
    assert_eq!(first, run(&mut b, input, delay, 20_000));
    a.reset(delay(0));
    assert_eq!(first, run(&mut a, input, delay, 20_000), "a reset left something behind");
}
