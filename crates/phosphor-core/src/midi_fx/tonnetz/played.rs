//! What the panel is told besides the walk, in the walk word's spare bits.

use super::layers::{Colour, Layer};
use super::walk;

/// The chord's colour, the layer the last key was on, the voicing keys'
/// octaves, and — sharing four bits, since only one mode has each — how
/// far the keyboard's octave buttons have it moved, or the note the pads'
/// bottom-left pad plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    pub colour: Colour,
    pub layer: Layer,
    /// Octaves the keyboard is shifted from where its size puts it.
    pub page: i8,
    /// The pitch class the bottom-left pad plays.
    pub corner: u8,
    pub octaves: i8,
}

impl Played {
    const SHIFT: u32 = 50;

    /// The bits a walk word carries these in, ORed over the walk's own.
    #[must_use]
    pub fn bits(self, pads: bool) -> u64 {
        let colour = u64::from(self.colour.index());
        let layer = u64::from(self.layer.index());
        let octaves = (self.octaves.clamp(-3, 3) + 4) as u64;
        let shared = if pads { u64::from(self.corner % 12) } else { (self.page.clamp(-7, 7) + 8) as u64 };
        (colour | layer << 3 | octaves << 6 | shared << 9) << Self::SHIFT
    }

    /// What a walk word says — its four shared bits read as the pads'
    /// corner when `pads` — or the resting state for a word with none.
    #[must_use]
    pub fn from_word(word: u64, pads: bool) -> Self {
        let bits = word >> Self::SHIFT;
        let field = |shift: u32, width: u32| ((bits >> shift) & ((1 << width) - 1)) as u8;
        if word == 0 {
            return Self { colour: Colour::Plain, layer: Layer::Single, page: 0, corner: 0, octaves: 0 };
        }
        let shared = field(9, 4);
        Self {
            colour: Colour::from_index(field(0, 3)),
            layer: Layer::from_index(field(3, 3)),
            octaves: field(6, 3) as i8 - 4,
            page: if pads { 0 } else { shared as i8 - 8 },
            corner: if pads { shared % 12 } else { 0 },
        }
    }
}

const _: () = assert!(Played::SHIFT + 13 <= 63, "the panel word is full");
const _: () = assert!(10 + 5 * walk::MAX_TRAIL as u32 <= Played::SHIFT, "the trail reaches the played bits");
