//! The keys the player is holding down right now, from the MIDI keyboard or
//! the computer keyboard — for the piano roll's keys to light under the
//! fingers. A bit a note, so a key is set, cleared and asked about in one
//! step, every frame, with nothing allocated.

/// The notes held, one bit each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LiveKeys(u128);

impl LiveKeys {
    /// A key went down (`on`) or came up.
    pub fn set(&mut self, note: u8, on: bool) {
        let bit = 1u128 << (note & 0x7F);
        if on {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }

    /// Whether `note` is held.
    #[must_use]
    pub fn holds(self, note: u8) -> bool {
        self.0 & (1u128 << (note & 0x7F)) != 0
    }

    /// Every held note as a bit, note 0 the lowest.
    #[must_use]
    pub fn bits(self) -> u128 {
        self.0
    }

    /// Let every key go — a panic, or the keys going to another track.
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_held_until_it_comes_up() {
        let mut keys = LiveKeys::default();
        keys.set(60, true);
        keys.set(127, true);
        assert!(keys.holds(60) && keys.holds(127) && !keys.holds(61));
        keys.set(60, false);
        assert!(!keys.holds(60));
        keys.clear();
        assert!(!keys.holds(127));
    }
}
