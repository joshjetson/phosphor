//! The clip notes a track has sounding, so none is left hanging.
//!
//! A clip's note ends with its note-off, a few ticks on. An edit made while
//! the song plays — a clip shrunk or trimmed, a note moved or deleted, a
//! clip cut by the razor — can take that off away, or move it behind the
//! playhead, where it is never played: the instrument would hold the note
//! until the song stops. So each track keeps a book of the clip notes it
//! has struck and not yet ended — a bit per pitch per channel, fixed in
//! size, no allocation — and after any edit to its clips, the next block
//! ends every note whose off is no longer coming. A stop, a jump and the
//! loop's wrap end them all: nothing still sounding belongs to where the
//! song now is.
//!
//! The offs go in at the head of the block, ahead of the chord follow and
//! the MIDI effects, so a chord device or an arpeggiator lets go too.

use phosphor_plugin::MidiEvent;

use crate::clip::MidiClip;

/// The book of sounding clip notes, and whether the clips changed since
/// the last block.
#[derive(Debug, Default)]
pub(crate) struct Sounding {
    keys: [u128; 16],
    /// Set by every command that changes the track's clips.
    pub(crate) edited: bool,
}

impl Sounding {
    /// A clip event that went to the instrument: a strike enters the book,
    /// an off leaves it.
    pub(crate) fn note(&mut self, status: u8, key: u8, velocity: u8) {
        let (channel, bit) = (usize::from(status & 0x0F), 1u128 << (key & 0x7F));
        match status & 0xF0 {
            0x90 if velocity > 0 => self.keys[channel] |= bit,
            0x80 | 0x90 => self.keys[channel] &= !bit,
            _ => {}
        }
    }

    /// End every sounding note: a stop, a jump, the loop's wrap.
    pub(crate) fn release_all(&mut self, out: &mut Vec<MidiEvent>) {
        self.release_all_at(0, out);
    }

    /// End every sounding note `offset` frames into the block: a
    /// playground player letting its clip go on the frame it stops.
    pub(crate) fn release_all_at(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        self.release(offset, out, |_, _| true);
    }

    /// After an edit: end every sounding note that no clip, from `from` on,
    /// ends before striking it again. A walk of the clips' events for each
    /// sounding note — only on the block after an edit, never otherwise.
    pub(crate) fn release_orphans(&mut self, clips: &[MidiClip], from: i64, out: &mut Vec<MidiEvent>) {
        self.release(0, out, |channel, key| !ended_ahead(clips, from, channel, key));
    }

    /// Push an off at `offset` for each sounding note `orphan` picks, and
    /// forget it. Never past the list's room: the list is the track's own,
    /// sized off the audio thread.
    fn release(&mut self, offset: u32, out: &mut Vec<MidiEvent>, mut orphan: impl FnMut(u8, u8) -> bool) {
        for (channel, keys) in self.keys.iter_mut().enumerate() {
            let mut left = *keys;
            while left != 0 {
                let key = left.trailing_zeros() as u8;
                left &= left - 1;
                if out.len() < out.capacity() && orphan(channel as u8, key) {
                    out.push(MidiEvent { sample_offset: offset, status: 0x80 | channel as u8, data1: key, data2: 0 });
                    *keys &= !(1u128 << key);
                }
            }
        }
    }
}

/// Whether the first thing the clips do to `key` on `channel` from song
/// tick `from` on is to end it — an off, before any new strike. Offs sort
/// ahead of strikes on one tick, as the clips play them.
fn ended_ahead(clips: &[MidiClip], from: i64, channel: u8, key: u8) -> bool {
    let mut first: Option<(i64, bool)> = None;
    for clip in clips {
        // A clip's events are in play order, so its first strike or release
        // of the key is the one that counts: a search to `from`, then a
        // walk only as far as that event — not to the clip's end.
        let found = clip.events_between(from, i64::MAX).find(|(_, e)| {
            e.status & 0x0F == channel && e.data1 == key && matches!(e.status & 0xF0, 0x80 | 0x90)
        });
        if let Some((tick, e)) = found {
            let off = e.status & 0xF0 == 0x80 || e.data2 == 0;
            if first.is_none_or(|(t, was_off)| tick < t || (tick == t && off && !was_off)) {
                first = Some((tick, off));
            }
        }
    }
    first.is_some_and(|(_, off)| off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipEvent;

    #[test]
    fn an_edit_ends_a_note_whose_off_has_gone_and_keeps_one_still_coming() {
        let mut book = Sounding::default();
        book.note(0x90, 60, 100);
        book.note(0x90, 64, 100);
        let clips = vec![MidiClip::new(0, 1000, vec![ClipEvent::note_off(800, 64)])];
        let mut out = Vec::with_capacity(8);
        book.release_orphans(&clips, 500, &mut out);
        assert_eq!(out.iter().map(|e| (e.status, e.data1)).collect::<Vec<_>>(), vec![(0x80, 60)]);
        out.clear();
        book.release_all(&mut out);
        assert_eq!(out.iter().map(|e| e.data1).collect::<Vec<_>>(), vec![64]);
        out.clear();
        book.release_all(&mut out);
        assert!(out.is_empty(), "a released note stayed in the book");
    }

    /// A strike of the same key ahead is not the sounding note's end, and
    /// an off on another channel is not either.
    #[test]
    fn only_an_off_on_the_same_key_and_channel_ends_a_note() {
        let clips = vec![MidiClip::new(0, 1000, vec![ClipEvent::note_on(600, 60, 90, 100), ClipEvent::note_off(900, 60)])];
        let mut book = Sounding::default();
        book.note(0x90, 60, 100);
        let mut out = Vec::with_capacity(8);
        book.release_orphans(&clips, 500, &mut out);
        assert_eq!(out.len(), 1, "a strike ahead was taken for the note's end");
        out.clear();
        book.note(0x91, 60, 100);
        book.release_orphans(&clips, 700, &mut out);
        assert_eq!(out.iter().map(|e| e.status).collect::<Vec<_>>(), vec![0x81], "channel 1's off ended channel 2's note");
    }
}
