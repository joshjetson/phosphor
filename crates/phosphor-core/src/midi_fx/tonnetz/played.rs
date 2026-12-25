//! What the panel is told besides the walk, in the walk word's spare bits.

use super::colour::Colour;
use super::layers::{Action, Layer, COLOUR, NAMED};
use super::walk;

/// The colour the chord landed with and the voicing key's colour toggle —
/// the panel works out the rest from the chord knob — the layer of moves
/// the last move key was on, the voicing keys' octaves, and the note the
/// pads' bottom-left pad plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    /// A key's own colour, or plain for the chord knob's.
    pub colour: Colour,
    /// The voicing key's toggle of the chord knob's colour.
    pub flip: bool,
    pub layer: Layer,
    /// The pitch class the bottom-left pad plays.
    pub corner: u8,
    /// The voicing keys' octaves — on the grid, which has none, the row
    /// played last, counted from C4's.
    pub octaves: i8,
}

impl Played {
    const SHIFT: u32 = 50;

    /// The bits a walk word carries these in, ORed over the walk's own.
    #[must_use]
    pub fn bits(self) -> u64 {
        let colour = u64::from(self.colour.index());
        let layer = u64::from(self.layer.index());
        let octaves = (self.octaves.clamp(-3, 3) + 4) as u64;
        let corner = u64::from(self.corner % 12);
        (colour | layer << 3 | octaves << 6 | corner << 9 | u64::from(self.flip) << 13) << Self::SHIFT
    }

    /// What a walk word says, or the resting state for a word with none.
    #[must_use]
    pub fn from_word(word: u64) -> Self {
        let bits = word >> Self::SHIFT;
        let field = |shift: u32, width: u32| ((bits >> shift) & ((1 << width) - 1)) as u8;
        if word == 0 {
            return Self { colour: Colour::Plain, flip: false, layer: Layer::Single, corner: 0, octaves: 0 };
        }
        Self {
            colour: Colour::from_index(field(0, 3)),
            flip: field(13, 1) != 0,
            layer: Layer::from_index(field(3, 3)),
            octaves: field(6, 3) as i8 - 4,
            corner: field(9, 4) % 12,
        }
    }
}

/// The colour a key lands with, by its index.
const fn own(action: Action) -> u8 {
    match action {
        Action::Go(_, colour) => colour.index(),
        _ => 0,
    }
}

const _: () = {
    let mut k = 0;
    while k < 12 {
        assert!(own(COLOUR[k].action) < 8 && own(NAMED[k].action) < 8, "a key's colour outgrew its three bits");
        k += 1;
    }
};
const _: () = assert!(Played::SHIFT + 14 <= 64, "the panel word is full");
const _: () = assert!(10 + 5 * walk::MAX_TRAIL as u32 <= Played::SHIFT, "the trail reaches the played bits");
