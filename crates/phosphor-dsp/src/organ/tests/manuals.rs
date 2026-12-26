//! The manuals and pedals as played: the drawbar law, sum by wheel, glides.

use super::{held, organ_with, render, Event, RATE};
use crate::organ::keys::contacts::MANUAL;
use crate::organ::tonewheel::gears::wheel_hz;
use crate::organ::*;
use crate::testkit::tone_amplitude;
use phosphor_plugin::Plugin;

/// The default panel with every drawbar in, percussion and vibrato off.
fn silent_console() -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    for index in (0..PARAM_COUNT).filter(|&i| is_drawbar(i)) {
        p[index] = 0.0;
    }
    p[P_PERC] = 0.0;
    p[P_VIB_UPPER] = 0.0;
    p
}

/// One upper drawbar out at `position`.
fn one_bar(bar: usize, position: f32) -> [f32; PARAM_COUNT] {
    let mut p = silent_console();
    p[P_UPPER_B + bar] = position / 8.0;
    p
}

const MIDDLE_C: u8 = 60;
const MIDDLE_C_KEY: usize = 25;

/// Middle C's level at `bar`'s wheel with that bar alone at `position`.
fn bar_level(bar: usize, position: f32) -> f64 {
    let mut organ = organ_with(one_bar(bar, position));
    let out = render(&mut organ, &[held(MIDDLE_C)], (RATE * 0.5) as usize);
    tone_amplitude(&out, wheel_hz(usize::from(MANUAL[MIDDLE_C_KEY][bar])), RATE)
}

/// Each drawbar step is its transformer tap: 20·log10(turns/64) below the
/// bar at 8, to five hundredths of a decibel; at 0 the bar is silent; part
/// way it lies between its neighbours.
#[test]
fn a_drawbar_steps_on_its_transformer_taps() {
    let turns = [6.0, 8.0, 11.0, 16.0, 22.0, 32.0, 45.0, 64.0];
    for bar in [0, 2, 8] {
        let full = bar_level(bar, 8.0);
        for (position, t) in (1..=8).zip(turns) {
            let db = 20.0 * (bar_level(bar, position as f32) / full).log10();
            let law = 20.0 * (t / 64.0f64).log10();
            assert!((db - law).abs() < 0.05, "bar {bar} at {position}: {db:.3} dB against {law:.3}");
        }
        let mut organ = organ_with(one_bar(bar, 0.0));
        assert!(render(&mut organ, &[held(MIDDLE_C)], 4_096).iter().all(|&x| x == 0.0));
        let (three, half, four) = (bar_level(bar, 3.0), bar_level(bar, 3.5), bar_level(bar, 4.0));
        assert!(three < half && half < four, "bar {bar}: {three} {half} {four}");
    }
}

/// A chord is the sum of its notes, sample for sample (to the rounding of
/// a sum taken in a different order): the busbars add wheels, and nothing
/// depends on how many keys are down.
#[test]
fn a_chord_is_the_sum_of_its_notes() {
    let chord = [60, 64, 67, 72];
    let frames = 8_192;
    let mut organ = organ_with(silent_console_with_jazz_bars());
    let together = render(&mut organ, &chord.map(held), frames);
    let mut sum = vec![0.0f32; frames];
    for note in chord {
        let mut organ = organ_with(silent_console_with_jazz_bars());
        for (s, x) in sum.iter_mut().zip(render(&mut organ, &[held(note)], frames)) {
            *s += x;
        }
    }
    let worst = together.iter().zip(&sum).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0e-6, "{worst}");
    assert!(together.iter().any(|&x| x.abs() > 0.01), "the chord is not silent");
}

fn silent_console_with_jazz_bars() -> [f32; PARAM_COUNT] {
    let mut p = silent_console();
    for (bar, position) in [(0, 8.0), (1, 8.0), (2, 8.0), (3, 4.0), (8, 2.0)] {
        p[P_UPPER_B + bar] = position / 8.0;
    }
    p
}

/// Ten thousand presses and releases across both manuals and the pedals,
/// then every key up: exactly silent, because every gain is worked afresh
/// from whole counts rather than added and taken away.
#[test]
fn ten_thousand_presses_leave_nothing_behind() {
    let mut p = silent_console_with_jazz_bars();
    p[P_LOWER_B + 2] = 1.0;
    p[P_PEDAL_16] = 1.0;
    p[P_KEYS] = 1.0;
    let mut organ = organ_with(p);
    let mut events: Vec<Event> = Vec::new();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut down = [false; 128];
    for i in 0..10_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let note = (24 + seed % 80) as u8;
        let status = if down[usize::from(note)] { 0x80 } else { 0x90 };
        down[usize::from(note)] = !down[usize::from(note)];
        events.push((i, status, note, 90));
    }
    for (note, _) in down.iter().enumerate().filter(|(_, d)| **d) {
        events.push((10_000, 0x80, note as u8, 0));
    }
    // The last releases' contacts settle, and the click's treble cut dies
    // out, within the first thousand samples after.
    render(&mut organ, &events, 11_000);
    assert!(render(&mut organ, &[], 4_096).iter().all(|&x| x == 0.0));
}

/// A drawbar pulled while a chord sounds glides there across the block: no
/// step bigger than the waveform's own, and it arrives where a fresh organ
/// with the bar already out would be.
#[test]
fn a_drawbar_moved_mid_chord_glides_without_a_click() {
    let chord = [held(60), held(64), held(67)];
    let mut organ = organ_with(silent_console_with_jazz_bars());
    let before = render(&mut organ, &chord, 4_096);
    organ.set_parameter(P_UPPER_B + 3, 1.0);
    let after = render(&mut organ, &[], 4_096);
    let step = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let joined: Vec<f32> = before[before.len() - 8..].iter().chain(&after[..256]).copied().collect();
    assert!(step(&joined) < 1.5 * step(&after[1_024..]), "{} against {}", step(&joined), step(&after[1_024..]));
    let mut fresh_panel = silent_console_with_jazz_bars();
    fresh_panel[P_UPPER_B + 3] = 1.0;
    let mut fresh = organ_with(fresh_panel);
    let settled = render(&mut fresh, &chord, 8_192);
    let wheel = wheel_hz(usize::from(MANUAL[MIDDLE_C_KEY][3]));
    let (a, b) = (tone_amplitude(&after[1_024..], wheel, RATE), tone_amplitude(&settled[5_120..], wheel, RATE));
    assert!((a / b - 1.0).abs() < 1.0e-3, "{a} against {b}");
}

/// The adjust keys choose the set: on A# the upper manual plays the A#
/// drawbars and not the B.
#[test]
fn the_upper_manual_plays_the_set_its_adjust_key_chose() {
    let mut p = one_bar(2, 8.0);
    p[P_UPPER_A + 3] = 1.0;
    p[P_UPPER_SET] = 0.0;
    let mut organ = organ_with(p);
    let out = render(&mut organ, &[held(MIDDLE_C)], (RATE * 0.5) as usize);
    let level = |bar: usize| tone_amplitude(&out, wheel_hz(usize::from(MANUAL[MIDDLE_C_KEY][bar])), RATE);
    assert!(level(3) > 1.0e-3, "the A# set's 4' is silent");
    assert!(level(2) < level(3) * 1.0e-2, "the B set's 8' is heard on A#");
}

/// A pedal on the third channel plays C1 from the first wheel, with its
/// octave half as loud.
#[test]
fn the_pedals_play_from_the_bottom_wheels() {
    let mut p = silent_console();
    p[P_PEDAL_16] = 1.0;
    p[P_KEYS] = 0.5;
    let mut organ = organ_with(p);
    let out = render(&mut organ, &[(0, 0x92, 24, 100)], (RATE * 1.0) as usize);
    let fundamental = tone_amplitude(&out, wheel_hz(1), RATE);
    let octave = tone_amplitude(&out, wheel_hz(13), RATE);
    assert!(fundamental > 0.005, "{fundamental}");
    assert!((octave / fundamental - 0.5).abs() < 0.02, "{}", octave / fundamental);
}
