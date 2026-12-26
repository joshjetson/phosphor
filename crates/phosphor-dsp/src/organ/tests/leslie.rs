//! The Leslie: its rotors' speeds and how they get there, each rotor's
//! Doppler, the crossover, and what the player's controllers do to it.

use std::f64::consts::{PI, TAU};

use super::{organ_with, render, RATE};
use crate::filter::OnePole;
use crate::organ::leslie::cabinet::{DRUM_SWING, DRUM_THROB, HORN_RADIUS, MIC_DISTANCE};
use crate::organ::leslie::motor::Motor;
use crate::organ::leslie::rotor::{path, SOUND};
use crate::organ::leslie::{Crossover, Leslie, Settings, Speed};
use crate::organ::*;
use crate::testkit::{fm_deviation, track_component};
use phosphor_plugin::Plugin;

const BLOCK: usize = 128;

fn settings(speed: Speed) -> Settings {
    Settings { speed, bypass: false, horn_db: 0.0, ramp: 1.0, spread: PI }
}

/// A tone at `hz` through a Leslie already turning at `speed`, for
/// `seconds`: both microphones.
fn through(speed: Speed, hz: f64, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let mut leslie = Leslie::new(RATE);
    leslie.reset(settings(speed));
    let frames = (seconds * RATE) as usize;
    let (mut left, mut right) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    for start in (0..frames).step_by(BLOCK) {
        leslie.begin_block(settings(speed), BLOCK);
        for n in start..start + BLOCK {
            let (l, r) = leslie.play((0.3 * (TAU * hz * n as f64 / RATE).sin()) as f32);
            left.push(l);
            right.push(r);
        }
    }
    (left, right)
}

/// How fast a rotor turns, from what one microphone hears of a steady tone
/// with period `period` samples: the level, a tone's period at a time, every
/// few samples, and the lag at which that pattern best repeats near
/// `expected` turns a second. With the walls' reflections the level ripples
/// many times a turn, but the whole pattern repeats exactly once a turn.
fn rotation_hz(signal: &[f32], period: usize, expected: f64) -> f64 {
    const HOP: usize = 8;
    let level: Vec<f64> = signal
        .windows(period)
        .step_by(HOP)
        .map(|w| w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt())
        .collect();
    let mean = level.iter().sum::<f64>() / level.len() as f64;
    let level: Vec<f64> = level.iter().map(|v| v - mean).collect();
    let rate = RATE / HOP as f64;
    let around = (rate / expected) as usize;
    let score = |lag: usize| -> f64 {
        let n = level.len() - lag;
        level[..n].iter().zip(&level[lag..]).map(|(a, b)| a * b).sum::<f64>() / n as f64
    };
    let (lo, hi) = (around * 95 / 100, around * 105 / 100);
    let best = (lo..=hi).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap();
    let (a, b, c) = (score(best - 1), score(best), score(best + 1));
    let shift = 0.5 * (a - c) / (a - 2.0 * b + c);
    rate / (best as f64 + shift)
}

/// The horn and the drum turn at the speeds measured on a 147, fast and
/// slow, to one per cent: heard on a treble tone (the horn) and a bass one
/// (the drum).
#[test]
fn the_rotors_turn_at_the_measured_speeds() {
    for (speed, horn, drum) in [(Speed::Fast, 400.0 / 60.0, 342.0 / 60.0), (Speed::Slow, 48.0 / 60.0, 40.0 / 60.0)] {
        let seconds = if speed == Speed::Fast { 2.0 } else { 5.0 };
        let (treble, _) = through(speed, 4_000.0, seconds);
        let measured = rotation_hz(&treble, 12, horn);
        assert!((measured / horn - 1.0).abs() < 0.01, "{speed:?} horn {measured} against {horn}");
        let (bass, _) = through(speed, 100.0, seconds);
        let measured = rotation_hz(&bass, 480, drum);
        assert!((measured / drum - 1.0).abs() < 0.01, "{speed:?} drum {measured} against {drum}");
    }
}

/// Each motor approaches its speed with its own time constant, up and
/// down, and the ramp control scales them all.
#[test]
fn the_motors_ramp_with_their_time_constants() {
    let tau = |mut motor: Motor, from: Speed, to: Speed, ramp: f64| {
        motor.settle(from);
        let (start, target) = (motor.target(from), motor.target(to));
        let step = 0.001;
        let mut t = 0.0;
        loop {
            let (_, now) = motor.run(to, step, ramp);
            t += step;
            if (now - start) / (target - start) >= 1.0 - (-1.0f64).exp() {
                return t;
            }
        }
    };
    for (motor, up, down) in [(Motor::HORN, 0.7, 0.9), (Motor::DRUM, 4.0, 1.4)] {
        assert!((tau(motor, Speed::Slow, Speed::Fast, 1.0) / up - 1.0).abs() < 0.01);
        assert!((tau(motor, Speed::Fast, Speed::Slow, 1.0) / down - 1.0).abs() < 0.01);
        assert!((tau(motor, Speed::Slow, Speed::Fast, 2.0) / (2.0 * up) - 1.0).abs() < 0.01);
    }
}

/// Stop brakes both rotors to a standstill: then nothing in the sound
/// moves.
#[test]
fn stop_brakes_the_rotors() {
    let mut horn = Motor::HORN;
    horn.settle(Speed::Fast);
    let (_, left) = horn.run(Speed::Stop, 10.0, 1.0);
    assert!(left < 0.01, "{left}");
    let (treble, _) = through(Speed::Stop, 4_000.0, 1.0);
    let level: Vec<f64> = treble[12_000..].as_chunks::<12>().0.iter().map(|w| w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()).collect();
    let (low, high) = level.iter().fold((f64::MAX, 0.0f64), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(10.0 * (high / low).log10() < 0.1);
}

/// How far a tone at `hz` through a Leslie turning fast wavers in pitch at
/// `rate` turns a second, as a fraction of its frequency.
fn wavering(hz: f64, rate: f64, speed: Speed) -> f64 {
    let (left, _) = through(speed, hz, 2.0);
    let track = fm_deviation(&left[(0.2 * RATE) as usize..], hz, RATE);
    track_component(&track, rate, RATE)
}

/// A Doppler shift is a source's speed toward the microphone over the
/// speed of sound: a source `r` from the axis changes its path at most r·ω,
/// where it moves straight at the microphone.
///
/// The horn's mouth travels its radius, and a treble tone wavers near that
/// (the base leak and the walls' reflections, arriving at other angles, mix
/// with it): about ±36 cents fast. The drum's sound leaves from much nearer
/// the axis ([`DRUM_SWING`]), and its throb's moving corner adds a delay
/// that swings in step with the path, so a bass tone wavers by the two
/// together: under half the horn's.
#[test]
fn each_rotor_shifts_the_pitch_by_its_speed_over_sound() {
    let steepest = (0..100_000)
        .map(|i| TAU * f64::from(i) / 100_000.0)
        .map(|theta| (path((theta + 1.0e-7).cos(), HORN_RADIUS, MIC_DISTANCE) - path(theta.cos(), HORN_RADIUS, MIC_DISTANCE)) / 1.0e-7)
        .fold(0.0f64, |m, d| m.max(d.abs()));
    assert!((steepest / HORN_RADIUS - 1.0).abs() < 1.0e-3, "{steepest}");

    let (horn_hz, drum_hz) = (400.0 / 60.0, 342.0 / 60.0);
    let horn_doppler = HORN_RADIUS * TAU * horn_hz / SOUND;
    let horn = wavering(4_000.0, horn_hz, Speed::Fast);
    assert!((0.5..1.1).contains(&(horn / horn_doppler)), "horn {horn} against {horn_doppler}");

    // A one-pole's delay at low frequencies is (1 − a)/a samples: the
    // throb's swings between its two corners, half of that either way.
    let delay = |hz: f64| {
        let a = OnePole::coefficient(hz, RATE);
        (1.0 - a) / a / RATE
    };
    let throb_swing = SOUND * 0.5 * (delay(DRUM_THROB.1) - delay(DRUM_THROB.0));
    let drum_expected = (DRUM_SWING + throb_swing) * TAU * drum_hz / SOUND;
    let drum = wavering(150.0, drum_hz, Speed::Fast);
    assert!((0.8..1.1).contains(&(drum / drum_expected)), "drum {drum} against {drum_expected}");
    assert!(drum < 0.5 * horn, "the drum wavers {drum}, the horn {horn}");
    assert!(wavering(4_000.0, horn_hz, Speed::Stop) < 1.0e-4);
    assert!(wavering(150.0, drum_hz, Speed::Stop) < 1.0e-4);
}

/// The crossover's two halves add back to the input, flat to half a
/// decibel across the band.
#[test]
fn the_crossover_sums_flat() {
    for hz in [40.0, 200.0, 800.0, 3_200.0, 12_800.0] {
        let mut crossover = Crossover::new(RATE);
        let n = RATE as usize;
        let (mut peak_in, mut peak_out) = (0.0f64, 0.0f64);
        for i in 0..n {
            let x = (TAU * hz * i as f64 / RATE).sin();
            let (low, high) = crossover.split(x);
            if i > n / 2 {
                peak_in = peak_in.max(x.abs());
                peak_out = peak_out.max((low + high).abs());
            }
        }
        let db = 20.0 * (peak_out / peak_in).log10();
        assert!(db.abs() < 0.5, "{hz} Hz: {db:.2} dB");
    }
}

/// The bypass switch fades over a few milliseconds rather than jumping, and
/// a cabinet switched back in plays what is being played now: past the
/// fade it sounds exactly as one that was never bypassed.
#[test]
fn bypass_fades_and_comes_back_current() {
    let tone = |n: usize| (0.3 * (TAU * 1_000.0 * n as f64 / RATE).sin()) as f32;
    let (mut switched, mut steady) = (Leslie::new(RATE), Leslie::new(RATE));
    switched.reset(settings(Speed::Fast));
    steady.reset(settings(Speed::Fast));
    // In for a fifth of a second, out for a fifth, back in for a fifth.
    let fifth = (0.2 * RATE) as usize / BLOCK * BLOCK;
    let fade = (0.015 * RATE) as usize;
    let (mut out, mut reference) = (Vec::new(), Vec::new());
    for start in (0..3 * fifth).step_by(BLOCK) {
        let bypass = (fifth..2 * fifth).contains(&start);
        switched.begin_block(Settings { bypass, ..settings(Speed::Fast) }, BLOCK);
        steady.begin_block(settings(Speed::Fast), BLOCK);
        for n in start..start + BLOCK {
            out.push(switched.play(tone(n)).0);
            reference.push(steady.play(tone(n)).0);
        }
    }
    // A click is a step between neighbouring samples bigger than either
    // the cabinet or the wire ever takes.
    let steepest = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let wire: Vec<f32> = (0..3 * fifth).map(tone).collect();
    let allowed = steepest(&reference).max(steepest(&wire));
    assert!(steepest(&out) <= 1.05 * allowed, "a click: {} against {allowed}", steepest(&out));
    for n in fifth + fade..2 * fifth {
        assert_eq!(out[n], wire[n], "not a wire at {n}");
    }
    // From the first sample back, the cabinet's share is the cabinet that
    // never left: nothing left over in its lines from before the bypass.
    for n in 2 * fifth..3 * fifth {
        let share = ((n - 2 * fifth + 1) as f32 / fade as f32).min(1.0);
        let expected = share * reference[n] + (1.0 - share) * wire[n];
        assert!((out[n] - expected).abs() < 1.0e-3, "stale at {n}: {} against {expected}", out[n]);
    }
}

/// Bypassed it is a wire; with the microphones together it is mono.
#[test]
fn bypass_is_a_wire_and_no_spread_is_mono() {
    let mut leslie = Leslie::new(RATE);
    let bypassed = Settings { bypass: true, ..settings(Speed::Fast) };
    leslie.reset(bypassed);
    leslie.begin_block(bypassed, BLOCK);
    for i in 0..BLOCK {
        let x = i as f32 / BLOCK as f32 - 0.5;
        assert_eq!(leslie.play(x), (x, x));
    }
    let mut leslie = Leslie::new(RATE);
    for start in (0..4_800).step_by(BLOCK) {
        leslie.begin_block(Settings { spread: 0.0, ..settings(Speed::Fast) }, BLOCK);
        for n in start..start + BLOCK {
            let (l, r) = leslie.play((TAU * 1_000.0 * n as f64 / RATE).sin() as f32);
            assert_eq!(l, r);
        }
    }
}

/// On the organ: the mod wheel past 72 sends the Leslie fast; the sustain
/// pedal does nothing until SUS PED says it is the Leslie's, then each press
/// toggles it.
#[test]
fn the_wheel_and_the_pedal_move_the_leslie() {
    let horn_rate = |events: &[(usize, u8, u8, u8)], sustain: bool, expected: f64| {
        let mut p = PARAM_DEFAULTS;
        for index in (0..PARAM_COUNT).filter(|&i| is_drawbar(i)) {
            p[index] = 0.0;
        }
        p[P_UPPER_B + 2] = 1.0;
        p[P_PERC] = 0.0;
        p[P_VIB_UPPER] = 0.0;
        p[P_SUSTAIN] = if sustain { 1.0 } else { 0.0 };
        let mut organ = organ_with(p);
        organ.set_parameter(P_ROTOR, 0.0);
        let mut all = vec![(0, 0x90, 96, 100)];
        all.extend_from_slice(events);
        let out = render(&mut organ, &all, (8.0 * RATE) as usize);
        // C7's 8' (2.1 kHz) is the horn's; the last five seconds are long
        // after any ramp.
        rotation_hz(&out[(3.0 * RATE) as usize..], 23, expected)
    };
    let (fast, slow) = (400.0 / 60.0, 48.0 / 60.0);
    assert!((horn_rate(&[(0, 0xB0, 1, 127)], false, fast) / fast - 1.0).abs() < 0.01);
    assert!((horn_rate(&[(0, 0xB0, 64, 127)], true, fast) / fast - 1.0).abs() < 0.01);
    assert!((horn_rate(&[(0, 0xB0, 64, 127)], false, slow) / slow - 1.0).abs() < 0.01, "the pedal moved it");
    let back = [(0, 0xB0, 64, 127), (4_800, 0xB0, 64, 0), (9_600, 0xB0, 64, 127)];
    assert!((horn_rate(&back, true, slow) / slow - 1.0).abs() < 0.01, "a second press did not bring it back");
}
