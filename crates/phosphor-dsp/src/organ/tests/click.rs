//! Key click: contacts that spread and bounce, and then settle.

use super::{held, organ_with, render, Event, RATE};
use crate::filter::OnePole;
use crate::organ::*;
use phosphor_plugin::Plugin;

/// The classic upper registration alone, 88 8000 000: every wheel it
/// sounds at middle C is under 400 Hz, so anything above 4 kHz is click.
fn console(click: f32) -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    p[P_PERC] = 0.0;
    p[P_VIB_UPPER] = 0.0;
    p[P_CLICK] = click;
    p
}

fn ms(milliseconds: f64) -> usize {
    (milliseconds * RATE / 1000.0) as usize
}

/// The energy above about 4 kHz: four one-pole high-passes in a row, so the
/// tone itself, a decade below, is 80 dB down and what is summed is the
/// click, not the organ.
fn treble_energy(x: &[f32]) -> f64 {
    let a = OnePole::coefficient(4_000.0, RATE);
    let mut stages = [OnePole::default(); 4];
    x.iter()
        .map(|&v| stages.iter_mut().fold(f64::from(v), |signal, stage| stage.high(signal, a)))
        .map(|high| high * high)
        .sum()
}

/// With the click up, the first five milliseconds of a key carry at least
/// twenty decibels more treble than with it down, where the key fades in
/// over its contacts' travel instead.
#[test]
fn a_key_clicks_with_the_click_up_and_fades_in_with_it_down() {
    let onset = |click: f32| {
        let mut organ = organ_with(console(click));
        let out = render(&mut organ, &[held(60)], ms(5.0));
        treble_energy(&out)
    };
    let (clean, clicking) = (onset(0.0), onset(1.0));
    let db = 10.0 * (clicking / clean.max(1.0e-30)).log10();
    assert!(db >= 20.0, "the click is only {db:.1} dB over the clean onset");
}

/// Every contact has settled within six milliseconds — the longest spread
/// and the longest bounce — after which the click and no click play the
/// same organ.
#[test]
fn every_contact_settles_within_six_milliseconds() {
    let play = |click: f32| {
        let mut organ = organ_with(console(click));
        render(&mut organ, &[(0, 0x90, 60, 1), (0, 0x90, 64, 127), (ms(20.0), 0x80, 64, 0)], ms(40.0))
    };
    let (clean, clicking) = (play(0.0), play(1.0));
    for window in [ms(7.0)..ms(20.0), ms(27.0)..ms(40.0)] {
        let worst = clean[window.clone()].iter().zip(&clicking[window]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1.0e-6, "{worst}");
    }
}

/// The same playing is the same click, and after a reset it is again.
#[test]
fn the_click_is_the_same_every_time() {
    let events: Vec<Event> = (0..8).map(|i| (ms(3.0 * f64::from(i)), 0x90, 60 + i as u8, 100)).collect();
    let mut organ = organ_with(console(1.0));
    let first = render(&mut organ, &events, ms(40.0));
    let mut other = organ_with(console(1.0));
    assert_eq!(first, render(&mut other, &events, ms(40.0)));
    organ.reset();
    assert_eq!(first, render(&mut organ, &events, ms(40.0)));
}

/// A key let go and struck again before its contacts have settled ends up
/// exactly where a key simply held would.
#[test]
fn a_key_struck_again_mid_bounce_settles_where_it_should() {
    let mut organ = organ_with(console(1.0));
    let restruck = render(&mut organ, &[(0, 0x90, 60, 100), (ms(2.0), 0x80, 60, 0), (ms(3.0), 0x90, 60, 100)], ms(30.0));
    let mut steady = organ_with(console(1.0));
    let held = render(&mut steady, &[held(60)], ms(30.0));
    let worst = restruck[ms(12.0)..].iter().zip(&held[ms(12.0)..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(worst < 1.0e-6, "{worst}");
}

/// Every key of both manuals and the pedals at once, twice over: the
/// contacts past the pool settle at once, and nothing breaks.
#[test]
fn a_forearm_on_every_key_stays_bounded() {
    let mut p = console(1.0);
    p[P_KEYS] = 0.5;
    let mut organ = organ_with(p);
    let mut events: Vec<Event> = Vec::new();
    for round in 0..2 {
        let at = round * ms(1.0);
        events.extend((36..=96).map(|n| (at, 0x90, n, 127)));
        events.extend((36..=96).map(|n| (at, 0x91, n, 127)));
        events.extend((24..=48).map(|n| (at, 0x92, n, 127)));
        events.extend((36..=96).map(|n| (at + ms(0.5), 0x80, n, 0)));
    }
    let out = render(&mut organ, &events, ms(30.0));
    assert!(out.iter().all(|x| x.is_finite()));
}
