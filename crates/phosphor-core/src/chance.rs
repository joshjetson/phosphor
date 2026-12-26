//! Chance: notes that sometimes play.
//!
//! A note or a step carries a chance from 1 to 100 percent, and every time
//! the song reaches it a die is thrown. The die is not random. It is a hash
//! of where the note is — the track's seat in the song, the song tick it
//! strikes on, its pitch — and of which time round the loop brace this is,
//! so the same song played the same way throws the same dice: an export is
//! what was heard, two renders are the same samples, and a part that went
//! round the loop four times varied four times and will vary the same four
//! ways again. Nothing here reads a clock, a thread or a seed the machine
//! chose.
//!
//! The one function that decides is [`plays`]. The clip player calls it per
//! note through [`Skipped::admit`], the step sequencer per step (a chord step
//! throws once for all its notes), and the offline roads — the MIDI file,
//! the print of a clip's MIDI effects — through [`first_pass`], as the first
//! time through. Integer arithmetic and nothing else, so the audio thread can
//! ask it as often as it likes.

use crate::clip::{ClipEvent, NoteSnapshot};

/// A note that always plays. The default, and what every note recorded,
/// drawn or imported is given.
pub const ALWAYS: u8 = 100;

/// The lowest chance a note can be set to. Zero would be a note that never
/// plays, which is what mute is for.
pub const MIN: u8 = 1;

/// Where a throw happens, apart from the note itself: which track, and
/// which time round the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dice {
    /// The track's place in the song's track list, counting from zero. The
    /// same number live and in every render, because it is a fact about the
    /// song rather than about the engine that happens to be playing it.
    pub seat: u32,
    /// How many times the loop brace has wrapped since play began: 0 the
    /// first time through, and always 0 with the loop off.
    pub pass: u32,
}

impl Dice {
    /// The first time through — what a render, a print or a MIDI file of
    /// the track at `seat` plays.
    #[must_use]
    pub const fn first_pass(seat: u32) -> Self {
        Self { seat, pass: 0 }
    }
}

/// SplitMix64's finaliser: every input bit reaches every output bit. Our
/// own copy, so the dice cannot change under us with a standard library
/// whose hasher is free to change between releases.
pub(crate) const fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether a note with `chance` percent, struck at song tick `tick` with
/// `key` (its pitch, or a step's own key — see the sequencer), plays this
/// time.
///
/// A chance of 100 or more answers at once, so a song that uses none pays a
/// comparison per note and nothing else. Each of the four facts is folded
/// in through its own round of the mixer, so two notes that differ in only
/// one of them throw unrelated dice.
#[must_use]
pub fn plays(chance: u8, dice: Dice, tick: i64, key: u8) -> bool {
    if chance >= ALWAYS {
        return true;
    }
    let mut h = splitmix64(u64::from(dice.seat));
    h = splitmix64(h ^ tick as u64);
    h = splitmix64(h ^ u64::from(key));
    h = splitmix64(h ^ u64::from(dice.pass));
    h % 100 < u64::from(chance)
}

/// The pitches whose last note-on was thrown out, so their note-off is
/// thrown out with it. One bit a key: marking and checking are a shift and
/// a mask, and the whole book is two words a track.
///
/// A strike that plays clears its key's bit, so an off can only ever be
/// swallowed for the strike just before it — never left owed to a later
/// note, which would hang it. Two notes of one pitch overlapping on one
/// track, the first skipped and the second played, then let the first's
/// off through early: a short note where a hung one is the alternative. A
/// pitch overlapping itself is rare in a clip, and the exact answer is a
/// table that could grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Skipped([u64; 2]);

impl Skipped {
    /// Forget every skipped note — at a stop, a jump, a loop's wrap: any
    /// note-off still owed belongs to a time that is not coming back.
    pub fn clear(&mut self) {
        self.0 = [0; 2];
    }

    /// Whether `event`, at song tick `tick`, goes on to the instrument. A
    /// note-on throws its dice; a note-off follows its note-on's fate, and
    /// so does the key's pressure — a skipped note has no voice to press,
    /// and a render, which takes the skipped note out whole, sends none; a
    /// controller always goes.
    pub fn admit(&mut self, dice: Dice, tick: i64, event: &ClipEvent) -> bool {
        let key = event.data1 & 0x7F;
        let (word, bit) = (usize::from(key >> 6), 1u64 << (key & 63));
        match event.status & 0xF0 {
            0x90 if event.data2 > 0 => {
                if plays(event.chance, dice, tick, key) {
                    // A strike that plays owns the key's next off, whatever
                    // an earlier skipped strike left behind — an edit can
                    // take away the off that bit was waiting for.
                    self.0[word] &= !bit;
                    true
                } else {
                    self.0[word] |= bit;
                    false
                }
            }
            0x80 | 0x90 => {
                let skipped = self.0[word] & bit != 0;
                self.0[word] &= !bit;
                !skipped
            }
            0xA0 => self.0[word] & bit == 0,
            _ => true,
        }
    }
}

/// Throw the dice over a clip's notes, as one time through: the notes that
/// do not play are taken out, and the ones that do are left at [`ALWAYS`] —
/// they have been decided. `start` is the clip's first tick in the song.
///
/// What a printed clip and a MIDI file hold: the first pass, which is also
/// what a render plays, so the three agree.
pub fn first_pass(notes: &mut Vec<NoteSnapshot>, seat: u32, start: i64) {
    let dice = Dice::first_pass(seat);
    notes.retain_mut(|n| {
        let keep = n.muted || plays(n.chance, dice, start + n.start_tick, n.note);
        n.chance = ALWAYS;
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(tick: i64, key: u8, chance: u8) -> ClipEvent {
        ClipEvent::note_on(tick, key, 100, chance)
    }

    /// The default is free and certain.
    #[test]
    fn a_full_chance_always_plays() {
        for tick in 0..2000 {
            assert!(plays(ALWAYS, Dice::default(), tick, 60));
        }
    }

    /// The same facts throw the same die, every time.
    #[test]
    fn the_dice_are_the_same_every_time() {
        let dice = Dice { seat: 3, pass: 2 };
        let first: Vec<bool> = (0..500).map(|t| plays(50, dice, t * 240, 60)).collect();
        let again: Vec<bool> = (0..500).map(|t| plays(50, dice, t * 240, 60)).collect();
        assert_eq!(first, again);
    }

    /// Fifty percent comes out near half, and ten near a tenth — the hash
    /// is not leaning on one side.
    #[test]
    fn the_odds_are_what_they_say() {
        for chance in [10u8, 25, 50, 75, 90] {
            let hits = (0..10_000).filter(|&t| plays(chance, Dice::default(), t * 120, 64)).count();
            let expected = 100 * usize::from(chance);
            assert!(
                hits.abs_diff(expected) < 300,
                "{chance}% played {hits} of 10000"
            );
        }
    }

    /// Another pass, another track, another pitch: other dice.
    #[test]
    fn each_fact_changes_the_dice() {
        let base: Vec<bool> = (0..200).map(|t| plays(50, Dice::default(), t * 240, 60)).collect();
        let other_pass: Vec<bool> =
            (0..200).map(|t| plays(50, Dice { seat: 0, pass: 1 }, t * 240, 60)).collect();
        let other_seat: Vec<bool> =
            (0..200).map(|t| plays(50, Dice { seat: 1, pass: 0 }, t * 240, 60)).collect();
        let other_key: Vec<bool> = (0..200).map(|t| plays(50, Dice::default(), t * 240, 61)).collect();
        assert_ne!(base, other_pass);
        assert_ne!(base, other_seat);
        assert_ne!(base, other_key);
    }

    /// A skipped note's off is swallowed with it, and nothing else's is.
    #[test]
    fn a_skipped_note_takes_its_off_with_it() {
        let dice = Dice::default();
        // A tick whose die says no at 1%.
        let tick = (0..).map(|t| t * 240).find(|&t| !plays(1, dice, t, 60)).unwrap();
        let mut book = Skipped::default();
        assert!(!book.admit(dice, tick, &on(tick, 60, 1)));
        assert!(book.admit(dice, tick, &on(tick, 64, ALWAYS)), "a sure note was thrown out");
        assert!(!book.admit(dice, tick + 10, &ClipEvent::note_off(tick + 10, 60)), "the skipped off got through");
        assert!(book.admit(dice, tick + 10, &ClipEvent::note_off(tick + 10, 64)), "a played off was swallowed");
        // The book is clean again: the next off of that pitch is a real one.
        assert!(book.admit(dice, tick + 20, &ClipEvent::note_off(tick + 20, 60)));
    }

    /// A skipped note's pressure is swallowed with it — a render takes the
    /// skipped note out whole, pressure and all, and playback must match —
    /// and a played note's pressure goes on.
    #[test]
    fn a_skipped_note_takes_its_pressure_with_it() {
        let dice = Dice::default();
        let tick = (0..).map(|t| t * 240).find(|&t| !plays(1, dice, t, 60)).unwrap();
        let mut book = Skipped::default();
        assert!(!book.admit(dice, tick, &on(tick, 60, 1)));
        assert!(book.admit(dice, tick, &on(tick, 64, ALWAYS)));
        assert!(!book.admit(dice, tick, &ClipEvent::new(tick, 0xA0, 60, 90)), "a skipped note's pressure got through");
        assert!(book.admit(dice, tick, &ClipEvent::new(tick, 0xA0, 64, 90)), "a played note's pressure was swallowed");
        assert!(!book.admit(dice, tick + 10, &ClipEvent::note_off(tick + 10, 60)));
        assert!(book.admit(dice, tick + 20, &ClipEvent::new(tick + 20, 0xA0, 60, 10)), "pressure after the skip was swallowed");
    }

    /// A skipped strike whose off never comes — an edit took it away —
    /// cannot swallow the off of the next strike of that key that plays.
    #[test]
    fn a_played_strike_owns_its_own_off() {
        let dice = Dice::default();
        let tick = (0..).map(|t| t * 240).find(|&t| !plays(1, dice, t, 60)).unwrap();
        let mut book = Skipped::default();
        assert!(!book.admit(dice, tick, &on(tick, 60, 1)));
        assert!(book.admit(dice, tick + 480, &on(tick + 480, 60, ALWAYS)));
        assert!(book.admit(dice, tick + 600, &ClipEvent::note_off(tick + 600, 60)), "the played note's off was swallowed");
    }

    /// Throwing never allocates — it runs on the audio thread.
    #[test]
    fn throwing_allocates_nothing() {
        let events: Vec<ClipEvent> =
            (0..64).flat_map(|i| [on(i * 120, 60, 50), ClipEvent::note_off(i * 120 + 60, 60)]).collect();
        let mut book = Skipped::default();
        let allocations = crate::alloc_count::allocations_during(|| {
            for e in &events {
                let _ = book.admit(Dice { seat: 2, pass: 5 }, e.tick, e);
            }
            book.clear();
        });
        assert_eq!(allocations, 0);
    }

    /// The first pass of a clip keeps the notes the engine plays on its
    /// first time through, at full chance, the same way every time.
    #[test]
    fn the_first_pass_keeps_what_the_engine_plays() {
        let notes: Vec<NoteSnapshot> = (0..32)
            .map(|i| NoteSnapshot { chance: 50, ..NoteSnapshot::new(60, 100, i * 240, 120) })
            .collect();
        let mut once = notes.clone();
        first_pass(&mut once, 1, 3840);
        let mut twice = notes.clone();
        first_pass(&mut twice, 1, 3840);
        assert_eq!(once, twice);
        assert!(!once.is_empty() && once.len() < 32, "a coin came up the same 32 times: {}", once.len());
        assert!(once.iter().all(|n| n.chance == ALWAYS));
        // Exactly the strikes the engine would let through.
        let mut book = Skipped::default();
        let engine: Vec<i64> = notes
            .iter()
            .map(|n| ClipEvent::note_on(n.start_tick, n.note, n.velocity, n.chance))
            .filter(|e| book.admit(Dice::first_pass(1), 3840 + e.tick, e))
            .map(|e| e.tick)
            .collect();
        assert_eq!(once.iter().map(|n| n.start_tick).collect::<Vec<_>>(), engine);
    }
}
