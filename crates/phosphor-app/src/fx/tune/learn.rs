//! `r` on Tune's panel: the scale learned from notes played on the
//! keyboard, as the studio units learn one from MIDI.
//!
//! While it listens every key played lights its note on the strip; Enter
//! writes the strip — the notes played on, every other out — as one undo
//! step, and Esc leaves it as it was. Enter with nothing played is Esc.

use phosphor_dsp::fx::tune::{NoteRule, PARAM_NOTE_C};

use crate::sidechain::KeyAt;

/// A learn under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Learn {
    /// The Tune it learns for.
    pub at: KeyAt,
    /// The pitch classes played so far.
    pub notes: u16,
}

impl Learn {
    #[must_use]
    pub fn new(at: KeyAt) -> Self {
        Self { at, notes: 0 }
    }

    /// A key played.
    pub fn hear(&mut self, note: u8) {
        self.notes |= 1 << (note % 12);
    }

    /// How many notes it has.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.notes.count_ones()
    }

    /// What Enter writes over `params`: the notes played on, every other
    /// out. `None` with nothing played.
    #[must_use]
    pub fn written(&self, params: &[f32]) -> Option<Vec<f32>> {
        if self.notes == 0 {
            return None;
        }
        let rule = |r: NoteRule| NoteRule::ALL.iter().position(|&x| x == r).unwrap_or(0) as f32;
        let mut out = params.to_vec();
        for class in 0..12 {
            if let Some(v) = out.get_mut(PARAM_NOTE_C + class) {
                *v = rule(if self.notes & 1 << class != 0 { NoteRule::On } else { NoteRule::Remove });
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::tune::{default_natural_params, strip_masks};

    /// The notes of D minor played, in any octave and any order, twice
    /// over: the strip has them on and the other five out; nothing played
    /// writes nothing.
    #[test]
    fn the_notes_played_are_the_scale() {
        let mut learn = Learn::new(KeyAt { track: 0, slot: 0 });
        assert_eq!(learn.written(&default_natural_params()), None, "nothing played, nothing written");
        for note in [62, 64, 65, 67, 69, 70, 72, 50, 74] {
            learn.hear(note);
        }
        assert_eq!(learn.count(), 7);
        let params = learn.written(&default_natural_params()).unwrap();
        let (on, free, out) = strip_masks(&params);
        let d_minor: u16 = [2, 4, 5, 7, 9, 10, 0].iter().fold(0, |m, c| m | 1 << c);
        assert_eq!((on, free, out), (d_minor, 0, 0x0FFF & !d_minor));
    }
}
