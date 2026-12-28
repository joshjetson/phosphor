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
pub(super) fn cost(settings: &[(usize, f32)], moves: Moves) -> (f64, f64) {
    (0..3).map(|_| run_once(settings, moves)).fold((f64::MAX, f64::MAX), |(a, w), (b, v)| (a.min(b), w.min(v)))
}

/// What happens to the controls along the way, block by block.
type Moves = fn(usize, &mut PitchShifter);

/// One scene: its name, its settings, and what moves.
type Scene = (&'static str, Vec<(usize, f32)>, Moves);

/// Nothing moves.
fn still(_: usize, _: &mut PitchShifter) {}

/// The pitch walks somewhere new every quarter second, gliding.
fn walking(block: usize, p: &mut PitchShifter) {
    if block.is_multiple_of(94) {
        p.set_param_natural(PARAM_GLIDE, 200.0);
        p.set_param_natural(PARAM_SEMI, ((block / 94 * 7) % 25) as f32 - 12.0);
    }
}

/// The mode changes every second, round all three.
fn changing(block: usize, p: &mut PitchShifter) {
    if block.is_multiple_of(375) {
        p.set_param_natural(PARAM_SEMI, 5.0);
        p.set_param_natural(PARAM_MODE, ((block / 375) % 3) as f32);
    }
}

/// The bypass thrown every half second: rested, then lifted, clean priming
/// each time it is lifted.
fn bypassing(block: usize, p: &mut PitchShifter) {
    if block.is_multiple_of(188) {
        p.set_bypassed((block / 188).is_multiple_of(2));
    }
}

fn run_once(settings: &[(usize, f32)], moves: Moves) -> (f64, f64) {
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
    for (index, chunk) in input.chunks(BLOCK).enumerate() {
        left[..chunk.len()].copy_from_slice(chunk);
        right[..chunk.len()].copy_from_slice(chunk);
        let block = Instant::now();
        moves(index, &mut p);
        p.process(&mut left[..chunk.len()], &mut right[..chunk.len()]);
        worst = worst.max(block.elapsed().as_secs_f64() / budget);
    }
    (start.elapsed().as_secs_f64() / SECONDS as f64, worst)
}

/// The worst 128-frame block of a scene at `rate`, against the time the
/// block lasts: each block the least it took over five runs, so what is
/// measured is the work and not what the machine's other work did to it.
fn worst_block(rate: f64, settings: &[(usize, f32)]) -> f64 {
    let n = rate as usize * 4;
    let input: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / rate;
            (0.2 * ((TAU * 220.0 * t).sin() + (TAU * 277.18 * t).sin() + (TAU * 41.2 * t).sin())) as f32
        })
        .collect();
    let mut least = vec![f64::MAX; n / BLOCK];
    for _ in 0..5 {
        let mut p = shifter(rate, settings);
        let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        for (block, chunk) in input.as_chunks::<BLOCK>().0.iter().enumerate() {
            left.copy_from_slice(chunk);
            right.copy_from_slice(chunk);
            let start = Instant::now();
            p.process(&mut left, &mut right);
            least[block] = least[block].min(start.elapsed().as_secs_f64());
        }
    }
    // From the second second on: the first touches every buffer the
    // shifter was built with, which is the machine mapping memory in.
    least[rate as usize / BLOCK..].iter().copied().fold(0.0, f64::max) / (BLOCK as f64 / rate)
}

/// **A search grows no faster with the rate than the plain processing
/// does.** A 128-frame block at 192 kHz lasts a quarter of one at 48 and
/// holds the same 128 frames of work, so every effect's share of it is
/// four times as much there — the shifter's at no shift too. What a
/// search must not do is grow faster: every mode's worst block at 96 and
/// 192 kHz is within a fifth of its worst at 48 kHz scaled by the rate,
/// and at 48 kHz well under the block. (Before the searches read the same
/// 96 kHz at every rate and were spread over the milliseconds before a
/// join, the harmonizer's worst block grew with the square of the rate:
/// 33% at 96 kHz, up to 980% at 192, on a loaded machine.)
#[test]
#[ignore = "timing: run alone in a release build"]
fn a_search_costs_the_same_at_any_rate() {
    let scenes: [(&str, Vec<(usize, f32)>); 6] = [
        ("tape, no shift", vec![]),
        ("tape +5", vec![(PARAM_SEMI, 5.0)]),
        ("tape +12", vec![(PARAM_SEMI, 12.0)]),
        ("tape -12", vec![(PARAM_SEMI, -12.0)]),
        ("harmonizer +7", vec![(PARAM_MODE, 1.0), (PARAM_SEMI, 7.0)]),
        ("harmonizer -12, detuned", vec![(PARAM_MODE, 1.0), (PARAM_SEMI, -12.0), (PARAM_DETUNE, 20.0)]),
    ];
    let measured = scenes.map(|(name, settings)| (name, [48_000.0, 96_000.0, 192_000.0].map(|rate| worst_block(rate, &settings))));
    for (name, at) in &measured {
        println!("{name:>24}: worst block {:.1}% at 48 kHz, {:.1}% at 96, {:.1}% at 192", 100.0 * at[0], 100.0 * at[1], 100.0 * at[2]);
    }
    for (name, at) in measured {
        for (times, worst) in [(2.0, at[1]), (4.0, at[2])] {
            let scaled = 1.2 * times * at[0];
            assert!(worst <= scaled, "{name} at {}x the rate: worst block {:.1}% against {:.1}%", times, 100.0 * worst, 100.0 * scaled);
        }
        assert!(at[0] < 0.15, "{name}: a worst block of {:.1}% at 48 kHz", 100.0 * at[0]);
    }
}

#[test]
#[ignore = "timing: run alone in a release build"]
fn one_shifter_costs_little() {
    let (harmonizer, clean) = ((PARAM_MODE, 1.0), (PARAM_MODE, 2.0));
    let scenes: [Scene; 14] = [
        ("tape, no shift", vec![], still),
        ("tape +5", vec![(PARAM_SEMI, 5.0)], still),
        ("tape -12", vec![(PARAM_SEMI, -12.0)], still),
        ("tape +12", vec![(PARAM_SEMI, 12.0)], still),
        ("tape, pitch walking", vec![], walking),
        ("harmonizer +7", vec![harmonizer, (PARAM_SEMI, 7.0)], still),
        ("harmonizer +7, fb 60, delay 50", vec![harmonizer, (PARAM_SEMI, 7.0), (PARAM_FEEDBACK, 60.0), (PARAM_DELAY, 50.0)], still),
        ("harmonizer doubler (detune 8)", vec![harmonizer, (PARAM_DETUNE, 8.0), (PARAM_DELAY, 12.0)], still),
        ("clean +5", vec![clean, (PARAM_SEMI, 5.0)], still),
        ("clean -12", vec![clean, (PARAM_SEMI, -12.0)], still),
        ("clean +3, formants kept", vec![clean, (PARAM_SEMI, 3.0), (PARAM_FORMANT, 1.0)], still),
        ("clean, pitch walking", vec![clean], walking),
        ("modes changing every second", vec![], changing),
        ("clean +5, bypass thrown", vec![clean, (PARAM_SEMI, 5.0)], bypassing),
    ];
    for (name, settings, moves) in scenes {
        let (average, worst) = cost(&settings, moves);
        println!("{name:>32}: {:.2}% of one core, worst block {:.1}% of its time", 100.0 * average, 100.0 * worst);
    }
}
