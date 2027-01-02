//! Notes into an effect: the MIDI an insert plays to, for one that follows
//! played notes — Tune snapping a voice to a melody held on another track
//! or on the keyboard.
//!
//! An effect says where it wants notes from ([`NotesFrom`]); the mixer
//! copies that track's events for the block — the very events its
//! instrument is handed, after its MIDI effects — into the slot's own
//! buffer, sized off the audio thread, before any strip runs. The strips
//! run side by side, each holding its own track, so a slot cannot read
//! another track's list while they do; a copy a block is a few dozen
//! events at most, bounded by the buffer.

use phosphor_plugin::MidiEvent;

/// Where an effect takes its notes from, this block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotesFrom {
    /// Nowhere: it follows no notes now.
    Off,
    /// Its own track's: the notes its instrument would play, and the keys
    /// played live while the track is the one the keyboard reaches.
    Own,
    /// The track its slot's key names ([`super::SlotKey`]).
    Key,
}

/// The notes an effect hears over the block it is handed: each event's
/// `sample_offset` counts from the start of the mixer's block, and `from`
/// is where in that block this call starts — a chain run a step at a time
/// hands each step the same list with its own `from`.
#[derive(Debug, Clone, Copy)]
pub struct NoteEvents<'a> {
    pub events: &'a [MidiEvent],
    pub from: u32,
}

/// No notes.
pub const NO_NOTES: NoteEvents<'static> = NoteEvents { events: &[], from: 0 };

impl<'a> NoteEvents<'a> {
    /// The events within this call's `frames`, each with its frame from the
    /// call's start, in the order they came.
    pub fn within(&self, frames: usize) -> impl Iterator<Item = (usize, MidiEvent)> + 'a {
        let (from, to) = (self.from, self.from.saturating_add(frames as u32));
        self.events.iter().filter(move |e| (from..to).contains(&e.sample_offset)).map(move |e| ((e.sample_offset - from) as usize, *e))
    }

    /// The same list, `frames` further into the block.
    #[must_use]
    pub fn ahead(self, frames: usize) -> Self {
        Self { from: self.from.saturating_add(frames as u32), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: u32, note: u8) -> MidiEvent {
        MidiEvent { sample_offset: offset, status: 0x90, data1: note, data2: 100 }
    }

    #[test]
    fn a_step_hears_its_own_events_from_its_own_start() {
        let events = [at(0, 60), at(100, 62), at(300, 64)];
        let notes = NoteEvents { events: &events, from: 0 };
        let first: Vec<_> = notes.within(200).map(|(f, e)| (f, e.data1)).collect();
        assert_eq!(first, vec![(0, 60), (100, 62)]);
        let second: Vec<_> = notes.ahead(200).within(200).map(|(f, e)| (f, e.data1)).collect();
        assert_eq!(second, vec![(100, 64)], "the step from frame 200 hears the note at 300 100 frames in");
        assert_eq!(NO_NOTES.within(512).count(), 0);
    }
}
