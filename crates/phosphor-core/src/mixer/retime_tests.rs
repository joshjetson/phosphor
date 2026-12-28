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
        let y = through(&mut line, &x, 24_064, |l| l.retime(after, step(), 0));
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
        let y = through(&mut line, &x, 24_064, |l| l.retime(after, step(), 0));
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
    // As a plan does: the old line told the new delay, then taken over.
    old.retime(1_500, step(), 0);
    new.take_over(&old);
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
            50 => line.retime(2_000, step(), 0),
            52 => line.retime(4_000, step(), 0),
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

/// A change asked to wait — while a pitch shifter primes its clean mode —
/// holds the old delay exactly until the wait has run out at the top of a
/// block, then crosses, exactly as the effect does.
#[test]
fn a_change_asked_to_wait_crosses_when_the_wait_runs_out() {
    let x = noise(24_000);
    let mut line = DelayLine::keeping(32, 4_000);
    let y = through(&mut line, &x, 50 * 128, |l| l.retime(2_000, step(), 640));
    // Asked at block 50 with 640 frames to wait: five blocks, crossing from
    // block 55.
    let crossing = 55 * 128;
    for i in 1_000..crossing {
        assert_eq!(y[i], x[i - 32], "frame {i} left the old delay before the wait ran out");
    }
    assert_ne!(y[crossing + 1], x[crossing + 1 - 32], "the crossing did not begin when the wait ran out");
    for i in crossing + 960..x.len() {
        assert_eq!(y[i], x[i - 2_000], "frame {i}");
    }
}

/// Two effects on one strip moved in the same frame — one into clean, one
/// not — and the line waits the longer before it crosses.
#[test]
fn two_changes_at_once_wait_the_longer() {
    let x = noise(24_000);
    let mut line = DelayLine::keeping(32, 4_000);
    let y = through(&mut line, &x, 50 * 128, |l| {
        l.retime(2_000, step(), 640);
        l.retime(2_500, step(), 0);
    });
    let crossing = 50 * 128 + 640;
    for i in 1_000..crossing {
        assert_eq!(y[i], x[i - 32], "frame {i} left the old delay before the longer wait ran out");
    }
    for i in crossing + 960..x.len() {
        assert_eq!(y[i], x[i - 2_500], "frame {i}");
    }
}

/// A panic silences what a line holds — a tail like any other — but a
/// change waiting keeps its time, in step with the effects that keep
/// theirs: the crossing comes on the same frame, from silence.
#[test]
fn a_panic_silences_a_line_and_keeps_its_change() {
    let x = noise(24_000);
    let mut line = DelayLine::keeping(32, 4_000);
    let panic = 52 * 128;
    let mut out = x.clone();
    let mut right = x.clone();
    for (block, (l, r)) in out.chunks_mut(128).zip(right.chunks_mut(128)).enumerate() {
        match block {
            50 => line.retime(2_000, step(), 640),
            52 => line.silence(),
            _ => {}
        }
        line.process(l, r);
    }
    assert!(out[panic..panic + 32].iter().all(|&v| v == 0.0), "the line played what it held before the panic");
    for i in panic + 32..50 * 128 + 640 {
        assert_eq!(out[i], x[i - 32], "frame {i}");
    }
    // Across, the new delay reaches back past the panic for a while —
    // silence — then gives the input from 2 000 frames before.
    let across = 50 * 128 + 640 + 960;
    assert!(out[across..panic + 2_000].iter().all(|&v| v == 0.0), "the new delay played what was held before the panic");
    for i in panic + 2_000..x.len() {
        assert_eq!(out[i], x[i - 2_000], "frame {i}: the change lost its time");
    }
}

/// What growing costs: a line keeping 32 768 frames of past — twice a
/// block's budget — taken over by a bigger one. Run alone in a release
/// build, since a debug build's timing says nothing:
///
///     cargo test -p phosphor-core --release --lib take_over_costs -- --ignored --nocapture
#[test]
#[ignore = "timing: run alone in a release build"]
fn a_take_over_costs_a_sliver_of_a_block() {
    let mut old = DelayLine::keeping(0, 32_767);
    let mut past = noise(32_768);
    let mut right = past.clone();
    old.process(&mut past, &mut right);
    let mut best = f64::MAX;
    for _ in 0..20 {
        let mut new = DelayLine::keeping(0, 65_535);
        let start = std::time::Instant::now();
        new.take_over(&old);
        best = best.min(start.elapsed().as_secs_f64());
        assert_eq!(new.frames(), 0);
    }
    let block = 128.0 / RATE;
    println!("a take-over of 32 768 frames: {:.1} µs, {:.1}% of a 128-frame block", best * 1e6, 100.0 * best / block);
}

/// A steady tone, the instrument of the growing test.
struct Tone(u64);

impl phosphor_plugin::Plugin for Tone {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "tone".into(),
            version: String::new(),
            author: String::new(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], _: &[phosphor_plugin::MidiEvent]) {
        let frames = outputs.first().map_or(0, |o| o.len());
        for i in 0..frames {
            let value = (0.1 * (std::f64::consts::TAU * 220.0 * (self.0 + i as u64) as f64 / RATE).sin()) as f32;
            for out in outputs.iter_mut() {
                out[i] = value;
            }
        }
        self.0 += frames as u64;
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
}

/// **Bigger lines take over bit by bit**: a chain edit that has every line
/// keep more past hands it over a slice a block, each line playing on
/// meanwhile — so no block copies more than its share, and the tones going
/// through never step out of their stride.
#[test]
fn bigger_lines_take_over_a_few_a_block() {
    use super::compensation::{Compensation, Latencies, TrackLatency};
    use super::*;
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(crate::engine::VuLevels::new()), clip_tx, RATE as u32, 128);
    for id in 0..8 {
        let handle = Arc::new(crate::project::TrackHandle::new(id, crate::project::TrackKind::Instrument));
        tx.send(MixerCommand::AddTrack { kind: crate::project::TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(Tone(0)) }).unwrap();
    }
    let plan = |reach: usize| {
        let tracks = (0..8).map(|id| TrackLatency { track_id: id, frames: if id == 0 { 500 } else { 0 } }).collect();
        Box::new(Compensation::plan(&Latencies { tracks, reach, ..Latencies::default() }))
    };
    tx.send(MixerCommand::SetCompensation(plan(20_000))).unwrap();
    mixer.apply_pending();
    let transport = crate::transport::Transport::new(120.0);
    let mut heard = Vec::new();
    let block = |mixer: &mut Mixer, heard: &mut Vec<f32>| {
        let mut out = [0.0f32; 256];
        mixer.process(&mut out, &[], &transport);
        heard.extend(out.chunks(2).map(|f| f[0]));
    };
    for _ in 0..200 {
        block(&mut mixer, &mut heard);
    }
    tx.send(MixerCommand::SetCompensation(plan(40_000))).unwrap();
    let mut blocks = 0;
    loop {
        block(&mut mixer, &mut heard);
        blocks += 1;
        if mixer.growing.is_none() {
            break;
        }
        assert!(blocks < 100, "the lines never finished taking over");
    }
    for _ in 0..50 {
        block(&mut mixer, &mut heard);
    }
    // Each old line keeps 20 001 frames and a block copies 16 384 of
    // them: the eight tracks' and the direct sum's 180 009 frames take
    // twelve blocks, never a line's whole past in one.
    assert_eq!(blocks, 12, "the lines took over in {blocks} blocks");
    let step = |a: usize, b: usize| heard[a..b].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let (steady, through) = (step(100 * 128, 200 * 128), step(200 * 128, heard.len()));
    assert!(through <= 1.01 * steady, "a step of {through} against the tones' {steady}");
}
