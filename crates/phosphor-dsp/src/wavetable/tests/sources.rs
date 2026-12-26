//! The matrix's sources beyond the first envelope pair and LFO: ENV 3,
//! LFO 2 to 4, the four macros, how hard a key was let go, and unison
//! spread — each moving what it is routed to, and nothing when it is not;
//! and the tap that shows the screen what they are doing.

use std::sync::Arc;

use phosphor_plugin::modtap::ModTap;
use phosphor_plugin::{MidiEvent, Plugin};

use super::{frames, off, on, render, synth};
use crate::switch::knob_for;
use crate::testkit::rms;
use crate::wavetable::bank::patch;
use crate::wavetable::matrix::{destination_knob, Plan, Source, Spread, SOURCE_COUNT};
use crate::wavetable::panel::{
    env, env_param, filt, filter_param, macro_param, osc, osc_param, slot, slot_param, ENVS, LFOS, MACROS, OSCS,
    PARAM_COUNT, UNISON_MAX,
};

/// Init with `routes` (source, destination, amount −1..1, bipolar) in the
/// first slots.
fn routed(routes: &[(Source, usize, f32, bool)]) -> Vec<(usize, f32)> {
    let mut panel = Vec::new();
    for (s, &(source, dest, amount, bipolar)) in routes.iter().enumerate() {
        panel.push((slot_param(s, slot::SOURCE), knob_for(source as usize, SOURCE_COUNT)));
        panel.push((slot_param(s, slot::DEST), destination_knob(dest)));
        panel.push((slot_param(s, slot::AMOUNT), 0.5 + 0.5 * amount));
        panel.push((slot_param(s, slot::POLARITY), knob_for(usize::from(bipolar), 2)));
    }
    panel
}

/// LFO 1 routed onto oscillator A's position, half way, either side.
pub(super) fn routing_onto_position() -> Vec<(usize, f32)> {
    routed(&[(Source::Lfo1, osc_param(0, osc::POS), 0.5, true)])
}

/// A held note on `panel`.
fn held(panel: &[(usize, f32)]) -> Vec<f32> {
    let mut s = synth(panel);
    render(&mut s, &[(0, on(48, 100, 0))], frames(0.6)).0
}

/// ENV 3 and every LFO but the first, each routed onto the cutoff, move
/// the sound; Init, with nothing routed, does not hear them.
#[test]
fn every_envelope_and_lfo_is_a_source() {
    let cut = filter_param(0, filt::CUTOFF);
    let mut lowered = vec![(cut, 0.4)];
    lowered.extend(routed(&[]));
    let plain = held(&lowered);
    let sources: Vec<Source> = (1..LFOS).map(Source::lfo).chain([Source::env(ENVS - 1)]).collect();
    for source in sources {
        let mut panel = lowered.clone();
        panel.extend(routed(&[(source, cut, 0.5, false)]));
        // ENV 3 is a pluck waiting to be routed; its fall is the move.
        assert_ne!(held(&panel), plain, "{source:?} moved nothing");
    }
}

/// A macro is its knob: routed onto a control, it moves it by exactly its
/// own position times the amount, and at nothing it moves nothing.
#[test]
fn a_macro_moves_by_its_own_position() {
    let cut = filter_param(0, filt::CUTOFF);
    for m in 0..MACROS {
        let mut panel = patch(0);
        for (index, value) in routed(&[(Source::macro_(m), cut, 0.8, false)]) {
            panel[index] = value;
        }
        let plan = Plan::read(&panel);
        for position in [0.0f32, 0.25, 1.0] {
            let mut sources = [0.0f32; SOURCE_COUNT];
            sources[Source::macro_(m) as usize] = position;
            let mut offsets = [0.0f32; PARAM_COUNT];
            plan.apply(&sources, &mut offsets, &mut [Spread::default(); OSCS]);
            assert!((offsets[cut] - 0.8 * position).abs() < 1e-6, "macro {m} at {position}: {}", offsets[cut]);
        }
    }
    // Played: the macro's knob turned moves a held note.
    let routed_up = routed(&[(Source::Macro1, cut, 0.6, false)]);
    let mut low = vec![(cut, 0.3)];
    low.extend(routed_up);
    let mut turned = low.clone();
    turned.push((macro_param(0), 1.0));
    assert_ne!(held(&turned), held(&low), "a turned macro moved nothing");
}

/// Init comes with its macros mapped — tone, morph, width, speed — and at
/// nothing, where they start, they move nothing: Init sounds as it does
/// with its matrix empty. Turned, each moves its sound.
#[test]
fn inits_macros_are_mapped_and_still_at_nothing() {
    let init = patch(0);
    let plan = Plan::read(&init);
    for knob in [filter_param(0, filt::CUTOFF), osc_param(0, osc::POS), osc_param(1, osc::POS), osc_param(0, osc::DETUNE)] {
        assert!(plan.moves(knob), "control {knob} is not mapped");
    }
    let mut empty = Vec::new();
    for s in 0..crate::wavetable::panel::SLOTS {
        for (field, value) in crate::wavetable::matrix::empty_slot().into_iter().enumerate() {
            empty.push((slot_param(s, field), value));
        }
    }
    assert_eq!(held(&[]), held(&empty), "a macro at nothing moved Init");
    let three = (osc_param(0, osc::UNISON), knob_for(2, UNISON_MAX));
    assert_ne!(held(&[three, (macro_param(2), 1.0)]), held(&[three]), "width moved nothing");
}

/// How hard a key is let go reaches the release: routed onto ENV 1's
/// release time, a hard let-go rings on longer than a soft one, and while
/// the key is held it is nothing — the note sounds as one never routed.
#[test]
fn the_release_velocity_reaches_the_release() {
    let release = env_param(0, env::RELEASE);
    let panel = [vec![(release, 0.2)], routed(&[(Source::ReleaseVelocity, release, 0.6, false)])].concat();
    let ring = |velocity: u8| {
        let mut s = synth(&panel);
        let off_at = frames(0.3);
        let events = [(0, on(48, 100, 0)), (off_at, MidiEvent { data2: velocity, ..off(48, 0) })];
        let (left, _) = render(&mut s, &events, frames(1.5));
        rms(&left[off_at + frames(0.1)..off_at + frames(0.3)])
    };
    assert!(ring(120) > ring(10) * 2.0, "a hard let-go rang no longer than a soft one");
    let unrouted = [vec![(release, 0.2)], routed(&[])].concat();
    assert_eq!(held(&panel)[..frames(0.3)], held(&unrouted)[..frames(0.3)], "it moved the note before it was let go");
}

/// Unison spread spreads a stack's voices across the table: routed onto
/// the position, a stack of three sounds unlike the stack unspread — and a
/// lone voice, at the middle of its stack, is not moved at all.
#[test]
fn unison_spread_moves_each_voice_by_its_place() {
    let pos = osc_param(0, osc::POS);
    let spread = routed(&[(Source::Spread, pos, 0.5, true)]);
    let three = (osc_param(0, osc::UNISON), knob_for(2, UNISON_MAX));
    let base = [(pos, 0.5), three];
    let spread_three = [base.to_vec(), spread.clone()].concat();
    assert_ne!(held(&spread_three), held(&base), "spread moved no voice of three");
    let lone = [vec![(pos, 0.5)], spread].concat();
    assert_eq!(held(&lone), held(&[(pos, 0.5)]), "spread moved a lone voice");
}

/// The tap shows the screen the newest note's push on every routed knob —
/// a macro's, exactly — and nothing once every note has died away.
#[test]
fn the_tap_shows_the_newest_note_push() {
    let cut = filter_param(0, filt::CUTOFF);
    let release = env_param(0, env::RELEASE);
    let panel = [vec![(macro_param(1), 0.5), (release, 0.0)], routed(&[(Source::Macro2, cut, 0.6, false)])].concat();
    let mut s = synth(&panel);
    let tap = Arc::new(ModTap::new(PARAM_COUNT));
    assert!(s.set_mod_tap(Arc::clone(&tap)).is_none(), "a tap was already there");
    let _ = render(&mut s, &[], frames(0.05));
    assert_eq!(tap.push(cut), None, "a push with nothing sounding");
    let _ = render(&mut s, &[(0, on(48, 100, 0))], frames(0.05));
    let push = tap.push(cut).expect("nothing published under a note");
    assert!((push - 0.3).abs() < 1e-6, "the push read {push}");
    let _ = render(&mut s, &[(0, off(48, 0))], frames(0.5));
    assert_eq!(tap.push(cut), None, "a push once the note had died away");
}

/// On any knob but a position, unison spread moves nothing.
#[test]
fn unison_spread_moves_only_a_position() {
    let cut = filter_param(0, filt::CUTOFF);
    let three = (osc_param(0, osc::UNISON), knob_for(2, UNISON_MAX));
    let panel = [vec![three, (cut, 0.4)], routed(&[(Source::Spread, cut, 0.8, true)])].concat();
    let mut s = synth(&panel);
    let _ = render(&mut s, &[(0, on(48, 100, 0))], frames(0.2));
    assert!(s.voices.iter().all(|v| v.offsets[cut] == 0.0), "spread moved the cutoff");
}
