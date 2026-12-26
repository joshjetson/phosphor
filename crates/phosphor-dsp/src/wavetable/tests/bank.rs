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
        let mut s = WavetableSynth::new();
        s.init(SR, 128);
        s.set_parameter(P_PATCH, patch_knob(index));
        s.deliver_factory_tables();
        let chord = [(0, on(48, 110, 0)), (0, on(55, 110, 0)), (0, on(64, 110, 0)), (frames(1.5), off(48, 0)), (frames(1.5), off(55, 0)), (frames(1.5), off(64, 0))];
        let (left, right) = render(&mut s, &chord, frames(2.0));
        let heard = rms(&left[..frames(1.5)]).max(rms(&right[..frames(1.5)]));
        assert!(heard > 0.005, "{name} is all but silent: {heard}");
        assert!(peak(&left).max(peak(&right)) < 0.95, "{name} hits the ceiling");
    }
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
