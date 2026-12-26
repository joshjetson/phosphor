//! The percussion: single trigger, its decay, and what it does to the
//! manual.

use super::{organ_with, render, Event, RATE};
use crate::organ::keys::contacts::MANUAL;
use crate::organ::tonewheel::gears::wheel_hz;
use crate::organ::*;
use crate::testkit::tone_amplitude;

const C: u8 = 60;
const E: u8 = 64;
/// Middle C and E's keys, and so their 4' wheels.
const C_KEY: usize = 25;
const E_KEY: usize = 29;

fn s(seconds: f64) -> usize {
    (seconds * RATE) as usize
}

/// Percussion on, every drawbar in, no click.
fn percussion(soft: bool, fast: bool, third: bool) -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    for index in (0..PARAM_COUNT).filter(|&i| is_drawbar(i)) {
        p[index] = 0.0;
    }
    p[P_CLICK] = 0.0;
    p[P_VIB_UPPER] = 0.0;
    p[P_UPPER_SET] = 1.0;
    p[P_PERC] = 1.0;
    p[P_PERC_SOFT] = if soft { 1.0 } else { 0.0 };
    p[P_PERC_FAST] = if fast { 1.0 } else { 0.0 };
    p[P_PERC_THIRD] = if third { 1.0 } else { 0.0 };
    p
}

/// The level of `key`'s busbar `bus` wheel over `seconds` from `from`.
fn level(out: &[f32], key: usize, bus: usize, from: f64, seconds: f64) -> f64 {
    tone_amplitude(&out[s(from)..s(from + seconds)], wheel_hz(usize::from(MANUAL[key][bus])), RATE)
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// Fast falls 60 dB in a second and slow in four, to 5 %; and the third
/// harmonic sounds from the 2⅔' busbar, not the 4'.
#[test]
fn the_percussion_falls_at_its_two_speeds() {
    for (fast, seconds) in [(true, 1.0), (false, 4.0)] {
        let mut organ = organ_with(percussion(true, fast, false));
        let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.2 + seconds / 2.0));
        let early = level(&out, C_KEY, 3, 0.1, 0.02);
        let late = level(&out, C_KEY, 3, 0.1 + seconds / 2.0, 0.02);
        let per_second = db(late / early) / (seconds / 2.0);
        assert!((per_second / (-60.0 / seconds) - 1.0).abs() < 0.05, "fast {fast}: {per_second:.2} dB/s");
    }
    let mut organ = organ_with(percussion(true, true, true));
    let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.1));
    let (third, second) = (level(&out, C_KEY, 4, 0.01, 0.05), level(&out, C_KEY, 3, 0.01, 0.05));
    assert!(third > 1.0e-3);
    assert!(db(second / third) < -40.0, "{:.1} dB", db(second / third));
}

/// A key added while the percussion dies away sounds through it at the
/// level it has reached; it strikes again only after every key has been up
/// for the recharge.
#[test]
fn the_percussion_strikes_once_until_every_key_is_up() {
    let fresh = {
        let mut organ = organ_with(percussion(true, true, false));
        let out = render(&mut organ, &[(0, 0x90, E, 100)], s(0.1));
        level(&out, E_KEY, 3, 0.02, 0.02)
    };
    let mut organ = organ_with(percussion(true, true, false));
    let out = render(&mut organ, &[(0, 0x90, C, 100), (s(0.5), 0x90, E, 100)], s(0.6));
    let added = level(&out, E_KEY, 3, 0.52, 0.02);
    assert!(db(added / fresh) < -25.0, "the added key struck: {:.1} dB", db(added / fresh));

    let replay = |gap: f64| {
        let mut organ = organ_with(percussion(true, true, false));
        let events: [Event; 3] = [(0, 0x90, C, 100), (s(0.2), 0x80, C, 0), (s(0.2 + gap), 0x90, C, 100)];
        let out = render(&mut organ, &events, s(0.35 + gap));
        db(level(&out, C_KEY, 3, 0.22 + gap, 0.02) / level(&out, C_KEY, 3, 0.02, 0.02))
    };
    assert!(replay(0.1).abs() < 0.5, "struck again after the recharge: {:.1} dB", replay(0.1));
    assert!(replay(0.01) < -10.0, "struck again before the recharge: {:.1} dB", replay(0.01));
}

/// With the percussion on, the 1' drawbar is silent: its busbar is the
/// percussion's key sensor.
#[test]
fn the_one_foot_bar_is_silent_under_percussion() {
    let one_foot = |on: bool| {
        let mut p = percussion(true, true, false);
        p[P_PERC] = if on { 1.0 } else { 0.0 };
        p[P_UPPER_B + 8] = 1.0;
        let mut organ = organ_with(p);
        let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.2));
        level(&out, C_KEY, 8, 0.1, 0.05)
    };
    assert!(one_foot(false) > 1.0e-3);
    assert!(one_foot(true) < 1.0e-5, "{}", one_foot(true));
}

/// Soft is 6 dB under normal, fast half again over slow, normal drops the
/// manual 4.4 dB and soft gives it back.
#[test]
fn the_tablets_set_the_levels() {
    let strike = |soft: bool, fast: bool| {
        let mut organ = organ_with(percussion(soft, fast, false));
        let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.02));
        level(&out, C_KEY, 3, 0.001, 0.004)
    };
    assert!((db(strike(true, true) / strike(false, true)) + 6.0).abs() < 0.3);
    assert!((db(strike(false, true) / strike(false, false)) - 3.5).abs() < 0.3);
    let manual = |perc: bool, soft: bool| {
        let mut p = percussion(soft, true, false);
        p[P_PERC] = if perc { 1.0 } else { 0.0 };
        p[P_UPPER_B + 2] = 1.0;
        let mut organ = organ_with(p);
        let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.2));
        level(&out, C_KEY, 2, 0.1, 0.05)
    };
    assert!((db(manual(true, false) / manual(false, false)) + 4.36).abs() < 0.05);
    assert!(db(manual(true, true) / manual(false, false)).abs() < 0.01);
}

/// The percussion arrives and leaves with its key's contacts, not in one
/// sample. Its source is a busbar the key's contacts feed; when it was
/// switched in and out whole, the strike was a step onto a wheel caught at
/// a random point of its cycle, and a key let go while the percussion still
/// rang cut it off in a sample — a tick at the press and another at the
/// release of every short note on the percussion programs, click knob at
/// nothing. Above 4 kHz the second harmonic of middle C is 70 dB down, so
/// what the treble measures there is the step.
#[test]
fn the_percussion_strikes_and_stops_without_a_step() {
    let mut organ = organ_with(percussion(false, true, false));
    let out = render(&mut organ, &[(0, 0x90, C, 100), (s(0.15), 0x80, C, 0)], s(0.2));
    let ringing: f64 = out[s(0.01)..s(0.02)].iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    for (moment, at) in [("strike", 0), ("release", s(0.15))] {
        let step = super::treble_energy(&out[at..at + super::ms(5.0)]);
        let db = 10.0 * (step / ringing).log10();
        assert!(db < -50.0, "the {moment} carries a step {db:.1} dB against 10 ms of the percussion");
    }
}

/// On the A# set there is no percussion: the B set's adjust key is the
/// only one wired to it.
#[test]
fn there_is_no_percussion_on_the_a_sharp_set() {
    let mut p = percussion(true, true, false);
    p[P_UPPER_SET] = 0.0;
    let mut organ = organ_with(p);
    let out = render(&mut organ, &[(0, 0x90, C, 100)], s(0.1));
    assert!(level(&out, C_KEY, 3, 0.01, 0.05) < 1.0e-5);
}
