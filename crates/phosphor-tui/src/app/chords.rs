//! App methods: the chord track — the one door every change to it goes
//! through on its way to the engine — and each track's chord follow.
//!
//! The chords and their names are `phosphor_app::chords`'; this file is
//! the glue: undo capture, sending the engine its form, the flashes.

use super::*;
use phosphor_core::midi_fx::Follow;

impl App {
    /// Hand the chord track to the engine. Every change to it comes through
    /// here — an edit, an undo, a session load — so the engine, the ghost
    /// notes and a print can never be reading different chords.
    pub(crate) fn push_chord_map(&mut self) {
        let map = Arc::new(self.nav.chords.to_engine());
        // Kept until the engine has let go of them — see `chord_maps_sent`.
        self.chord_maps_sent.retain(|sent| Arc::strong_count(sent) > 1);
        self.chord_maps_sent.push(Arc::clone(&map));
        self.chord_map = Arc::clone(&map);
        self.nav.ghost_dirty = true;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetChordMap(map));
    }

    /// Set a track's follow mode on both sides, with no undo step: the
    /// half undo applies a captured mode through.
    pub(crate) fn write_follow(&mut self, track_idx: usize, follow: Follow) {
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return };
        track.follow = follow;
        track.sync_to_audio();
        self.nav.ghost_dirty = true;
    }

    /// The follow a print and the ghost notes apply on `track`: its own
    /// mode, when there are chords to follow.
    pub(crate) fn print_follow(&self, track: &crate::state::TrackState) -> Follow {
        if self.chord_map.is_empty() {
            Follow::Off
        } else {
            track.engine_follow()
        }
    }

    /// Enter on a track's follow cell: the next mode, off → scale → chords
    /// → voicing → off, as one undo step. Refused in words on a track whose
    /// notes are not pitches.
    pub(crate) fn cycle_follow(&mut self) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        if let Some(why) = track.follow_refusal() {
            return self.flash(why);
        }
        let next = Follow::ALL[(Follow::ALL.iter().position(|&f| f == track.follow).unwrap_or(0) + 1) % Follow::ALL.len()];
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMidiFx { track_idx: index });
        self.write_follow(index, next);
        self.nav.commit_undo(before, "chord follow");
        let words = match next {
            Follow::Off => "follow off \u{00b7} plays what was played".to_string(),
            mode if self.nav.chords.is_empty() => {
                format!("follows {} \u{00b7} no chords yet \u{00b7} space t, j to the chords row, a adds one", mode.label())
            }
            Follow::Scale => "follows the chord track's scales \u{00b7} enter for chords".to_string(),
            Follow::Chords => "follows the chord tones \u{00b7} enter for voicing".to_string(),
            Follow::Voicing => "re-voices chords onto the chord track \u{00b7} enter for off".to_string(),
        };
        self.flash(words);
    }
}
