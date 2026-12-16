//! Chance, as a player sets it: the ladder `%` walks, the knob's range,
//! the words the screen uses, and how it is written to disk. The dice
//! themselves are the engine's — see [`phosphor_core::chance`].

use phosphor_core::chance::{ALWAYS, MIN};
use phosphor_core::clip::NoteSnapshot;

/// The rungs `%` steps down through, after 100: the values a player reaches
/// for, from "almost always" to "now and then". Off the bottom it wraps to
/// 100, so the same key undoes a chance it set.
const LADDER: [u8; 5] = [90, 75, 50, 25, 10];

/// The next rung below `current`, or back to 100 from the bottom. A value
/// the knob left between rungs steps to the rung under it.
#[must_use]
pub fn step_down(current: u8) -> u8 {
    LADDER.iter().copied().find(|&rung| rung < current).unwrap_or(ALWAYS)
}

/// `current` moved by `delta` percent, kept between 1 and 100 — what the
/// sequencer's chance knob turns.
#[must_use]
pub fn nudged(current: u8, delta: i32) -> u8 {
    (i32::from(current) + delta).clamp(i32::from(MIN), i32::from(ALWAYS)) as u8
}

/// What the screen says about a chance after it was set.
#[must_use]
pub fn words(chance: u8) -> String {
    if chance >= ALWAYS {
        "chance 100% \u{00b7} always plays".to_string()
    } else {
        format!("chance {chance}%")
    }
}

/// `%` on the piano roll: the note under the cursor steps down the ladder,
/// and every note in `indices` takes the value it lands on — so a mixed
/// selection settles to one chance rather than each note stepping its own.
/// Returns the new chance and how many notes took it, or `None` when the
/// cursor is not on a note.
pub fn step_notes(notes: &mut [NoteSnapshot], indices: &[usize], cursor: usize) -> Option<(u8, usize)> {
    let next = step_down(notes.get(cursor)?.chance);
    let mut touched = 0;
    for &i in indices {
        if let Some(n) = notes.get_mut(i) {
            n.chance = next;
            touched += 1;
        }
    }
    Some((next, touched))
}

/// How many of `notes` leave something to chance.
#[must_use]
pub fn left_to_chance(notes: &[NoteSnapshot]) -> usize {
    notes.iter().filter(|n| !n.muted && n.chance < ALWAYS).count()
}

/// Serde's default for a chance that was never written: every note and
/// step saved before chance existed always plays.
pub(crate) fn always() -> u8 {
    ALWAYS
}

/// A chance worth writing down: anything but the default, so a song that
/// uses none saves exactly as it always did.
#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
pub(crate) fn is_always(chance: &u8) -> bool {
    *chance >= ALWAYS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ladder walks down and wraps back to sure.
    #[test]
    fn the_ladder_walks_down_and_wraps() {
        let mut chance = ALWAYS;
        let mut seen = Vec::new();
        for _ in 0..6 {
            chance = step_down(chance);
            seen.push(chance);
        }
        assert_eq!(seen, vec![90, 75, 50, 25, 10, 100]);
        // A knob value between rungs steps to the one below it.
        assert_eq!(step_down(60), 50);
        assert_eq!(step_down(5), 100);
    }

    /// The knob never reaches zero — that is mute — nor passes 100.
    #[test]
    fn the_knob_stays_between_one_and_a_hundred() {
        assert_eq!(nudged(3, -25), 1);
        assert_eq!(nudged(95, 25), 100);
        assert_eq!(nudged(50, 5), 55);
    }

    /// A mixed selection takes the rung below the cursor note's chance.
    #[test]
    fn a_mixed_selection_settles_on_one_chance() {
        let mut notes = vec![NoteSnapshot::new(60, 100, 0, 240), NoteSnapshot::new(64, 100, 0, 240)];
        notes[1].chance = 25;
        assert_eq!(step_notes(&mut notes, &[0, 1], 0), Some((90, 2)));
        assert!(notes.iter().all(|n| n.chance == 90));
        assert_eq!(step_notes(&mut notes, &[0], 7), None, "no note under the cursor");
    }
}
