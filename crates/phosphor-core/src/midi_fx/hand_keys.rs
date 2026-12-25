//! What a left-hand device's panel draws on its keyboard: the keys that
//! named the chord, the keys down now, and the pitches the right hand is
//! fitted to — and, on the Tonnetz, the keys that strike the chord again —
//! four sets of keys, handed from the audio thread to the screen without a
//! lock.
//!
//! The chord itself travels in its own word ([`super::Heard::to_bits`]);
//! these are only the keys around it, so the panel can show where the chord
//! sits and what the right hand turned into.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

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
    /// The keys that would strike the chord in force again rather than
    /// move it — the Tonnetz's last move, with repeat on stay.
    pub again: u128,
}

impl HandKeys {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        (self.chord | self.pressed | self.fitted | self.again) == 0
    }
}

/// [`HandKeys`] shared between the engine and the screen: written once a
/// block, read once a frame.
///
/// Eight relaxed words rather than a lock. A frame that reads between two of
/// the engine's stores can mix two blocks' keys for one frame; the next
/// frame is whole again, and nothing but the drawing reads these.
///
/// The rack slot whose keys they are travels with them, so a panel draws
/// only its own device's keys — a track holding a chordulator and a
/// Tonnetz shows each its own.
#[derive(Debug, Default)]
pub struct HandKeysCell {
    words: [AtomicU64; 8],
    slot: AtomicU8,
}

impl HandKeysCell {
    /// Nine stores: the keys, and the slot they came from. Real-time.
    pub fn store(&self, keys: HandKeys, slot: usize) {
        for (i, set) in [keys.chord, keys.pressed, keys.fitted, keys.again].into_iter().enumerate() {
            self.words[i * 2].store(set as u64, Ordering::Relaxed);
            self.words[i * 2 + 1].store((set >> 64) as u64, Ordering::Relaxed);
        }
        self.slot.store(u8::try_from(slot).unwrap_or(u8::MAX), Ordering::Relaxed);
    }

    /// The keys, if they are slot `slot`'s; none otherwise.
    #[must_use]
    pub fn load(&self, slot: usize) -> HandKeys {
        if usize::from(self.slot.load(Ordering::Relaxed)) != slot {
            return HandKeys::default();
        }
        let set = |i: usize| {
            u128::from(self.words[i * 2].load(Ordering::Relaxed))
                | u128::from(self.words[i * 2 + 1].load(Ordering::Relaxed)) << 64
        };
        HandKeys { chord: set(0), pressed: set(1), fitted: set(2), again: set(3) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key, from the bottom of MIDI to the top, comes back where it
    /// went in, in each of the four sets.
    #[test]
    fn keys_round_trip_through_the_cell() {
        let cell = HandKeysCell::default();
        let keys =
            HandKeys { chord: 1 | 1 << 63, pressed: 1 << 64 | 1 << 127, fitted: 1 << 60 | 1 << 72, again: 1 << 67 | 1 << 79 };
        cell.store(keys, 2);
        assert_eq!(cell.load(2), keys);
        assert!(cell.load(1).is_empty(), "another slot's panel drew these keys");
        cell.store(HandKeys::default(), 2);
        assert!(cell.load(2).is_empty());
    }
}
