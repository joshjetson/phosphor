//! The scanner vibrato: its rate, its depths, the chorus, and who goes
//! through it.
//!
//! A single wheel through the vibrato is measured period by period, from
//! its interpolated zero crossings: exact for one tone, where a quadrature
//! demodulator's ripple at twice the carrier is the size of the vibrato at
//! these frequencies. A sound of several wheels, or one dying away, is
//! measured by the vibrato's sidebands instead, which other wheels far off
//! do not disturb.

use super::{organ_with, render, RATE};
use crate::organ::keys::contacts::MANUAL;
use crate::organ::tonewheel::gears::wheel_hz;
use crate::organ::*;
use crate::testkit::{rms, tone_amplitude};

const C: u8 = 60;
const SCANNER_HZ: f64 = 412.0 / 60.0;

/// Middle C's 8' wheel.
fn eight_foot() -> f64 {
    wheel_hz(usize::from(MANUAL[25][2]))
}

/// The upper manual's 8' alone, through the vibrato at knob position
/// `setting` (0 = V1 … 5 = C3), no click and no percussion.
fn vibrato(setting: usize) -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    for index in (0..PARAM_COUNT).filter(|&i| is_drawbar(i)) {
        p[index] = 0.0;
    }
    p[P_UPPER_B + 2] = 1.0;
    p[P_PERC] = 0.0;
    p[P_CLICK] = 0.0;
    p[P_VIBRATO] = (setting as f32 + 0.5) / 6.0;
    p[P_VIB_UPPER] = 1.0;
    p[P_VIB_LOWER] = 0.0;
    p
}

/// Middle C held on `p` for `seconds`, after half a second to settle.
fn middle_c(p: [f32; PARAM_COUNT], seconds: f64) -> Vec<f32> {
    let mut organ = organ_with(p);
    let out = render(&mut organ, &[(0, 0x90, C, 100)], ((0.5 + seconds) * RATE) as usize);
    out[(0.5 * RATE) as usize..].to_vec()
}

/// Each period of a single tone, as (when it started, in samples, and how
/// far its frequency is from `nominal`, as a fraction).
fn periods(out: &[f32], nominal: f64) -> Vec<(f64, f64)> {
    let crossings: Vec<f64> = out
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(i, pair)| i as f64 + f64::from(pair[0] / (pair[0] - pair[1])))
        .collect();
    crossings.windows(2).map(|pair| (pair[0], RATE / (pair[1] - pair[0]) / nominal - 1.0)).collect()
}

/// How far the pitch swings: the average size of the deviation, which for
/// the scanner's square of rising and falling pitch is its plateau.
fn swing(periods: &[(f64, f64)]) -> f64 {
    periods.iter().map(|(_, d)| d.abs()).sum::<f64>() / periods.len() as f64
}

/// The vibrato's first sidebands against the tone at `hz`, in decibels.
fn sidebands_db(out: &[f32], hz: f64) -> f64 {
    let side = tone_amplitude(out, hz - SCANNER_HZ, RATE) + tone_amplitude(out, hz + SCANNER_HZ, RATE);
    20.0 * (0.5 * side / tone_amplitude(out, hz, RATE)).log10()
}

/// The scanner turns at 412 rpm: the pitch rises and falls 6.867 times a
/// second.
#[test]
fn the_scanner_turns_at_412_rpm() {
    let swings = periods(&middle_c(vibrato(2), 4.0), eight_foot());
    let turns: Vec<f64> = swings.windows(2).filter(|w| w[0].1 < 0.0 && w[1].1 >= 0.0).map(|w| w[1].0).collect();
    let hz = (turns.len() - 1) as f64 * RATE / (turns[turns.len() - 1] - turns[0]);
    assert!((hz - SCANNER_HZ).abs() < 0.01, "{hz} Hz");
}

/// V3 swings the pitch 1.5 %, V2 half that and V1 a third; each plateau
/// is flat to a fiftieth of itself.
#[test]
fn v3_swings_one_and_a_half_percent_and_v1_v2_less() {
    let at = |setting: usize| swing(&periods(&middle_c(vibrato(setting), 2.0), eight_foot()));
    let (v1, v2, v3) = (at(0), at(1), at(2));
    assert!((v3 - 0.015).abs() < 0.002, "V3 {v3}");
    assert!((v2 / v3 - 0.5).abs() < 0.05, "V2 {}", v2 / v3);
    assert!((v1 / v3 - 1.0 / 3.0).abs() < 0.05, "V1 {}", v1 / v3);
}

/// The chorus adds the dry signal to the scanned one, so the two beat: the
/// level of a held note moves on C3 and stands still on V3.
#[test]
fn the_chorus_beats_and_the_vibrato_does_not() {
    // Four whole periods of the tone a window, so the window itself adds
    // no ripple to the level.
    let period = (4.0 * RATE / eight_foot()).round() as usize;
    let wobble = |setting: usize| {
        let windows: Vec<f64> = middle_c(vibrato(setting), 1.0).chunks_exact(period).map(rms).collect();
        let (low, high) = windows.iter().fold((f64::MAX, 0.0f64), |(l, h), &w| (l.min(w), h.max(w)));
        20.0 * (high / low).log10()
    };
    assert!(wobble(5) > 1.0, "C3 moves only {:.2} dB", wobble(5));
    assert!(wobble(2) < 0.3, "V3 moves {:.2} dB", wobble(2));
}

/// The percussion joins after the scanner: with V3 on and only the
/// percussion sounding — one wheel, dying away — its pitch stands still,
/// where the manual's own 4' swings.
#[test]
fn the_percussion_never_wobbles() {
    let second = wheel_hz(usize::from(MANUAL[25][3]));
    let mut p = vibrato(2);
    p[P_UPPER_B + 2] = 0.0;
    p[P_PERC] = 1.0;
    p[P_PERC_FAST] = 0.0;
    p[P_PERC_THIRD] = 0.0;
    let percussion = swing(&periods(&middle_c(p, 1.0), second));
    assert!(percussion < 0.000_1, "the percussion swings {percussion}");
    let mut q = vibrato(2);
    q[P_UPPER_B + 2] = 0.0;
    q[P_UPPER_B + 3] = 1.0;
    let manual = swing(&periods(&middle_c(q, 1.0), second));
    assert!((manual - 0.015).abs() < 0.002, "the manual's 4' swings {manual}");
}

/// The lower tablet takes the pedals with it.
#[test]
fn the_lower_tablet_carries_the_pedals() {
    let pedal = |lower: bool| {
        let mut p = vibrato(2);
        p[P_UPPER_B + 2] = 0.0;
        p[P_PEDAL_8] = 1.0;
        p[P_VIB_UPPER] = 0.0;
        p[P_VIB_LOWER] = if lower { 1.0 } else { 0.0 };
        p[P_KEYS] = 0.5;
        let mut organ = organ_with(p);
        let out = render(&mut organ, &[(0, 0x92, 36, 100)], (2.5 * RATE) as usize);
        // Pedal 13 (C2): its 8' bar's octave is wheel 25.
        sidebands_db(&out[(0.5 * RATE) as usize..], wheel_hz(25))
    };
    assert!(pedal(true) > -25.0, "{:.1} dB", pedal(true));
    assert!(pedal(false) < -50.0, "{:.1} dB", pedal(false));
}
