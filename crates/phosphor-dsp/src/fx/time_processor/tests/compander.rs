//! Tests 6, 7 and 8: the compander's law and timing, the distortion the
//! whole path makes, and the range between its clip and its hiss.

use super::super::compander::{Compressor, Expander, DETECTOR_SECONDS};
use super::super::line::{Line, Voicing};
use super::*;
use crate::testkit::{rms, tone_amplitude};

fn detector() -> f64 {
    1.0 - (-1.0 / (DETECTOR_SECONDS * FS)).exp()
}

/// **Test 6, the law.** Compressed and expanded with nothing between, a
/// steady tone comes back within 0.2 dB of where it went in — the chip's
/// own tracking figure — from 40 dB under the nominal −12 dBFS to 10 over.
#[test]
fn the_round_trip_is_unity_across_fifty_decibels() {
    let a = detector();
    for level_db in (-52..=-2).step_by(5) {
        let amplitude = crate::level::db_to_gain(f64::from(level_db));
        let (mut c, mut e) = (Compressor::default(), Expander::default());
        let tone = sine(1_000.0, amplitude);
        let n = (0.6 * FS) as usize;
        let out: Vec<f32> = (0..n).map(|i| e.tick(c.tick(tone(i), a), a) as f32).collect();
        let error = db(tone_amplitude(&out[n / 2..], 1_000.0, FS) / amplitude);
        println!("{level_db:>4} dBFS: round trip {error:+.3} dB");
        assert!(error.abs() <= 0.2, "{level_db} dBFS came back {error:+.3} dB");
    }
}

/// The gain a stage applies over each whole period of a 1 kHz tone, from
/// the RMS out over the RMS in: exact for a gain that holds over a period.
fn gains(input: &[f32], output: &[f32]) -> Vec<f64> {
    let period = (FS / 1_000.0) as usize;
    input.chunks(period).zip(output.chunks(period)).map(|(i, o)| rms(o) / rms(i)).collect()
}

/// When a quantity that moves exponentially first covers 63% of its way.
fn time_constant(track: &[f64], step_at: usize) -> f64 {
    let (from, to) = (track[step_at - 1], track[track.len() - 1]);
    let crossed = track[step_at..].iter().position(|&v| (v - from) / (to - from) >= 1.0 - (-1.0f64).exp()).unwrap();
    // Each entry is one millisecond; the crossing is placed within it.
    let k = step_at + crossed;
    let (a, b) = ((track[k - 1] - from) / (to - from), (track[k] - from) / (to - from));
    let target = 1.0 - (-1.0f64).exp();
    (crossed as f64 - 1.0 + (target - a) / (b - a) + 0.5) / 1_000.0
}

/// **Test 6, the timing.** A 20 dB step up and one down. The expander's
/// gain moves with its detector's time constant, 10 ms; the compressor's
/// detector watches its own output, so the square of its level settles in
/// half that. Both within 10%.
#[test]
fn the_detectors_move_at_their_design_time() {
    let a = detector();
    for (from, to) in [(0.05, 0.5), (0.5, 0.05)] {
        let n = (0.3 * FS) as usize;
        let step_at = n / 3;
        let input: Vec<f32> = (0..n)
            .map(|i| (if i < step_at { from } else { to } * (TAU * 1_000.0 * i as f64 / FS).sin()) as f32)
            .collect();
        let (mut c, mut e) = (Compressor::default(), Expander::default());
        let squeezed: Vec<f32> = input.iter().map(|&x| c.tick(f64::from(x), a) as f32).collect();
        let stretched: Vec<f32> = input.iter().map(|&x| e.tick(f64::from(x), a) as f32).collect();
        let step = step_at / (FS / 1_000.0) as usize;
        let expander = time_constant(&gains(&input, &stretched), step);
        // The compressor's level is the reference over its gain; its square
        // is what moves exponentially.
        let levels: Vec<f64> = gains(&input, &squeezed).iter().map(|g| (1.0 / g).powi(2)).collect();
        let compressor = time_constant(&levels, step);
        println!("{from} → {to}: expander {:.2} ms, compressor {:.2} ms", expander * 1e3, compressor * 1e3);
        assert!((expander / DETECTOR_SECONDS - 1.0).abs() <= 0.1, "expander {expander}");
        assert!((compressor / (0.5 * DETECTOR_SECONDS) - 1.0).abs() <= 0.1, "compressor {compressor}");
    }
}

/// One path end to end as the processor runs it, hiss and all: compressed,
/// delayed, expanded.
fn through(delay_ms: f64, input: impl Fn(usize) -> f64, n: usize) -> Vec<f32> {
    let voicing = Voicing::new(FS);
    let mut line = Line::new(2048, FS, 1);
    line.reset(ms(delay_ms));
    let mut expander = Expander::default();
    (0..n).map(|i| expander.tick(line.tick(input(i), ms(delay_ms), false, &voicing), voicing.detector) as f32).collect()
}

/// **Test 7.** A 1 kHz tone 2 dB under the clip comes out with the manual's
/// typical distortion, 0.2% within 0.1, and never past its 0.5% limit at
/// any delay.
#[test]
fn the_distortion_is_the_manuals() {
    let amplitude = crate::level::db_to_gain(-2.0);
    for delay_ms in [1.0, 7.0, 20.0, 45.0] {
        let settle = (0.4 * FS) as usize;
        let out = through(delay_ms, sine(1_000.0, amplitude), settle + (0.5 * FS) as usize);
        let window = &out[settle..];
        let fundamental = tone_amplitude(window, 1_000.0, FS);
        let harmonics: f64 = (2..=9).map(|h| tone_amplitude(window, 1_000.0 * h as f64, FS).powi(2)).sum::<f64>().sqrt();
        let thd = 100.0 * harmonics / fundamental;
        println!("{delay_ms} ms: THD {thd:.3}%, level {:+.2} dB", db(fundamental / amplitude));
        assert!(thd <= 0.5, "{delay_ms} ms: {thd}%");
        if delay_ms == 7.0 {
            assert!((thd - 0.2).abs() <= 0.1, "{thd}%");
        }
    }
}

/// **Test 8, the range.** From a full-scale tone to the hiss of an idle
/// line, at least the manual's 90 dB.
#[test]
fn the_range_from_clip_to_hiss_is_ninety_decibels() {
    let n = (0.6 * FS) as usize;
    let loud = through(7.0, sine(1_000.0, 1.0), n);
    let idle = through(7.0, |_| 0.0, n);
    let range = db(rms(&loud[n / 2..]) / rms(&idle[n / 2..]).max(1.0e-300));
    println!("clip to hiss: {range:.1} dB (hiss {:.1} dBFS)", db(rms(&idle[n / 2..])));
    assert!(range >= 90.0);
}
