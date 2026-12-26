//! Which voice is playing each key: the table a polyphonic instrument keeps
//! so that a key's own pressure (MIDI `0xAn`) reaches the one voice it
//! presses in a single step, on the audio thread, with no search.
//!
//! Two arrays that answer each other — key to voice and voice to key — so
//! every change is constant time too: a voice given a new key gives up its
//! old one, and a key struck again on another voice leaves the first. A
//! voice keeps its key through its release, so pressure still reaches a
//! note that is dying away, until the voice is freed or given another.
//!
//! Instruments with no per-key destination have no use for it; the ones
//! whose real hardware pressed each voice on its own build it into their
//! voice assignment.

/// No voice, or no key.
const NONE: u8 = u8::MAX;

/// Key to voice and back, for an instrument of `N` voices (`N` below 255).
#[derive(Debug, Clone)]
pub struct NoteVoices<const N: usize> {
    voice_of: [u8; 128],
    key_of: [u8; N],
}

impl<const N: usize> Default for NoteVoices<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> NoteVoices<N> {
    /// No key on any voice.
    #[must_use]
    pub const fn new() -> Self {
        assert!(N < NONE as usize, "a voice number has to fit beside the empty mark");
        Self { voice_of: [NONE; 128], key_of: [NONE; N] }
    }

    /// The voice playing `key`, if one is.
    #[must_use]
    pub fn voice(&self, key: u8) -> Option<usize> {
        let voice = self.voice_of[usize::from(key & 0x7F)];
        (voice != NONE).then_some(usize::from(voice))
    }

    /// The key `voice` is playing, if any.
    #[must_use]
    pub fn key(&self, voice: usize) -> Option<u8> {
        self.key_of.get(voice).copied().filter(|&k| k != NONE)
    }

    /// `voice` now plays `key`: whatever key it played before, and whatever
    /// voice played `key` before, are let go of first.
    pub fn assign(&mut self, key: u8, voice: usize) {
        let key = key & 0x7F;
        if voice >= N {
            return;
        }
        self.free(voice);
        if let Some(old) = self.voice(key) {
            self.key_of[old] = NONE;
        }
        self.voice_of[usize::from(key)] = voice as u8;
        self.key_of[voice] = key;
    }

    /// `voice` plays nothing now: it fell silent, or is about to be given
    /// another key.
    pub fn free(&mut self, voice: usize) {
        let Some(key) = self.key(voice) else { return };
        self.key_of[voice] = NONE;
        self.voice_of[usize::from(key)] = NONE;
    }

    /// Every voice freed — a panic, a reset.
    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_finds_its_voice_and_a_steal_moves_it() {
        let mut table = NoteVoices::<8>::new();
        table.assign(60, 0);
        table.assign(67, 1);
        assert_eq!(table.voice(60), Some(0));
        assert_eq!(table.voice(67), Some(1));
        // Voice 0 stolen for E4: C4 has no voice now.
        table.assign(64, 0);
        assert_eq!(table.voice(60), None);
        assert_eq!(table.voice(64), Some(0));
        // G4 struck again on voice 2: voice 1 lets go of it.
        table.assign(67, 2);
        assert_eq!(table.key(1), None);
        assert_eq!(table.voice(67), Some(2));
        table.free(2);
        assert_eq!(table.voice(67), None);
        table.clear();
        assert_eq!(table.voice(64), None);
    }

    /// The two arrays agree with each other and with a plain model through
    /// ten thousand random strikes, steals and frees.
    #[test]
    fn the_table_stays_consistent_through_random_play() {
        let mut table = NoteVoices::<8>::new();
        let mut model: [Option<u8>; 8] = [None; 8];
        let mut seed: u32 = 0x1234_5678;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        };
        for _ in 0..10_000 {
            let voice = (next() % 8) as usize;
            if next() % 4 == 0 {
                table.free(voice);
                model[voice] = None;
            } else {
                let key = (next() % 128) as u8;
                table.assign(key, voice);
                for slot in &mut model {
                    if *slot == Some(key) {
                        *slot = None;
                    }
                }
                model[voice] = Some(key);
            }
            for (v, &want) in model.iter().enumerate() {
                assert_eq!(table.key(v), want);
                if let Some(key) = want {
                    assert_eq!(table.voice(key), Some(v));
                }
            }
            let mapped = (0..128u8).filter(|&k| table.voice(k).is_some()).count();
            assert_eq!(mapped, model.iter().flatten().count(), "a key points at a voice that left it");
        }
    }
}
