//! Touch: velocity, each key's own pressure, channel pressure, the initial
//! pitch bend, and the ribbon.

use super::*;
use crate::testkit::{crossing_hz, rms, tone_amplitude};

/// Channel I alone, its sine alone, so a voice's level is one partial.
fn sine_panel() -> [f32; PARAM_COUNT] {
    let mut p = still();
    p[P_MIX] = 0.0;
    p[ch(0, C_VCF_LEVEL)] = 0.0;
    p[ch(0, C_SINE)] = 1.0;
    p[ch(0, C_SUSTAIN)] = 1.0;
    p
}

fn pressure_of(synth: &Cs80, key: u8) -> f64 {
    synth.voices.iter().find(|v| v.gate && v.note == key).map(Voice::pressure).unwrap()
}

/// INITIAL LEVEL makes a hard strike louder; at nothing, velocity is not
/// heard.
#[test]
fn velocity_moves_level_only_when_asked() {
    let mut p = sine_panel();
    let level = |p: [f32; PARAM_COUNT], velocity: u8| rms(&note(p, 60, velocity, 1.0, 0.5)[4_800..]);
    assert!((level(p, 30) - level(p, 120)).abs() < 1e-9);
    p[ch(0, C_INITIAL_LV)] = 1.0;
    assert!(level(p, 120) > 3.0 * level(p, 30));
}

/// A key's own pressure moves its own voice and no other: hold C4 and G4,
/// press G4. G4's partial rises; C4's voice is untouched.
#[test]
fn poly_pressure_moves_one_voice_only() {
    let mut p = sine_panel();
    p[ch(0, C_AFTER_LV)] = 1.0;
    let play = |press: bool| {
        let mut synth = cs80(p);
        let mut events = vec![at(0.0, 0x90, 60, 100), at(0.0, 0x90, 67, 100)];
        if press {
            events.push(at(0.2, 0xA0, 67, 127));
        }
        let out = render(&mut synth, &events, 0.8).0;
        (out, if press { (pressure_of(&synth, 60), pressure_of(&synth, 67)) } else { (0.0, 0.0) })
    };
    let (plain, _) = play(false);
    let (pressed, (c4, g4)) = play(true);
    assert_eq!(c4, 0.0);
    assert!(g4 > 0.99);
    let window = 28_800..38_400;
    let g4_hz = 440.0 * (-2.0f64 / 12.0).exp2();
    let c4_hz = 261.625_565;
    let lift = tone_amplitude(&pressed[window.clone()], g4_hz, RATE) / tone_amplitude(&plain[window.clone()], g4_hz, RATE);
    assert!(lift > 1.8, "G4 rose {lift}×");
    let difference: Vec<f32> = pressed.iter().zip(&plain).map(|(a, b)| a - b).collect();
    let g4_moved = tone_amplitude(&difference[window.clone()], g4_hz, RATE);
    let c4_moved = tone_amplitude(&difference[window], c4_hz, RATE);
    assert!(c4_moved < g4_moved * 1e-3, "C4 moved {c4_moved} against G4's {g4_moved}");
}

/// Channel pressure presses every held key; a key's own pressure after it
/// overrides that key alone.
#[test]
fn channel_pressure_presses_all_and_poly_overrides_one() {
    let mut synth = cs80(sine_panel());
    let events = [at(0.0, 0x90, 60, 100), at(0.0, 0x90, 67, 100), at(0.1, 0xD0, 64, 0), at(0.2, 0xA0, 60, 127)];
    render(&mut synth, &events, 0.15);
    let half = 64.0 / 127.0;
    assert!((pressure_of(&synth, 60) - half).abs() < 0.01 && (pressure_of(&synth, 67) - half).abs() < 0.01);
    render(&mut synth, &[], 0.15);
    let mut synth = cs80(sine_panel());
    render(&mut synth, &events, 0.4);
    assert!(pressure_of(&synth, 60) > 0.99);
    assert!((pressure_of(&synth, 67) - half).abs() < 0.01);
}

/// Pressure is smoothed: a jump from nothing to full arrives over about
/// 10 ms, not in one step.
#[test]
fn pressure_never_jumps() {
    let mut synth = cs80(sine_panel());
    render(&mut synth, &[at(0.0, 0x90, 60, 100), at(0.1, 0xA0, 60, 127)], 0.1 + 1.0 / 1_000.0);
    let early = pressure_of(&synth, 60);
    assert!(early > 0.0 && early < 0.3, "{early}");
}

/// The initial bend starts a hard strike flat by its depth and slides up.
#[test]
fn a_hard_strike_starts_flat_and_slides_up() {
    let mut p = sine_panel();
    p[P_INITIAL_BEND] = 1.0;
    let out = note(p, 69, 127, 1.0, 0.6);
    let early = crossing_hz(&out[..960], RATE);
    let late = crossing_hz(&out[19_200..], RATE);
    assert!((late - 440.0).abs() < 0.2, "{late}");
    assert!(early < 440.0 * (-0.5f64 / 12.0).exp2(), "{early}");
    let soft = note(p, 69, 1, 1.0, 0.1);
    assert!((crossing_hz(&soft[..960], RATE) - 440.0).abs() < 2.0, "a soft strike hardly bends");
}

/// The ribbon is linear in frequency: a full travel up is an octave, half
/// a travel down is half the frequency, and letting go returns at once.
#[test]
fn the_ribbon_bends_in_frequency_and_snaps_back() {
    let bent = |lsb: u8, msb: u8| {
        let mut synth = cs80(sine_panel());
        let out = render(&mut synth, &[at(0.0, 0xE0, lsb, msb), at(0.0, 0x90, 57, 100)], 0.5).0;
        crossing_hz(&out[4_800..], RATE)
    };
    assert!((bent(0x7F, 0x7F) / 220.0 - 2.0).abs() < 1e-3);
    assert!((bent(0x00, 0x20) / 220.0 - 0.5).abs() < 1e-3);
    let mut synth = cs80(sine_panel());
    let events = [at(0.0, 0xE0, 0x7F, 0x7F), at(0.0, 0x90, 57, 100), at(0.2, 0xE0, 0x00, 0x40)];
    let out = render(&mut synth, &events, 0.5).0;
    assert!((crossing_hz(&out[9_700..14_000], RATE) - 220.0).abs() < 0.5, "no glide back");
}
