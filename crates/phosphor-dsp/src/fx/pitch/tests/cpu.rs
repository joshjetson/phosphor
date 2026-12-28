//! Test 9: what one stereo shifter costs, on average and in its worst
//! block. Run on its own in a release build, since a debug build's timing
//! says nothing:
//!
//!     cargo test -p phosphor-dsp --release --lib fx::pitch::tests::cpu -- --ignored --nocapture

use std::time::Instant;

use super::*;

/// The block the worst case is measured in: a small device buffer.
const BLOCK: usize = 128;

/// Seconds of audio run through each scene.
const SECONDS: usize = 10;

/// The share of one core a scene costs at 48 kHz, on average and in its
/// worst block against the time that block lasts: the least of three runs
/// each, so a busy machine's other work does not count against it.
pub(super) fn cost(settings: &[(usize, f32)]) -> (f64, f64) {
    (0..3).map(|_| run_once(settings)).fold((f64::MAX, f64::MAX), |(a, w), (b, v)| (a.min(b), w.min(v)))
}

fn run_once(settings: &[(usize, f32)]) -> (f64, f64) {
    let mut p = shifter(FS, settings);
    let n = SECONDS * FS as usize;
    let input = (0..n).map(|i| {
        let t = i as f64 / FS;
        (0.2 * ((TAU * 220.0 * t).sin() + (TAU * 277.18 * t).sin() + (TAU * 329.63 * t).sin())) as f32
    });
    let input: Vec<f32> = input.collect();
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let budget = BLOCK as f64 / FS;
    let mut worst = 0.0f64;
    let start = Instant::now();
    for chunk in input.chunks(BLOCK) {
        left[..chunk.len()].copy_from_slice(chunk);
        right[..chunk.len()].copy_from_slice(chunk);
        let block = Instant::now();
        p.process(&mut left[..chunk.len()], &mut right[..chunk.len()]);
        worst = worst.max(block.elapsed().as_secs_f64() / budget);
    }
    (start.elapsed().as_secs_f64() / SECONDS as f64, worst)
}

#[test]
#[ignore = "timing: run alone in a release build"]
fn one_shifter_costs_little() {
    let harmonizer = (PARAM_MODE, 1.0);
    let scenes: [(&str, Vec<(usize, f32)>); 10] = [
        ("tape, no shift", vec![]),
        ("tape +5", vec![(PARAM_SEMI, 5.0)]),
        ("tape -12", vec![(PARAM_SEMI, -12.0)]),
        ("tape +12", vec![(PARAM_SEMI, 12.0)]),
        ("harmonizer +7", vec![harmonizer, (PARAM_SEMI, 7.0)]),
        ("harmonizer +7, fb 60, delay 50", vec![harmonizer, (PARAM_SEMI, 7.0), (PARAM_FEEDBACK, 60.0), (PARAM_DELAY, 50.0)]),
        ("harmonizer doubler (detune 8)", vec![harmonizer, (PARAM_DETUNE, 8.0), (PARAM_DELAY, 12.0)]),
        ("clean +5", vec![(PARAM_MODE, 2.0), (PARAM_SEMI, 5.0)]),
        ("clean -12", vec![(PARAM_MODE, 2.0), (PARAM_SEMI, -12.0)]),
        ("clean +3, formants kept", vec![(PARAM_MODE, 2.0), (PARAM_SEMI, 3.0), (PARAM_FORMANT, 1.0)]),
    ];
    for (name, settings) in scenes {
        let (average, worst) = cost(&settings);
        println!("{name:>28}: {:.2}% of one core, worst block {:.1}% of its time", 100.0 * average, 100.0 * worst);
    }
}
