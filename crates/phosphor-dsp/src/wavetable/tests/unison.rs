//! The unison law: each voice where the formula puts it, the stack as loud
//! as one voice at any count, the stereo image as the width says, and no
//! alias added.

use super::{frames, on, render, synth, SR};
use crate::testkit::{alias_db, crossing_hz, rms};
use crate::wavetable::curves::{detune_cents, note_hz};
use crate::wavetable::matrix::Spread;
use crate::wavetable::osc::{step_for, Osc, Place, Reading, Source};
use crate::wavetable::panel::{osc, osc_param, UNISON_MAX};
use crate::wavetable::table::factory;
use crate::wavetable::table::read::{partial_limit, Band, Lanes};
use crate::wavetable::warp::{Shaping, Warp};
use crate::wavetable::unison::{bent, place, Settings, Stack, MAX_UNISON};

fn settings(count: usize, cents: f64, spread: f64) -> Settings {
    Settings { count, cents, spread, blend: 0.75, width: 1.0, pan: 0.0 }
}

/// One voice of a stack alone, a sine at `hz`: its measured frequency.
fn measured(stack: &Stack, voice: usize, hz: f64) -> f64 {
    let table = factory::table(0);
    let lanes = Lanes::new(&table, Band::for_pitch(hz * stack.widest, partial_limit(SR)));
    let mut alone = *stack;
    alone.left = [0.0; MAX_UNISON];
    alone.right = [0.0; MAX_UNISON];
    alone.left[voice] = 1.0;
    let mut oscillator = Osc::default();
    oscillator.start(0.0, 0.0, 1);
    oscillator.aim(&alone, step_for(hz, SR), 16, true);
    let now = Source { table: &table, lanes: &lanes };
    let place = Place { position: 0.0, spread: Spread::default() };
    let reading = Reading::new(now, None, place, Shaping::new(Warp::Off, 0.0, 1.0), 0.0, 0.0);
    let left: Vec<f32> = (0..frames(2.0)).map(|_| oscillator.sample(&reading, &alone, false, false).left).collect();
    crossing_hz(&left, SR)
}

/// Every voice of every stack plays exactly where the formula puts it,
/// to a hundredth of a cent, the stack symmetric about the note, and a
/// voice alone exactly the note.
#[test]
fn detune_offsets_are_exact() {
    let hz = 440.0;
    for count in [1, 2, 3, 7, 16] {
        for spread in [0.0, 0.5, 1.0] {
            let stack = Stack::new(settings(count, 60.0, spread));
            for i in 0..count {
                let cents = 60.0 * bent(place(i, count), spread);
                let want = hz * (cents / 1_200.0).exp2();
                let got = measured(&stack, i, hz);
                let off = 1_200.0 * (got / want).log2();
                assert!(off.abs() < 0.01, "{count} voices, spread {spread}, voice {i}: {off:.4} cents off");
                let mirror = stack.ratios[count - 1 - i];
                assert!((stack.ratios[i] * mirror - 1.0).abs() < 1e-12, "voice {i} is not mirrored");
            }
        }
    }
    assert_eq!(Stack::new(settings(1, 100.0, 1.0)).ratios[0], 1.0);
}

/// The stack's gains carry one voice's power at any count and blend, so a
/// stack of random-phase voices is as loud as one.
#[test]
fn unison_level_is_flat() {
    for count in 1..=UNISON_MAX {
        for blend in [0.0, 0.5, 1.0] {
            let stack = Stack::new(Settings { blend, ..settings(count, 50.0, 0.0) });
            let power: f64 = (0..count).map(|i| f64::from(stack.left[i]).powi(2) + f64::from(stack.right[i]).powi(2)).sum();
            assert!((power - 1.0).abs() < 1e-6, "{count} voices at blend {blend}: power {power}");
        }
    }
    // Heard: wide detune, so every pair beats fast and a second averages it.
    let heard = |count: usize| {
        let mut s = synth(&[
            (osc_param(0, osc::UNISON), crate::switch::knob_for(count - 1, UNISON_MAX)),
            (osc_param(0, osc::DETUNE), 1.0),
        ]);
        let (left, right) = render(&mut s, &[(0, on(57, 100, 0))], frames(1.2));
        (rms(&left[frames(0.2)..]).powi(2) + rms(&right[frames(0.2)..]).powi(2)).sqrt()
    };
    let one = heard(1);
    for count in [4, 16] {
        let db = 20.0 * (heard(count) / one).log10();
        assert!(db.abs() < 0.5, "{count} voices are {db:+.2} dB from one");
    }
}

#[test]
fn width_zero_is_mono_and_full_alternates_sides() {
    let mono = Stack::new(Settings { width: 0.0, ..settings(8, 40.0, 0.0) });
    for i in 0..8 {
        assert!((mono.left[i] - mono.right[i]).abs() < 1e-7, "voice {i} leans at width zero");
    }
    let wide = Stack::new(settings(6, 40.0, 0.0));
    for i in 0..6 {
        let leans_left = wide.left[i] > wide.right[i];
        assert_eq!(leans_left, i % 2 == 0, "voice {i} is on the wrong side");
    }
    // The outer two are as far out as the image goes.
    assert!(wide.right[0].abs() < 1e-7 && wide.left[5].abs() < 1e-7);
}

/// Sixteen voices at the widest detune add no alias of their own: each
/// voice's band is chosen for the sharpest voice in the stack. Measured on
/// the Init saw, counting every voice's harmonics as harmonics: −108.2 dB
/// on C3, −134.9 on C7.
#[test]
fn unison_does_not_add_alias() {
    for note in [48.0, 96.0] {
        let mut s = synth(&[(osc_param(0, osc::UNISON), 1.0), (osc_param(0, osc::DETUNE), 1.0)]);
        let (left, _) = render(&mut s, &[(0, on(note as u8, 100, 0))], frames(0.2) + (1 << 16));
        let stack = Stack::new(settings(16, detune_cents(1.0), 0.0));
        let fundamentals: Vec<f64> = stack.ratios.iter().map(|r| note_hz(note) * r).collect();
        let db = alias_db(&left[frames(0.2)..frames(0.2) + (1 << 16)], &fundamentals, SR, 18_000.0);
        assert!(db < -95.0, "16 voices on note {note}: {db:.1} dB");
    }
}
