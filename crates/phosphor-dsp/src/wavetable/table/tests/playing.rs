//! Playing: the band a pitch reads is safe and moves smoothly, nothing
//! aliases across the keyboard, and neither a glide nor a position sweep
//! steps.

use phosphor_plugin::wavetable::{top_harmonic, Wavetable, LEVELS};

use super::{midi_hz, phases, play};
use crate::testkit::alias_db;
use crate::wavetable::table::factory::{self, BASIC_SAW_FRAME};
use crate::wavetable::table::read::{partial_limit, read, Band, Frames, Lanes};

// ── Choosing a level ──

/// Across the whole range of pitches, the band read is safe — its top
/// harmonic never past the limit while it is heard — and it moves without
/// a jump: each new level has already faded fully in when it takes over.
#[test]
fn the_band_is_always_safe_and_never_jumps() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        let limit = partial_limit(fs);
        let mut last: Option<Band> = None;
        let mut hz = 5.0f64;
        while hz < 20_000.0 {
            let band = Band::for_pitch(hz, limit);
            assert!(top_harmonic(band.level) as f64 * hz <= limit * 1.000_001, "{hz} Hz at {fs}: level {}", band.level);
            if band.upper > 0.0 {
                assert!(top_harmonic(band.level + 1) as f64 * hz <= limit);
            }
            if let Some(last) = last {
                let (was, now) = (last.level as f32 + last.upper, band.level as f32 + band.upper);
                assert!(now >= was, "the band went back down at {hz} Hz");
                assert!(now - was < 0.02, "the band jumped from {was} to {now} at {hz} Hz");
            }
            last = Some(band);
            hz *= 1.0005;
        }
    }
}

#[test]
fn the_partial_limit_lets_folds_land_only_above_hearing() {
    assert_eq!(partial_limit(44_100.0), 44_100.0 - 19_000.0);
    assert_eq!(partial_limit(48_000.0), 29_000.0);
    assert_eq!(partial_limit(96_000.0), 48_000.0);
    assert_eq!(partial_limit(88_200.0), 44_100.0);
}

// ── Aliasing ──

/// A steady note's phase step, and the frequency it really is.
fn step_for(hz: f64, fs: f64) -> (u32, f64) {
    let step = (hz / fs * 4_294_967_296.0).round() as u32;
    (step, f64::from(step) * fs / 4_294_967_296.0)
}

/// `len` samples of a steady note on `table` at `position`, read the way
/// the oscillator reads it.
fn note(table: &Wavetable, hz: f64, fs: f64, position: f32, len: usize) -> (Vec<f32>, f64) {
    let (step, f0) = step_for(hz, fs);
    let lanes = Lanes::new(table, Band::for_pitch(f0, partial_limit(fs)));
    let frames = Frames::at(table, position);
    let mut phase = 0u32;
    let out = (0..len)
        .map(|_| {
            let y = read(table, &lanes, frames, phase);
            phase = phase.wrapping_add(step);
            y
        })
        .collect();
    (out, f0)
}

const WINDOW: usize = 1 << 16;
const BAND_HZ: f64 = 18_000.0;

/// Where "Basic Shapes" is its saw.
fn saw_position() -> f32 {
    BASIC_SAW_FRAME as f32 / (factory::table(0).frames() - 1) as f32
}

/// The aliasing of a saw on every note of the piano and above, at the
/// three common rates: the core promise.
///
/// Measured, the worst note at each rate: 44.1 kHz −92.6 dB (note 74),
/// 48 kHz −92.6 dB (70), 96 kHz −93.2 dB (79). The same saw read in a
/// straight line between two points measured −54.5 dB, and by a
/// Catmull-Rom cubic −61.7 dB.
#[test]
fn saw_does_not_alias_anywhere() {
    let table = factory::table(0);
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for midi in 21..=120 {
            let (x, f0) = note(&table, midi_hz(f64::from(midi)), fs, saw_position(), WINDOW);
            let db = alias_db(&x, &[f0], fs, BAND_HZ);
            assert!(db < -90.0, "saw at {fs} aliases {db:.1} dB on note {midi}");
        }
    }
}

/// What the measure says of a table read with no pyramid at all — the
/// first level, all 512 harmonics, at every pitch: −13.7 dB at C7. If this
/// did not alias loudly the test above would prove nothing.
#[test]
fn a_table_without_its_pyramid_aliases_loudly() {
    let table = factory::table(0);
    let fs = 44_100.0;
    let (step, f0) = step_for(midi_hz(96.0), fs);
    let frames = Frames::at(&table, saw_position());
    let mut phase = 0u32;
    let x: Vec<f32> = (0..WINDOW)
        .map(|_| {
            let y = play(&table, Band { level: 0, upper: 0.0 }, frames, phase);
            phase = phase.wrapping_add(step);
            y
        })
        .collect();
    let db = alias_db(&x, &[f0], fs, BAND_HZ);
    assert!(db > -20.0, "the unfiltered read measured only {db:.1} dB");
}

/// Every factory table at its start, middle and end, low, middle and high
/// on the keyboard. Measured at 48 kHz, the worst is Tilt at −87.6 dB (its
/// flattest frame is nearly as loud at the top as at the bottom), then
/// Pulse Narrow at −88.4 (the thinnest pulse is nearly all top harmonics),
/// FM 3:1 at −90.0 and Sync Saw at −90.7; the rest −92.8 or better.
#[test]
fn every_factory_table_stays_clean() {
    let fs = 48_000.0;
    for index in 0..factory::COUNT {
        let table = factory::table(index);
        for position in [0.0, 0.5, 1.0] {
            for midi in [36.0, 72.0, 108.0] {
                let (x, f0) = note(&table, midi_hz(midi), fs, position, WINDOW);
                let db = alias_db(&x, &[f0], fs, BAND_HZ);
                assert!(db < -85.0, "{} at {position} on {midi}: {db:.1} dB", table.name());
            }
        }
    }
}

/// Each factory table's worst alias over the same grid, printed: where the
/// figures in the comment above come from.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_every_factory_tables_worst_alias() {
    let fs = 48_000.0;
    for index in 0..factory::COUNT {
        let table = factory::table(index);
        let worst = [0.0, 0.5, 1.0]
            .iter()
            .flat_map(|&position| [36.0, 72.0, 108.0].map(|midi| (position, midi)))
            .map(|(position, midi)| {
                let (x, f0) = note(&table, midi_hz(midi), fs, position, WINDOW);
                alias_db(&x, &[f0], fs, BAND_HZ)
            })
            .fold(f64::NEG_INFINITY, f64::max);
        println!("{:<14} {worst:6.1} dB", table.name());
    }
}

// ── Continuity ──

/// A level faded fully into the next is the next: where the band hands
/// over, the sound does not move.
#[test]
fn a_level_faded_fully_in_is_the_next_level() {
    let table = factory::table(1);
    let frames = Frames::at(&table, 0.37);
    for level in 0..LEVELS - 1 {
        for phase in phases(500) {
            let faded = play(&table, Band { level, upper: 1.0 }, frames, phase);
            let next = play(&table, Band { level: level + 1, upper: 0.0 }, frames, phase);
            assert!((faded - next).abs() < 1e-6, "level {level}: {faded} against {next}");
        }
    }
}

/// `seconds` of a note gliding from `from` to `to` (MIDI notes) on
/// `table`, its band chosen every 16 samples as the oscillator chooses it,
/// its position `position(t)` for `t` 0..1 across the note.
fn glide(table: &Wavetable, fs: f64, seconds: f64, from: f64, to: f64, position: impl Fn(f64) -> f32) -> Vec<f32> {
    let len = (fs * seconds) as usize;
    let limit = partial_limit(fs);
    let mut phase = 0u32;
    let mut lanes = Lanes::new(table, Band { level: 0, upper: 0.0 });
    (0..len)
        .map(|i| {
            let t = i as f64 / len as f64;
            let hz = midi_hz(from + (to - from) * t);
            if i % 16 == 0 {
                lanes = Lanes::new(table, Band::for_pitch(hz, limit));
            }
            let y = read(table, &lanes, Frames::at(table, position(t)), phase);
            phase = phase.wrapping_add((hz / fs * 4_294_967_296.0) as u32);
            y
        })
        .collect()
}

/// The loudness of a saw whose harmonics `band` keeps: each harmonic of the
/// lower level at its `1/n`, those only it holds faded by the upper's
/// weight — the band's own arithmetic, in decibels.
fn band_db(band: Band) -> f64 {
    let (top, next) = (top_harmonic(band.level), top_harmonic((band.level + 1).min(LEVELS - 1)));
    let power: f64 = (1..=top)
        .map(|n| {
            let kept = if n <= next { 1.0 } else { 1.0 - f64::from(band.upper) };
            (kept / n as f64).powi(2)
        })
        .sum();
    10.0 * power.log10()
}

/// A window's power under a Hann window, in decibels: a plain mean over a
/// window that holds a part-cycle is off by that part-cycle, which at
/// 50 Hz is a tenth of a decibel; the taper takes it away.
fn hann_power_db(x: &[f32]) -> f64 {
    let n = x.len() as f64;
    let (mut power, mut weight) = (0.0f64, 0.0f64);
    for (i, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        power += w * f64::from(v).powi(2);
        weight += w;
    }
    10.0 * (power / weight).log10()
}

/// A saw gliding over most of the keyboard moves in loudness exactly as the
/// harmonics it is allowed lead it to, through every level it crosses: no
/// step where a level hands over, no dip in a fade. Measured 0.0023 dB from
/// the band's arithmetic at worst.
#[test]
fn mip_crossfade_is_continuous() {
    let table = factory::table(0);
    let (fs, seconds, from, to) = (48_000.0, 40.0, 30.0, 110.0);
    let x = glide(&table, fs, seconds, from, to, |_| saw_position());
    let window = 16_384;
    let (mut first, mut worst) = (None, 0.0f64);
    for (index, chunk) in x.chunks_exact(window).enumerate() {
        let t = (index as f64 + 0.5) * window as f64 / x.len() as f64;
        let hz = midi_hz(from + (to - from) * t);
        let deviation = hann_power_db(chunk) - band_db(Band::for_pitch(hz, partial_limit(fs)));
        let first = *first.get_or_insert(deviation);
        worst = worst.max((deviation - first).abs());
    }
    assert!(worst < 0.01, "the glide strayed {worst:.4} dB from its band");
}

/// Sweeping the position across a whole table makes no click: the output
/// never moves further in one sample than it does playing either end.
#[test]
fn position_sweep_is_click_free() {
    let table = factory::table(1);
    let steepest = |x: &[f32]| x.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0f32, f32::max);
    let fs = 48_000.0;
    let held = |at: f32| steepest(&glide(&table, fs, 0.2, 60.0, 60.0, |_| at));
    let steady = held(0.0).max(held(1.0));
    let swept = steepest(&glide(&table, fs, 1.0, 60.0, 60.0, |t| t as f32));
    assert!(swept <= steady * 1.5, "the sweep stepped {swept} against {steady} held");
}
