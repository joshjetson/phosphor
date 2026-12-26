//! Building: each cycle and each level holds exactly what it should, and
//! the factory set is clean and stable.

use std::sync::Arc;

use phosphor_plugin::wavetable::{top_harmonic, Wavetable, FRAME, HARMONICS, LEVELS, LEVEL_BITS, LEVEL_LEN};
use rustfft::num_complex::Complex;

use super::{error_db, phases, play, saw};
use crate::testkit::rms;
use crate::wavetable::table::build::{additive, additive_at, from_cycles, from_harmonics, Harmonics, SILENCE};
use crate::wavetable::table::factory;
use crate::wavetable::table::read::{prepared, Band, Frames};

/// The gain a table built from `harmonics` takes: one over the loudest
/// point of its cycle and of every level as heard, as the builder sets it.
fn gain_of(harmonics: &Harmonics) -> f64 {
    let heard = (0..LEVELS).map(|k| additive(harmonics, top_harmonic(k), LEVEL_LEN[k]));
    let peak = heard.chain([additive(harmonics, HARMONICS, FRAME)]).flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    1.0 / peak
}

/// A saw's cycle built from its series is the series summed straight out,
/// with the one gain the table takes.
fn assert_cycle_matches_additive(table: &Wavetable, harmonics: &Harmonics) {
    let gain = gain_of(harmonics);
    let want: Vec<f64> = additive(harmonics, HARMONICS, FRAME).iter().map(|v| v * gain).collect();
    let db = error_db(table.cycle(0), &want);
    assert!(db < -120.0, "the cycle is {db:.1} dB from the additive sum");
}

#[test]
fn fft_build_matches_additive() {
    let harmonics = saw();
    assert_cycle_matches_additive(&from_harmonics("saw", &[harmonics], true), &harmonics);
    // The same saw arriving as points goes through the forward FFT too.
    let points = additive(&harmonics, HARMONICS, FRAME);
    assert_cycle_matches_additive(&from_cycles("saw", &points, FRAME, true), &harmonics);
}

/// What the reader plays from each level, at phases anywhere in the cycle,
/// is that level's true band-limited cycle: the spline and the builder's
/// preparation cancel, leaving only the images.
///
/// Measured, a saw, the error under the signal: −104.0, −102.4, −99.5,
/// −96.1 and −93.0 dB on the levels of eight points to their top harmonic
/// (0 to 4), then −114.7 and past −134 on the short levels of plain sines.
#[test]
fn the_read_plays_the_true_cycle() {
    let harmonics = saw();
    let table = from_harmonics("saw", &[harmonics], true);
    let gain = gain_of(&harmonics);
    let frames = Frames { below: 0, toward: 0.0 };
    for k in 0..LEVELS {
        let (mut got, mut want) = (Vec::new(), Vec::new());
        for phase in phases(4_000) {
            got.push(play(&table, Band { level: k, upper: 0.0 }, frames, phase));
            want.push(additive_at(&harmonics, top_harmonic(k), f64::from(phase) / 4_294_967_296.0) * gain);
        }
        let db = error_db(&got, &want);
        assert!(db < -92.0, "level {k} plays {db:.1} dB from its true cycle");
    }
}

/// One level's cycle of points as stored, without its guard.
fn stored_cycle(table: &Wavetable, frame: usize, level: usize) -> &[f32] {
    &table.level(frame, level)[1..=LEVEL_LEN[level]]
}

/// The power of each harmonic of one level's points, by FFT.
fn harmonic_power(level: &[f32]) -> Vec<f64> {
    let mut buffer: Vec<Complex<f64>> = level.iter().map(|&v| Complex::new(f64::from(v), 0.0)).collect();
    rustfft::FftPlanner::new().plan_fft_forward(level.len()).process(&mut buffer);
    buffer[..=level.len() / 2].iter().map(|c| c.norm_sqr()).collect()
}

#[test]
fn levels_hold_exactly_their_harmonics() {
    let table = from_harmonics("saw", &[saw()], true);
    for (k, &len) in LEVEL_LEN.iter().enumerate() {
        let power = harmonic_power(stored_cycle(&table, 0, k));
        let top = top_harmonic(k);
        let total: f64 = power.iter().sum();
        let above: f64 = power.iter().skip(top + 1).sum();
        let db = 10.0 * (above.max(1e-300) / total).log10();
        assert!(db < -140.0, "level {k} has {db:.1} dB past harmonic {top}");
        // Everything it keeps is there: the saw's 1/n, prepared for the read.
        for (n, &p) in power.iter().enumerate().take(top + 1).skip(1) {
            let ratio = (p / power[1]).sqrt() * n as f64 * prepared(1, len) / prepared(n, len);
            assert!((ratio - 1.0).abs() < 1e-3, "level {k} harmonic {n} at {ratio}");
        }
    }
}

/// A frame whose harmonics every level keeps sounds the same at every one.
#[test]
fn level_change_keeps_loudness() {
    let mut eight = SILENCE;
    for (n, slot) in eight.iter_mut().enumerate().take(9).skip(1) {
        *slot = Complex::new(0.3 / n as f64, -1.0 / n as f64);
    }
    let table = from_harmonics("eight", &[eight], true);
    let frames = Frames { below: 0, toward: 0.0 };
    let heard = |k: usize| -> f64 {
        let x: Vec<f32> = phases(8_000).map(|phase| play(&table, Band { level: k, upper: 0.0 }, frames, phase)).collect();
        rms(&x)
    };
    let full = rms(table.cycle(0));
    for k in (0..LEVELS).filter(|&k| top_harmonic(k) >= 8) {
        let db = 20.0 * (heard(k) / full).log10();
        assert!(db.abs() < 0.2, "level {k} is {db:.3} dB from the cycle");
    }
}

#[test]
fn every_factory_table_has_no_dc_and_peaks_at_one() {
    for index in 0..factory::COUNT {
        let table = factory::table(index);
        let mut peak = 0.0f32;
        for frame in 0..table.frames() {
            let check = |points: &[f32], what: &str| {
                let mean = points.iter().map(|&v| f64::from(v)).sum::<f64>() / points.len() as f64;
                assert!(mean.abs() < 1e-6, "{} frame {frame} {what}: DC {mean}", table.name());
            };
            check(table.cycle(frame), "cycle");
            peak = table.cycle(frame).iter().fold(peak, |m, v| m.max(v.abs()));
            for k in 0..LEVELS {
                let (len, stored, cycle) = (LEVEL_LEN[k], table.level(frame, k), stored_cycle(&table, frame, k));
                check(cycle, "level");
                assert_eq!([stored[0], stored[len + 1], stored[len + 2]], [cycle[len - 1], cycle[0], cycle[1]], "the guard");
                // Each level as it is heard, at each of its own points.
                let frames = Frames { below: frame, toward: 0.0 };
                for i in 0..len as u32 {
                    let heard = play(&table, Band { level: k, upper: 0.0 }, frames, i << (32 - LEVEL_BITS[k]));
                    peak = peak.max(heard.abs());
                }
            }
        }
        // A fold's few-harmonic levels can stand taller than its cycle, so
        // the loudest anywhere — not the cycle — is the one.
        assert!((peak - 1.0).abs() < 1e-4, "{} peaks at {peak}", table.name());
    }
}

/// No factory table has a frame that all but vanishes: the build brings a
/// table to one level by its loudest point, so a frame that stacks its
/// harmonics into a spike would push every other frame down. Measured, the
/// widest is Bell at −19.0 dB (its frames are a bell dying away), then
/// Vowels High at −15.7 and Tilt at −15.5.
#[test]
fn no_factory_frame_falls_far_under_its_tables_loudest() {
    for index in 0..factory::COUNT {
        let table = factory::table(index);
        let db = quietest_frame_db(&table);
        assert!(db > -20.0, "{}'s quietest frame is {db:.1} dB under its loudest", table.name());
    }
}

/// How far each table's quietest frame sits under its loudest, printed.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_each_tables_frame_levels() {
    for index in 0..factory::COUNT {
        let table = factory::table(index);
        println!("{:<14} {:6.1} dB", table.name(), quietest_frame_db(&table));
    }
}

/// The quietest frame of `table` against its loudest, in decibels (≤ 0).
fn quietest_frame_db(table: &phosphor_plugin::wavetable::Wavetable) -> f64 {
    let level = |f: usize| (table.cycle(f).iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / table.cycle(f).len() as f64).sqrt();
    let levels: Vec<f64> = (0..table.frames()).map(level).collect();
    let (low, high) = levels.iter().fold((f64::MAX, 0.0f64), |(lo, hi), &l| (lo.min(l), hi.max(l)));
    20.0 * (low / high).log10()
}

/// A song stores a factory table by its place in the list: the names and
/// their order are forever.
#[test]
fn the_factory_tables_keep_their_names_and_places() {
    // The first eight shipped first; the rest went on after them.
    assert_eq!(
        factory::NAMES,
        [
            "Basic Shapes", "Sine to Saw", "Saw Square", "Pulse Narrow", "Sine Fold", "Drawbars", "Hollow Sweep", "Resonance",
            "Ladder Saw", "Ladder Pulse", "Soft Saw", "Saw Octaves", "Tri to Saw", "Sync Saw", "Sync Square", "Sync Sine",
            "Bit Steps", "Rate Steps", "Hashed", "Tanh Drive", "Diode", "PD Saw", "PD Square", "Wrap Fold", "Peak Walk",
            "Vowels", "Vowels High", "Talk", "FM 1:1", "FM 2:1", "FM 3:1", "FM Feedback", "FM Two Mods",
            "Notch Walk", "Comb Sweep", "Tilt", "Odd to Even", "Blur", "Stretch", "Cluster", "Glass",
            "Breath", "Grit", "Reed", "Brass", "Strings", "Pluck Decay", "Bell", "Noise Steps",
        ]
    );
    for (index, name) in factory::NAMES.iter().enumerate() {
        assert_eq!(factory::table(index).name(), *name);
    }
    // Built once and shared.
    assert!(Arc::ptr_eq(&factory::table(0), &factory::table(0)));
}
