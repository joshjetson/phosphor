//! The contacts under the keys, and which key a note plays.

use crate::organ::keys::contacts::{BUSSES, MANUAL, MANUAL_KEYS, PEDAL, PEDAL_KEYS};
use crate::organ::keys::{Key, Keyboard, KeysMode, Manual, Routing};
use crate::organ::tonewheel::gears::{MANUAL_FIRST, WHEELS};

/// The runs of consecutive wheels a busbar takes across the 61 keys, as
/// (first, last) pairs.
fn runs(bus: usize) -> Vec<(u8, u8)> {
    let mut runs: Vec<(u8, u8)> = Vec::new();
    for row in &MANUAL[1..] {
        let wheel = row[bus];
        match runs.last_mut() {
            Some((_, last)) if wheel == *last + 1 => *last = wheel,
            _ => runs.push((wheel, wheel)),
        }
    }
    runs
}

/// The 16' and 1' busbars take the wheels Electric Druid's table gives:
/// the 16' repeats 13-24 under the bottom octave, and the 1' folds back
/// into 80-91 and then 80-85 over the top.
#[test]
fn the_busbars_fold_back_as_the_wiring_does() {
    assert_eq!(runs(0), [(13, 24), (13, 61)]);
    assert_eq!(runs(BUSSES - 1), [(49, 91), (80, 91), (80, 85)]);
    // The 8' plays every key's own wheel, 13 (C2) to 73 (C7).
    assert_eq!(runs(2), [(13, 73)]);
}

/// Every contact of a manual lands on a manual wheel, never one of the
/// pedals' own twelve; and middle C's nine are its nine harmonics.
#[test]
fn the_manuals_use_wheels_13_to_91() {
    for (key, row) in MANUAL.iter().enumerate().skip(1) {
        for &wheel in row {
            assert!((MANUAL_FIRST..=WHEELS).contains(&usize::from(wheel)), "key {key}: wheel {wheel}");
        }
    }
    assert_eq!(MANUAL.len(), MANUAL_KEYS + 1);
    // Middle C is key 25, its 8' wheel 37.
    assert_eq!(MANUAL[25], [25, 44, 37, 49, 56, 61, 65, 68, 73]);
}

/// Pedal 1 is C1 on the first wheel, its 8' bar an octave up, and every
/// pedal's contacts are on the generator.
#[test]
fn the_pedals_start_on_the_first_wheel() {
    assert_eq!(PEDAL[1][0], 1);
    assert_eq!(PEDAL[1][3], 13);
    assert!(PEDAL[1..=PEDAL_KEYS].iter().flatten().all(|&w| (1..=WHEELS).contains(&usize::from(w))));
}

const SPLIT: Routing = Routing { mode: KeysMode::Split, split: 60, pedal_split: 48 };

fn key(manual: Manual, number: u8) -> Key {
    Key { manual, number }
}

/// Each KEYS mode sends a note where it says, and a note off the end of a
/// keyboard plays the key of its name inside it.
#[test]
fn notes_go_to_the_manual_the_keys_mode_says() {
    let upper = Routing { mode: KeysMode::Upper, ..SPLIT };
    assert_eq!(upper.key(0, 60), key(Manual::Upper, 25));
    assert_eq!(upper.key(2, 30), key(Manual::Upper, 7), "F#1 plays the bottom F# of the manual");
    assert_eq!(upper.key(0, 100), key(Manual::Upper, 53), "E7 plays the top E");
    let channels = Routing { mode: KeysMode::Channels, ..SPLIT };
    assert_eq!(channels.key(0, 60).manual, Manual::Upper);
    assert_eq!(channels.key(1, 60).manual, Manual::Lower);
    assert_eq!(channels.key(2, 36), key(Manual::Pedal, 13));
    assert_eq!(channels.key(9, 60).manual, Manual::Upper);
    assert_eq!(SPLIT.key(0, 60).manual, Manual::Upper);
    assert_eq!(SPLIT.key(0, 59), key(Manual::Lower, 24));
    assert_eq!(SPLIT.key(0, 48).manual, Manual::Lower);
    assert_eq!(SPLIT.key(0, 47), key(Manual::Pedal, 24));
}

/// A note-off lets go of the key its note-on pressed, even after the split
/// moved; a key two notes hold stays down until both let go.
#[test]
fn a_note_lets_go_of_the_key_it_pressed() {
    let mut keyboard = Keyboard::new();
    let pressed = keyboard.note_on(SPLIT, 0, 55);
    assert_eq!(pressed, Some(key(Manual::Lower, 20)));
    assert_eq!(keyboard.note_off(0, 55), pressed, "moving the split cannot strand the key");
    assert_eq!(keyboard.note_on(SPLIT, 0, 96), Some(key(Manual::Upper, 61)));
    assert_eq!(keyboard.note_on(SPLIT, 0, 108), None, "C8 lands on C7's key, already down");
    assert_eq!(keyboard.note_on(SPLIT, 0, 96), None, "a repeated note-on is not a second key");
    assert_eq!(keyboard.note_off(0, 96), None, "C8 still holds the key");
    assert_eq!(keyboard.note_off(0, 108), Some(key(Manual::Upper, 61)));
    assert_eq!(keyboard.note_off(0, 108), None, "a stray note-off lets go of nothing");
}
