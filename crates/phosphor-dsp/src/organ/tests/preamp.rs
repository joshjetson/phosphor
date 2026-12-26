//! The preamp: the expression pedal and its bass compensation, the VOLUME
//! tablet, the drive, and controller 11.

use super::{organ_with, render, Event, RATE};
use crate::organ::keys::contacts::MANUAL;
use crate::organ::tonewheel::gears::wheel_hz;
use crate::organ::*;
use crate::testkit::tone_amplitude;
use phosphor_plugin::Plugin;

/// Middle C on 16' and 1' (65 Hz and 2.1 kHz — the bass and the treble),
/// nothing else moving.
fn console() -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    for index in (0..PARAM_COUNT).filter(|&i| is_drawbar(i)) {
        p[index] = 0.0;
    }
    p[P_UPPER_B] = 1.0;
    p[P_UPPER_B + 8] = 1.0;
    p[P_PERC] = 0.0;
    p[P_CLICK] = 0.0;
    p[P_VIB_UPPER] = 0.0;
    p[P_DRIVE] = 0.0;
    p
}

/// The 16' and the 1' of middle C, over the last half of a second.
fn bass_and_treble(p: [f32; PARAM_COUNT], events: &[Event]) -> (f64, f64) {
    let mut organ = organ_with(p);
    let out = render(&mut organ, events, RATE as usize);
    let tail = &out[(0.5 * RATE) as usize..];
    let at = |bus: usize| tone_amplitude(tail, wheel_hz(usize::from(MANUAL[25][bus])), RATE);
    (at(0), at(8))
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// The law: closed, 40 dB down above the shelf and 20 below it; half way,
/// half as far; the soft tablet 6 dB more everywhere.
#[test]
fn the_expression_law_halves_the_bass_fall() {
    use crate::organ::curves::expression_gains;
    let (treble, bass) = expression_gains(0.0, false);
    assert!((db(treble) + 40.0).abs() < 1.0e-9 && (db(bass) + 20.0).abs() < 1.0e-9);
    let (treble, bass) = expression_gains(0.5, true);
    assert!((db(treble) + 26.0).abs() < 1.0e-9 && (db(bass) + 16.0).abs() < 1.0e-9);
    assert_eq!(expression_gains(1.0, false), (1.0, 1.0));
}

/// Played: the pedal closed takes the 2 kHz treble down most of the 40 dB
/// and the 65 Hz bass about 20, the shelf's two sides; the soft tablet
/// takes 6 dB off everything.
#[test]
fn the_pedal_keeps_the_bass_as_it_closes() {
    let open = bass_and_treble(console(), &[(0, 0x90, 60, 100)]);
    let mut closed = console();
    closed[P_EXPRESSION] = 0.0;
    let shut = bass_and_treble(closed, &[(0, 0x90, 60, 100)]);
    let (treble, bass) = (db(shut.1 / open.1), db(shut.0 / open.0));
    assert!((-40.0..-34.0).contains(&treble), "treble {treble:.1} dB");
    assert!((-23.0..-19.0).contains(&bass), "bass {bass:.1} dB");
    let mut soft = console();
    soft[P_VOLUME] = 1.0;
    let soft = bass_and_treble(soft, &[(0, 0x90, 60, 100)]);
    assert!((db(soft.0 / open.0) + 6.0).abs() < 0.1 && (db(soft.1 / open.1) + 6.0).abs() < 0.1);
}

/// Controller 11 moves the pedal live; turning the knob takes it back.
#[test]
fn controller_eleven_is_the_pedal_until_the_knob_moves() {
    let open = bass_and_treble(console(), &[(0, 0x90, 60, 100)]);
    let pedalled = bass_and_treble(console(), &[(0, 0x90, 60, 100), (0, 0xB0, 11, 0)]);
    assert!(db(pedalled.1 / open.1) < -34.0, "{:.1} dB", db(pedalled.1 / open.1));
    let mut organ = organ_with(console());
    render(&mut organ, &[(0, 0x90, 60, 100), (0, 0xB0, 11, 0)], 4_096);
    organ.set_parameter(P_EXPRESSION, 0.999);
    let out = render(&mut organ, &[], RATE as usize);
    let treble = tone_amplitude(&out[(0.5 * RATE) as usize..], wheel_hz(usize::from(MANUAL[25][8])), RATE);
    assert!(db(treble / open.1).abs() < 0.5, "the knob did not take the pedal back: {:.1} dB", db(treble / open.1));
}

/// With the drive up a held note grows harmonics the wheels do not have —
/// even ones too, the curve being lopsided — and a quiet note comes out at
/// the level it went in. At the bottom of its travel the drive is out.
#[test]
fn the_drive_adds_harmonics_and_keeps_a_quiet_level() {
    let mut p = console();
    p[P_UPPER_B] = 0.0;
    p[P_UPPER_B + 2] = 1.0;
    p[P_UPPER_B + 3] = 0.0;
    let render_with = |drive: f32, chord: &[u8]| {
        let mut q = p;
        q[P_DRIVE] = drive;
        let mut organ = organ_with(q);
        let events: Vec<Event> = chord.iter().map(|&n| (0, 0x90, n, 100)).collect();
        render(&mut organ, &events, RATE as usize)[(0.5 * RATE) as usize..].to_vec()
    };
    let c = wheel_hz(usize::from(MANUAL[25][2]));
    let clean = render_with(0.0, &[60]);
    let driven = render_with(1.0, &[60]);
    assert!(tone_amplitude(&clean, 2.0 * c, RATE) < 1.0e-5);
    let second = db(tone_amplitude(&driven, 2.0 * c, RATE) / tone_amplitude(&driven, c, RATE));
    let third = db(tone_amplitude(&driven, 3.0 * c, RATE) / tone_amplitude(&driven, c, RATE));
    assert!(second > -40.0 && third > -40.0, "second {second:.1} dB, third {third:.1} dB");
    let gentle = render_with(0.01, &[60]);
    assert!(db(tone_amplitude(&gentle, c, RATE) / tone_amplitude(&clean, c, RATE)).abs() < 0.1);
}
