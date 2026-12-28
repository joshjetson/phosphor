//! A delay line changing how late it is while sound goes through: no gap,
//! no click, and once across, exactly the new delay.

use super::compensation::{DelayLine, RETIME_SECONDS};

const RATE: f64 = 48_000.0;

fn step() -> f64 {
    1.0 / (RETIME_SECONDS * RATE)
}

/// Noise between −½ and ½, the same every run.
fn noise(frames: usize) -> Vec<f32> {
    let mut state = 0x9e37_79b9_u32;
    (0..frames)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(state >> 8) / f64::from(1u32 << 24) - 0.5) as f32
        })
        .collect()
}

fn tone(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (0.5 * (std::f64::consts::TAU * 440.0 * i as f64 / RATE).sin()) as f32).collect()
}

/// `x` through `line` in blocks of 128, `change` run on it before the
/// block that starts at frame `at`.
fn through(line: &mut DelayLine, x: &[f32], at: usize, mut change: impl FnMut(&mut DelayLine)) -> Vec<f32> {
    let mut out = x.to_vec();
    let mut right = x.to_vec();
    for (start, (l, r)) in (0..).step_by(128).zip(out.chunks_mut(128).zip(right.chunks_mut(128))) {
        if start == at {
            change(line);
        }
        line.process(l, r);
    }
    assert_eq!(out, right, "the two sides parted");
    out
}

/// The quietest 5 ms of `y` from `from` to `to`, as RMS.
fn quietest(y: &[f32], from: usize, to: usize) -> f64 {
    y[from..to]
        .chunks(240)
        .map(|w| (w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / w.len() as f64).sqrt())
        .fold(f64::INFINITY, f64::min)
}

/// The largest step from one sample to the next in `y[from..to]`.
fn largest_step(y: &[f32], from: usize, to: usize) -> f32 {
    y[from..to].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// **No gap**: a line keeping its strip's past moves from 32 frames to
/// 12 000 and back while noise plays. Through each crossing the sound
/// never drops below 60% of its level — two unrelated stretches of noise
/// crossed linearly dip to 71% at the middle — and once across, every
/// sample is exactly the input the new delay back.
#[test]
fn a_line_moves_to_a_new_delay_without_a_gap() {
    for (before, after) in [(32, 12_000), (12_000, 32)] {
        let x = noise(48_000);
        let mut line = DelayLine::keeping(before, 12_000);
        let y = through(&mut line, &x, 24_064, |l| l.retime(after, step()));
        let steady = quietest(&y, 12_800, 24_064);
        let crossing = quietest(&y, 24_064, 24_064 + 960);
        println!("{before} to {after}: quietest 5 ms steady {steady:.3}, crossing {crossing:.3}");
        assert!(crossing >= 0.6 * steady, "{before} to {after}: the sound fell to {crossing:.3} from {steady:.3}");
        for i in 24_064 + 960..x.len() {
            assert_eq!(y[i], x[i - after], "{before} to {after}: frame {i} is not the input {after} back");
        }
    }
}

/// **No click**: a tone through a line moving from 32 frames to 12 000,
/// and back, never steps further from one sample to the next than the tone
/// itself does, give or take a tenth.
#[test]
fn a_line_moving_its_delay_does_not_click() {
    for (before, after) in [(32, 12_000), (12_000, 32)] {
        let x = tone(48_000);
        let mut line = DelayLine::keeping(before, 12_000);
        let y = through(&mut line, &x, 24_064, |l| l.retime(after, step()));
        let steady = largest_step(&y, 12_800, 24_064);
        let crossing = largest_step(&y, 24_000, 24_064 + 1_100);
        println!("{before} to {after}: largest step steady {steady:.4}, crossing {crossing:.4}");
        assert!(crossing <= 1.1 * steady, "{before} to {after}: a step of {crossing:.4} against the tone's {steady:.4}");
    }
}

/// **A new line takes over the old one's past**: when a chain edit gives a
/// strip a line keeping more, the new line starts from the old one's sound
/// and delay and moves to its own from there, never from silence.
#[test]
fn a_new_line_takes_up_where_the_old_left_off() {
    let x = noise(24_000);
    let mut old = DelayLine::keeping(32, 2_000);
    let mut new = DelayLine::keeping(1_500, 8_000);
    let y = through(&mut old, &x[..12_032], usize::MAX, |_| {});
    new.take_over(&old, step());
    let rest = through(&mut new, &x[12_032..], usize::MAX, |_| {});
    let y: Vec<f32> = y.into_iter().chain(rest).collect();
    // The first frame is the first step of the crossing: all but a
    // thousandth the old delay's sound.
    assert!((y[12_032] - x[12_032 - 32]).abs() < 2e-3, "the new line did not start at the old one's delay");
    for i in 12_032 + 960..x.len() {
        assert_eq!(y[i], x[i - 1_500], "frame {i} is not the input 1 500 back");
    }
    assert!(quietest(&y, 12_032, 12_032 + 960) >= 0.6 * quietest(&y, 6_000, 12_000), "the crossing fell silent");
}

/// A delay asked for while a crossing is under way begins once it lands,
/// so a line changed twice in quick succession is never between three.
#[test]
fn a_second_change_waits_for_the_first_to_land() {
    let x = noise(24_000);
    let mut line = DelayLine::keeping(32, 4_000);
    let mut out = x.clone();
    let mut right = x.clone();
    for (block, (l, r)) in out.chunks_mut(128).zip(right.chunks_mut(128)).enumerate() {
        match block {
            50 => line.retime(2_000, step()),
            52 => line.retime(4_000, step()),
            _ => {}
        }
        line.process(l, r);
    }
    // The first crossing takes 960 frames from block 50; the second begins
    // at the first block after it lands and is over 960 frames later.
    let settled = 50 * 128 + 8 * 128 + 960;
    for i in settled..x.len() {
        assert_eq!(out[i], x[i - 4_000], "frame {i}");
    }
}
