//! What a left-hand device's panel draws on its keyboard: the keys that
//! named the chord, the keys down now, and the pitches the right hand is
//! fitted to — three sets of keys, handed from the audio thread to the
//! screen without a lock.
//!
//! The chord itself travels in its own word ([`super::Heard::to_bits`]);
//! these are only the keys around it, so the panel can show where the chord
//! sits and what the right hand turned into.

use std::sync::atomic::{AtomicU64, Ordering};

/// The keys, one bit per MIDI note, bit 0 = note 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HandKeys {
    /// The left-hand keys that named the chord in force — still set after
    /// the hand lets go while hold keeps the chord.
    pub chord: u128,
    /// Every key down now, either hand.
    pub pressed: u128,
    /// The pitches the right hand's keys are sounding, after fitting.
    pub fitted: u128,
}

impl HandKeys {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        (self.chord | self.pressed | self.fitted) == 0
    }
}

/// [`HandKeys`] shared between the engine and the screen: written once a
/// block, read once a frame.
///
/// Six relaxed words rather than a lock. A frame that reads between two of
/// the engine's stores can mix two blocks' keys for one frame; the next
/// frame is whole again, and nothing but the drawing reads these.
#[derive(Debug, Default)]
pub struct HandKeysCell {
    words: [AtomicU64; 6],
}

impl HandKeysCell {
    /// Six stores. Real-time.
    pub fn store(&self, keys: HandKeys) {
        for (i, set) in [keys.chord, keys.pressed, keys.fitted].into_iter().enumerate() {
            self.words[i * 2].store(set as u64, Ordering::Relaxed);
            self.words[i * 2 + 1].store((set >> 64) as u64, Ordering::Relaxed);
        }
    }

    #[must_use]
    pub fn load(&self) -> HandKeys {
        let set = |i: usize| {
            u128::from(self.words[i * 2].load(Ordering::Relaxed))
                | u128::from(self.words[i * 2 + 1].load(Ordering::Relaxed)) << 64
        };
        HandKeys { chord: set(0), pressed: set(1), fitted: set(2) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key, from the bottom of MIDI to the top, comes back where it
    /// went in, in each of the three sets.
    #[test]
    fn keys_round_trip_through_the_cell() {
        let cell = HandKeysCell::default();
        let keys = HandKeys { chord: 1 | 1 << 63, pressed: 1 << 64 | 1 << 127, fitted: 1 << 60 | 1 << 72 };
        cell.store(keys);
        assert_eq!(cell.load(), keys);
        cell.store(HandKeys::default());
        assert!(cell.load().is_empty());
    }
}
