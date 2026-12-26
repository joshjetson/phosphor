//! The factory bank: every patch whole and playable, named once, and the
//! patch knob loading exactly the patch it names.

use phosphor_plugin::Plugin;

use super::{frames, off, on, render, SR};
use crate::testkit::{peak, rms};
use crate::wavetable::bank::{category, patch, patch_knob, PATCH_COUNT, PATCH_NAMES};
use crate::wavetable::panel::{steps, PARAM_COUNT, P_PATCH};
use crate::wavetable::WavetableSynth;

/// Every patch plays a chord that sounds and stays under full scale, and
/// every control of it is inside its travel, every selector on a position.
#[test]
fn every_patch_is_whole_and_plays() {
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        let panel = patch(index);
        for (control, &value) in panel.iter().enumerate() {
            assert!((0.0..=1.0).contains(&value), "{name} control {control} at {value}");
            if let Some(count) = steps(control) {
                let at = crate::switch::selector(value, count);
                assert_eq!(crate::switch::knob_for(at, count), value, "{name} control {control} between positions");
            }
        }
        let (left, right) = chord(index);
        let heard = held_level(&left, &right);
        assert!(heard > 0.005, "{name} is all but silent: {heard}");
        assert!(peak(&left).max(peak(&right)) < 0.95, "{name} hits the ceiling");
    }
}

/// The level match: stepping through the bank, no patch jumps out or
/// drops away — each one's loudest moment on the chord within 3 dB of
/// Init's. Measured, the bank spans −32.5 to −27.3 dB against Init's −29.9.
#[test]
fn every_patch_stands_near_inits_level() {
    let db = |index: usize| {
        let (left, right) = chord(index);
        20.0 * loudest(&left, &right).log10()
    };
    let init = db(0);
    for (index, name) in PATCH_NAMES.iter().enumerate().skip(1) {
        let off = db(index) - init;
        assert!(off.abs() <= 3.0, "{name} stands {off:+.1} dB from Init");
    }
}

/// Each patch's level on the chord above, as the silence check reads it,
/// in decibels: the figures the level match is made from.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_every_patch_level() {
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        let (left, right) = chord(index);
        let db = |level: f64| 20.0 * level.log10();
        // And its peak on two hands' eight notes at full velocity, the
        // headroom test's loudest case.
        let mut s = WavetableSynth::new();
        s.init(SR, 128);
        s.set_parameter(P_PATCH, patch_knob(index));
        s.deliver_factory_tables();
        let eight: Vec<_> = [36u8, 43, 48, 55, 60, 64, 67, 72].iter().map(|&n| (0, on(n, 127, 0))).collect();
        let (l8, r8) = render(&mut s, &eight, frames(1.2));
        println!(
            "{index:3} {name:<16} held {:6.1} dB  loudest {:6.1} dB  eight-note peak {:.3}",
            db(held_level(&left, &right)),
            db(loudest(&left, &right)),
            peak(&l8).max(peak(&r8))
        );
    }
}

/// The loudest 100 ms of the chord, held or let go: how loud a patch
/// sounds, a pluck's strike or a pad's swell alike.
fn loudest(left: &[f32], right: &[f32]) -> f64 {
    let window = frames(0.1);
    (0..left.len() - window).step_by(window / 4).map(|at| rms(&left[at..at + window]).max(rms(&right[at..at + window]))).fold(0.0, f64::max)
}

/// Patch `index` playing a C-major triad held 1.5 s, two seconds of it.
fn chord(index: usize) -> (Vec<f32>, Vec<f32>) {
    let mut s = WavetableSynth::new();
    s.init(SR, 128);
    s.set_parameter(P_PATCH, patch_knob(index));
    s.deliver_factory_tables();
    let chord = [(0, on(48, 110, 0)), (0, on(55, 110, 0)), (0, on(64, 110, 0)), (frames(1.5), off(48, 0)), (frames(1.5), off(55, 0)), (frames(1.5), off(64, 0))];
    render(&mut s, &chord, frames(2.0))
}

/// How loud the chord is while it is held: the louder side's level.
fn held_level(left: &[f32], right: &[f32]) -> f64 {
    rms(&left[..frames(1.5)]).max(rms(&right[..frames(1.5)]))
}

/// Every patch has a name of its own and a category, and each category's
/// patches sit together, Init first and alone in its own.
#[test]
fn the_patches_are_named_once_and_grouped_by_category() {
    let mut seen = std::collections::HashSet::new();
    for name in PATCH_NAMES {
        assert!(seen.insert(name), "two patches are called {name}");
        assert!(!name.is_empty(), "a patch has no name");
    }
    let mut finished = std::collections::HashSet::new();
    for index in 1..PATCH_COUNT {
        let (was, is) = (category(index - 1), category(index));
        if was != is {
            assert!(finished.insert(was), "the {was} patches are not together");
        }
        assert!(!finished.contains(is), "the {is} patches are not together");
    }
    assert_eq!((PATCH_NAMES[0], category(0)), ("Init", "init"));
    assert_ne!(category(1), "init");
}

/// The bank's promise: a hundred patches, and every one past Init puts the
/// mod wheel on something (velocity reaches the level in every patch, and
/// the four macros come mapped from Init).
#[test]
fn a_hundred_patches_each_with_the_wheel_on_something() {
    use crate::wavetable::matrix::Source;
    use crate::wavetable::panel::{slot, slot_param, SLOTS};
    assert_eq!(PATCH_COUNT, 100);
    let wheel = crate::switch::knob_for(Source::Wheel as usize, crate::wavetable::matrix::SOURCE_COUNT);
    for (index, name) in PATCH_NAMES.iter().enumerate().skip(1) {
        let panel = patch(index);
        let routed = (0..SLOTS).any(|s| panel[slot_param(s, slot::SOURCE)] == wheel && panel[slot_param(s, slot::AMOUNT)] != 0.5);
        let via = (0..SLOTS).any(|s| panel[slot_param(s, slot::VIA)] == wheel);
        assert!(routed || via, "{name} leaves the mod wheel doing nothing");
    }
}

/// The patch knob loads the whole panel of the patch it lands on, and Init
/// is the panel a new instrument starts on.
#[test]
fn the_patch_knob_loads_its_patch() {
    let mut s = WavetableSynth::new();
    assert_eq!(s.params, patch(0));
    for index in [3, PATCH_COUNT - 1, 0] {
        s.set_parameter(P_PATCH, patch_knob(index));
        assert_eq!(s.params, patch(index), "patch {index}");
    }
    assert_eq!(s.params.len(), PARAM_COUNT);
}
