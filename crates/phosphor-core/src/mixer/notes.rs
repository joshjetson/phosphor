//! The notes an insert plays to, handed out once a block (see
//! [`crate::fx::NotesFrom`]).
//!
//! After every track's events are gathered — clips, patterns, the live
//! keys, the MIDI effects — and before any strip runs, each slot that asks
//! for notes is given a copy of its source's list in its own buffer. A
//! source is the slot's own track or the track its key names, found by
//! identity every block like a sidechain key, so a deleted track gives
//! nothing rather than whatever now sits where it was. Notes are song
//! time, not sound: a source track's own latency moves nothing.

use super::*;
use crate::fx::NotesFrom;

impl Mixer {
    /// Every slot that plays to notes, its notes for this block. A walk of
    /// at most six slots a track, a list search only for a slot keyed to
    /// another track, and a copy bounded by the buffers' room.
    pub(super) fn hand_out_notes(tracks: &mut [AudioTrack], scratch: &mut Vec<MidiEvent>) {
        for index in 0..tracks.len() {
            // Per slot: `None` for one that never plays to notes, else
            // where its notes come from this block, if anywhere.
            let mut from: [Option<Option<usize>>; MAX_FX_SLOTS] = [None; MAX_FX_SLOTS];
            for (at, slot) in tracks[index].chain.slots().enumerate() {
                from[at] = slot.effect().notes_from().map(|choice| match choice {
                    NotesFrom::Off => None,
                    NotesFrom::Own => Some(index),
                    NotesFrom::Key => {
                        slot.key().source().and_then(|id| tracks.iter().position(|t| t.id == id && t.kind != TrackKind::Group))
                    }
                });
            }
            for (at, source) in from.into_iter().enumerate() {
                let Some(source) = source else { continue };
                scratch.clear();
                if let Some(source) = source {
                    let events = &tracks[source].plugin_events;
                    let room = scratch.capacity();
                    scratch.extend_from_slice(&events[..events.len().min(room)]);
                }
                let Some(slot) = tracks[index].chain.slots_mut().nth(at) else { continue };
                slot.key.notes.clear();
                let room = slot.key.notes.capacity();
                slot.key.notes.extend_from_slice(&scratch[..scratch.len().min(room)]);
            }
        }
    }

    /// Whether `track` plays to its own keys in some slot: an audio track
    /// then takes the live keys as an instrument's track does, for its
    /// inserts alone.
    pub(super) fn plays_to_own_keys(track: &AudioTrack) -> bool {
        track.chain.slots().any(|slot| slot.effect().notes_from() == Some(NotesFrom::Own))
    }
}
