//! A book of sounding notes: one bit per key per channel.
//!
//! Whatever has to end every note it started — a track's clip notes when
//! the song stops, a MIDI output port when its synth is unplugged — keeps
//! one of these. It is fixed in size and allocates nothing, so the audio
//! thread can keep one per track, and finding what is still down is a walk
//! of sixteen words rather than of a list of events.

/// The notes down on each of the sixteen channels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoteBook {
    keys: [u128; 16],
}

impl NoteBook {
    /// One message, as it was sent or played: a strike enters the book,
    /// an off — or a strike at velocity 0 — leaves it. Anything else is
    /// not a note and leaves the book as it was.
    pub fn note(&mut self, status: u8, key: u8, velocity: u8) {
        let (channel, bit) = (usize::from(status & 0x0F), 1u128 << (key & 0x7F));
        match status & 0xF0 {
            0x90 if velocity > 0 => self.keys[channel] |= bit,
            0x80 | 0x90 => self.keys[channel] &= !bit,
            _ => {}
        }
    }

    /// Whether no note is down anywhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.iter().all(|&k| k == 0)
    }

    /// Whether `key` is down on `channel`.
    #[must_use]
    pub fn is_down(&self, channel: u8, key: u8) -> bool {
        self.keys[usize::from(channel & 0x0F)] & (1u128 << (key & 0x7F)) != 0
    }

    /// Hand every note down to `end`, channel by channel and key by key,
    /// and forget each one it answers `true` for. A note `end` declines —
    /// a list with no room left for its off — stays down, to be ended
    /// next time.
    pub fn release(&mut self, mut end: impl FnMut(u8, u8) -> bool) {
        for (channel, keys) in self.keys.iter_mut().enumerate() {
            let mut left = *keys;
            while left != 0 {
                let key = left.trailing_zeros() as u8;
                left &= left - 1;
                if end(channel as u8, key) {
                    *keys &= !(1u128 << key);
                }
            }
        }
    }

    /// [`Self::release`] for one channel only.
    pub fn release_channel(&mut self, channel: u8, mut end: impl FnMut(u8, u8) -> bool) {
        self.release(|c, key| c == channel & 0x0F && end(c, key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strikes_enter_and_offs_leave() {
        let mut book = NoteBook::default();
        book.note(0x90, 60, 100);
        book.note(0x93, 127, 1);
        assert!(book.is_down(0, 60) && book.is_down(3, 127));
        book.note(0x90, 60, 0);
        book.note(0x83, 127, 64);
        assert!(book.is_empty());
        // A controller is not a note.
        book.note(0xB0, 64, 127);
        assert!(book.is_empty());
    }

    #[test]
    fn a_declined_note_stays_down() {
        let mut book = NoteBook::default();
        for key in [36, 40, 43] {
            book.note(0x91, key, 90);
        }
        let mut ended = Vec::new();
        book.release(|channel, key| {
            if key == 43 {
                return false;
            }
            ended.push((channel, key));
            true
        });
        assert_eq!(ended, vec![(1, 36), (1, 40)]);
        assert!(book.is_down(1, 43) && !book.is_down(1, 36));
    }

    #[test]
    fn one_channel_is_released_alone() {
        let mut book = NoteBook::default();
        book.note(0x90, 60, 100);
        book.note(0x95, 60, 100);
        let mut ended = Vec::new();
        book.release_channel(5, |c, k| {
            ended.push((c, k));
            true
        });
        assert_eq!(ended, vec![(5, 60)]);
        assert!(book.is_down(0, 60));
    }
}
