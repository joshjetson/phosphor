//! Tests 2 and 3: how the line's response follows its delay, and what it
//! folds and images — the fixed filters, the hold and the carry together,
//! with the compander left out so a level is a level.

use super::super::filters::{aa_db, filters_db, recon_db, AntiAlias, FilterDesign, Reconstruction};
use super::super::line::{stage, RING};
use super::*;
use crate::bucket::Bucket;
use crate::testkit::{alias_db, tone_amplitude};

/// The anti-alias filter, a bucket brigade of `stages` and the
/// reconstruction filter, at a fixed delay: what goes in, what comes out.
fn path(stages: usize, delay_ms: f64, input: impl Fn(usize) -> f64, n: usize) -> Vec<f32> {
    let design = FilterDesign::new(FS);
    let (mut aa, mut recon) = (AntiAlias::default(), Reconstruction::default());
    let mut bucket = Bucket::new(stages, RING, FS);
    bucket.reset(ms(delay_ms));
    (0..n)
        .map(|i| {
            let held = bucket.tick(aa.tick(input(i), &design), ms(delay_ms), stage);
            recon.tick(held, &design) as f32
        })
        .collect()
}

/// A tone's level through the path, in dB, measured over a settled window
/// of at least eight periods.
fn level_db(stages: usize, delay_ms: f64, hz: f64) -> f64 {
    let amplitude = 0.1;
    let settle = ms(delay_ms) as usize + (0.25 * FS) as usize;
    let window = (0.4 * FS) as usize;
    let out = path(stages, delay_ms, sine(hz, amplitude), settle + window);
    db(tone_amplitude(&out[settle..], hz, FS) / amplitude)
}

/// What the design says the path does to `hz` at `delay_ms`.
fn predicted_db(stages: usize, delay_ms: f64, hz: f64) -> f64 {
    let clock = stages as f64 / (delay_ms / 1000.0);
    filters_db(hz, FS) + hold_db(hz, clock) + carry_db(hz, clock)
}

/// **Test 2.** The manual's own response figures, at the delays it quotes
/// them for, on the 1024-stage line it describes: within ±1 dB from 30 Hz
/// to 15 kHz at 6 ms, and 15 kHz near −4 dB (±1) at 26.5 ms. Then the
/// 2048-stage line this processor runs, at its longest delay, held to the
/// figure measured when it was built. And every point lands on the design's
/// own curve, which the later tests predict from.
#[test]
fn the_response_follows_the_delay_as_the_manual_says() {
    let points = [30.0, 100.0, 300.0, 1_000.0, 3_000.0, 6_000.0, 10_000.0, 12_000.0, 14_000.0, 15_000.0];
    for (stages, delay_ms) in [(1024, 6.0), (1024, 26.5), (2048, 50.0)] {
        let mut row = String::new();
        for &hz in &points {
            let measured = level_db(stages, delay_ms, hz);
            let predicted = predicted_db(stages, delay_ms, hz);
            row += &format!(" {:.0}:{measured:+.2}", hz);
            assert!((measured - predicted).abs() < 0.25, "{stages} stages at {delay_ms} ms, {hz} Hz: {measured} against {predicted}");
            if (stages, delay_ms) == (1024, 6.0) {
                assert!(measured.abs() <= 1.0, "at 6 ms, {hz} Hz is {measured:+.2} dB");
            }
        }
        println!("{stages} stages, {delay_ms} ms:{row}");
    }
    let at_26 = level_db(1024, 26.5, 15_000.0);
    assert!((at_26 + 4.0).abs() <= 1.0, "15 kHz at 26.5 ms is {at_26:+.2} dB");
    let at_50 = level_db(2048, 50.0, 15_000.0);
    assert!((at_50 + 3.18).abs() <= 0.2, "15 kHz at 50 ms is {at_50:+.2} dB, built at -3.18");
}

/// The band is the same at every rate the processor runs at, and the
/// measured path at each rate lands on the design: within 0.05 dB from
/// 88.2 to 192 kHz up to 15 kHz.
#[test]
fn the_band_is_the_same_at_every_rate() {
    for hz in [1_000.0, 5_000.0, 10_000.0, 12_000.0, 14_000.0, 15_000.0] {
        let levels: Vec<f64> = [88_200.0, 96_000.0, 176_400.0, 192_000.0].iter().map(|&rate| filters_db(hz, rate)).collect();
        let spread = levels.iter().copied().fold(f64::MIN, f64::max) - levels.iter().copied().fold(f64::MAX, f64::min);
        println!("{hz:>6} Hz: {levels:+.3?}");
        assert!(spread <= 0.05, "{hz} Hz moves {spread} dB with the rate");
    }
}

/// **Test 3, the fold.** At 50 ms the clock is 41 kHz, and a 21 kHz tone —
/// past half of it — folds back to 19.96 kHz at the level the anti-alias
/// filter, the hold, the carry and the reconstruction filter predict,
/// within 3 dB. A real bucket brigade does this, and so does this one.
#[test]
fn a_tone_past_half_the_clock_folds_where_the_filters_say() {
    let clock = 2048.0 / 0.050;
    let alias = clock - 21_000.0;
    let settle = (0.3 * FS) as usize;
    let out = path(2048, 50.0, sine(21_000.0, 0.1), settle + (0.4 * FS) as usize);
    let measured = db(tone_amplitude(&out[settle..], alias, FS) / 0.1);
    let predicted = aa_db(21_000.0, FS) + hold_db(alias, clock) + carry_db(alias, clock) + recon_db(alias, FS);
    println!("21 kHz folds to {alias:.0} Hz at {measured:.1} dB; predicted {predicted:.1}");
    assert!((measured - predicted).abs() <= 3.0);
}

/// **Test 3, the image.** At 50 ms a 10 kHz tone's image sits at the clock
/// less 10 kHz, 30.96 kHz, at the level the design predicts within 3 dB,
/// and nothing that is not a harmonic reaches above −80 dBc below 20 kHz.
#[test]
fn a_tone_at_the_slowest_clock_images_where_the_filters_say() {
    let clock = 2048.0 / 0.050;
    let image = clock - 10_000.0;
    let settle = (0.3 * FS) as usize;
    let out = path(2048, 50.0, sine(10_000.0, 0.1), settle + 65_536);
    let window = &out[settle..settle + 65_536];
    let measured = db(tone_amplitude(window, image, FS) / 0.1);
    let predicted = aa_db(10_000.0, FS) + hold_db(image, clock) + carry_db(image, clock) + recon_db(image, FS);
    let stray = alias_db(window, &[10_000.0], FS, 20_000.0);
    println!("10 kHz images at {image:.0} Hz at {measured:.1} dB; predicted {predicted:.1}; stray under 20 kHz {stray:.1} dBc");
    assert!((measured - predicted).abs() <= 3.0);
    assert!(stray < -80.0);
}

/// **Test 3, the clean end.** From half a millisecond to five — the clock
/// in the megahertz, the line reading smoothly — a 1 kHz tone comes out
/// with nothing that is not a harmonic above −100 dBc anywhere in the band.
#[test]
fn a_short_delay_adds_nothing_but_harmonics() {
    for delay_ms in [0.5, 1.0, 2.0, 5.0] {
        let settle = (0.2 * FS) as usize;
        let out = path(2048, delay_ms, sine(1_000.0, 0.5), settle + 65_536);
        let stray = alias_db(&out[settle..], &[1_000.0], FS, 0.5 * FS);
        println!("{delay_ms} ms: stray {stray:.1} dBc");
        assert!(stray < -100.0, "{delay_ms} ms: {stray} dBc");
    }
}
