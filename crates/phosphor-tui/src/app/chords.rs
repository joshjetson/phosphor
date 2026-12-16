//! App methods: the chord track — the one door every change to it goes
//! through on its way to the engine — and each track's chord follow.
//!
//! The chords and their names are `phosphor_app::chords`'; this file is
//! the glue: undo capture, sending the engine its form, the flashes.

use super::*;
use crate::state::ruler;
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
        self.nav.chord_map = Arc::clone(&map);
        self.nav.ghost_dirty = true;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetChordMap(map));
        // A frozen track that follows was rendered through the old chords.
        self.sync_frozen();
    }

    /// Make `track` the song's chord track, as one undo step.
    pub(crate) fn change_chords(&mut self, track: phosphor_app::chords::ChordTrack, label: &'static str) {
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::Chords);
        self.nav.chords = track;
        self.push_chord_map();
        self.nav.commit_undo(before, label);
    }

    /// Undo's door: make the chord track `track`, telling the engine only
    /// when it changed.
    pub(crate) fn apply_chords_slice(&mut self, track: &phosphor_app::chords::ChordTrack) {
        if self.nav.chords != *track {
            self.nav.chords = track.clone();
            self.push_chord_map();
        }
    }

    /// After an edit made on the navigation state directly — a section
    /// cut or paste — tell the engine if the chords moved from `before`.
    pub(crate) fn resync_chords(&mut self, before: &phosphor_app::chords::ChordTrack) {
        if self.nav.chords != *before {
            self.push_chord_map();
        }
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
        if self.nav.chord_map.is_empty() {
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

    // ── The ruler's chord row ──

    /// The name typed into the field `a` opened on the chord row.
    pub(crate) fn chord_typed(&mut self, text: &str) {
        let at = self.nav.ruler.cursor;
        match phosphor_app::chords::parse(text) {
            Ok(chord) => {
                let track = ruler::set_chord(&self.nav.chords, at, chord);
                self.change_chords(track, "chord on the ruler");
                let point = phosphor_app::chords::ChordPoint { tick: at, chord };
                self.flash(ruler::chord_words(&self.nav.tempo, &point));
            }
            Err(why) => self.flash(format!("{why} \u{00b7} a to try again")),
        }
    }

    /// The answer to `d`'s question was yes, on the chord row.
    pub(crate) fn delete_chord_here(&mut self) {
        let at = self.nav.ruler.cursor;
        match ruler::delete_chord(&self.nav.chords, at) {
            Ok(track) => {
                let words = format!("chord at {} deleted \u{00b7} u brings it back", ruler::at_words(&self.nav.tempo, at));
                self.change_chords(track, "delete on the ruler");
                self.flash(words);
            }
            Err(why) => self.flash(why),
        }
    }

    /// H/L with a chord held: its end a step back or on. A chord lasts
    /// until the next, so this moves the next one's start; the last chord
    /// gets a "no chord" to end on. Part of the hold's one undo step.
    pub(crate) fn step_chord_end(&mut self, later: bool) {
        let at = self.nav.ruler.cursor;
        let map = Arc::clone(&self.nav.tempo);
        let end = match ruler::chord_end(&self.nav.chords, at) {
            Some(end) => self.nav.ruler.next_end(&map, end, later),
            // The last chord runs to the end of the song: its first end is
            // one step after it starts, whichever way the key points.
            None => self.nav.ruler.next_end(&map, at, true),
        };
        match ruler::set_chord_end(&self.nav.chords, &map, at, end) {
            Ok(track) => {
                self.nav.chords = track;
                self.push_chord_map();
                self.flash(format!("ends at {} \u{00b7} H/L again \u{00b7} enter puts it down", ruler::at_words(&map, end)));
            }
            Err(why) => self.flash(why),
        }
    }

    /// `r` on the chord row: listen to the keyboard for a chord.
    pub(crate) fn start_chord_learn(&mut self) {
        self.nav.ruler.learn = Some(ruler::ChordLearn::default());
        self.flash("play a chord on the keyboard \u{00b7} enter puts it here \u{00b7} esc cancels");
    }

    /// A key from the keyboard while the chord row is listening. The note
    /// still sounds; the row only hears it too.
    pub(crate) fn chord_learn_note(&mut self, note: u8, down: bool) {
        let Some(learn) = self.nav.ruler.learn.as_mut() else { return };
        if down {
            learn.note_on(note);
        } else {
            learn.note_off(note);
        }
        let heard = learn.chord().map(|c| c.name());
        let at = ruler::at_words(&self.nav.tempo, self.nav.ruler.cursor);
        self.flash(match heard {
            Some(name) => format!("hearing {name} \u{00b7} enter puts it at {at} \u{00b7} esc cancels"),
            None => "not a chord yet \u{00b7} keep playing \u{00b7} esc cancels".to_string(),
        });
    }

    /// Keys while the chord row is listening: Enter takes the chord, Esc
    /// lets it go.
    pub(crate) fn handle_chord_learn_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.nav.ruler.learn = None;
                self.flash("learn cancelled");
            }
            KeyCode::Enter => {
                let Some(learn) = self.nav.ruler.learn.as_ref() else { return };
                if learn.is_empty() {
                    return self.flash("nothing played yet \u{00b7} play a chord, or esc");
                }
                match learn.chord() {
                    Some(chord) => {
                        self.nav.ruler.learn = None;
                        self.chord_typed(&chord.name());
                    }
                    None => self.flash("can't name that chord \u{00b7} try three or more notes \u{00b7} esc cancels"),
                }
            }
            _ => self.flash("listening \u{00b7} play a chord \u{00b7} enter takes it \u{00b7} esc cancels"),
        }
    }

    /// `P` on the chord row: pick a saved progression to stamp at the
    /// cursor — the chord device's factory bank, then the player's own.
    pub(crate) fn start_stamp(&mut self) {
        let library = phosphor_app::progressions::load_library();
        match ruler::StampPick::new(ruler::stampable(&library)) {
            Some(pick) => {
                let words = pick.current().words();
                self.nav.ruler.stamp = Some(pick);
                self.flash(format!("stamp {words} \u{00b7} j/k pick \u{00b7} enter stamps \u{00b7} esc"));
            }
            None => self.flash("no progressions to stamp"),
        }
    }

    /// Keys while picking a progression: j/k walk the list, Enter stamps it
    /// a bar a chord from the cursor as one undo step, Esc puts it away.
    pub(crate) fn handle_stamp_key(&mut self, key: crossterm::event::KeyEvent) {
        let Some(pick) = self.nav.ruler.stamp.as_mut() else { return };
        match key.code {
            KeyCode::Esc => {
                self.nav.ruler.stamp = None;
                self.flash("stamp put away");
            }
            KeyCode::Char('j') | KeyCode::Down | KeyCode::Char('k') | KeyCode::Up => {
                pick.step(matches!(key.code, KeyCode::Char('j') | KeyCode::Down));
                let words = pick.current().words();
                self.flash(format!("stamp {words} \u{00b7} j/k pick \u{00b7} enter stamps \u{00b7} esc"));
            }
            KeyCode::Enter => {
                let chosen = pick.current().clone();
                self.nav.ruler.stamp = None;
                let at = self.nav.ruler.cursor;
                let (track, end, replaced) = ruler::stamp(&self.nav.chords, &self.nav.tempo, &chosen.chords, at);
                self.change_chords(track, "stamp a progression");
                let replaced = match replaced {
                    0 => String::new(),
                    1 => " \u{00b7} replaced 1 chord".to_string(),
                    n => format!(" \u{00b7} replaced {n} chords"),
                };
                let map = &self.nav.tempo;
                let words = format!(
                    "stamped {} \u{00b7} {} to {}{replaced} \u{00b7} u undoes",
                    chosen.name,
                    ruler::at_words(map, at),
                    ruler::at_words(map, end),
                );
                self.flash(words);
            }
            _ => self.flash("picking \u{00b7} j/k pick \u{00b7} enter stamps \u{00b7} esc"),
        }
    }
}
