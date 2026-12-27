//! The keys the player is holding down right now, from the MIDI keyboard or
//! the computer keyboard — for the piano roll's keys to light under the
//! fingers. A bit a note, so a key is set, cleared and asked about in one
//! step, every frame, with nothing allocated.

/// The notes held, one bit each, and when the last of them came up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LiveKeys(u128, Option<std::time::Instant>);

impl LiveKeys {
    /// A key went down (`on`) or came up.
    pub fn set(&mut self, note: u8, on: bool) {
        let bit = 1u128 << (note & 0x7F);
        if on {
            self.0 |= bit;
        } else if self.0 & bit != 0 {
            self.0 &= !bit;
            if self.0 == 0 {
                self.1 = Some(std::time::Instant::now());
            }
        }
    }

    /// Whether keys are held now, or the last came up within `linger` —
    /// for a view that stays up through the gaps of a phrase played into
    /// the keys rather than flicking away at each one.
    #[must_use]
    pub fn recently_held(self, linger: std::time::Duration) -> bool {
        self.0 != 0 || self.1.is_some_and(|up| up.elapsed() < linger)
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
    /// Nothing lingers after it: the player did not lift the keys.
    pub fn clear(&mut self) {
        *self = Self::default();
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

    /// The last key up lingers for a moment; a clear does not linger.
    #[test]
    fn the_last_key_up_lingers_and_a_clear_does_not() {
        let long = std::time::Duration::from_secs(60);
        let mut keys = LiveKeys::default();
        assert!(!keys.recently_held(long));
        keys.set(60, true);
        keys.set(60, false);
        assert!(keys.recently_held(long));
        assert!(!keys.recently_held(std::time::Duration::ZERO));
        keys.set(62, true);
        keys.clear();
        assert!(!keys.recently_held(long));
    }
}
