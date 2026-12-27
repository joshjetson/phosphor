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
        super::hold_until_released(&mut self.chord_maps_sent, &map);
        self.nav.chord_map = Arc::clone(&map);
        self.nav.ghost_dirty = true;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetChordMap(map));
        // A frozen track that follows was rendered through the old chords.
        self.sync_frozen();
    }

    /// Make `track` the song's chord track, as one undo step.
    pub(crate) fn change_chords(&mut self, track: phosphor_app::chords::ChordTrack, label: &'static str) {
        // A held point is put down first, its carry a step of its own.
        self.drop_held_edit();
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
        if self.nav.chord_map.nothing_to_follow() {
            Follow::Off
        } else {
            track.engine_follow()
        }
    }

    /// Enter on a track's follow cell: the next mode, off → scale → chords
    /// → voicing → off, as one undo step. Refused in words on a track whose
    /// notes are not pitches.
    pub(crate) fn cycle_follow(&mut self) {
        self.cycle_follow_by("enter");
    }

    /// [`Self::cycle_follow`], its words naming `key` as the next press:
    /// Enter on the follow cell, `f` on the ruler's chord row.
    pub(crate) fn cycle_follow_by(&mut self, key: &str) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        if let Some(why) = track.follow_refusal() {
            return self.flash(why);
        }
        if track.chordulator_leads() {
            return self.flash("follow off: the chordulator leads \u{00b7} bypass it to follow");
        }
        let next = Follow::ALL[(Follow::ALL.iter().position(|&f| f == track.follow).unwrap_or(0) + 1) % Follow::ALL.len()];
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMidiFx { track_idx: index });
        self.write_follow(index, next);
        self.nav.commit_undo(before, "chord follow");
        // No chords yet, but a key: scale follow already has a scale.
        let key_alone = self.nav.chords.key().filter(|_| self.nav.chords.is_empty());
        let words = match next {
            Follow::Off => "follow off \u{00b7} plays what was played".to_string(),
            Follow::Scale if key_alone.is_some() => {
                format!("follows {} \u{00b7} {key}: chords", key_alone.map(|k| k.name()).unwrap_or_default())
            }
            // From the chord row itself the way to a chord is `a` there.
            mode if self.nav.chords.is_empty() && self.nav.ruler.open => {
                format!("follows {} \u{00b7} no chords yet \u{00b7} a writes one", mode.label())
            }
            mode if self.nav.chords.is_empty() => {
                format!("follows {} \u{00b7} no chords yet \u{00b7} spc+t, j j, a adds one", mode.label())
            }
            Follow::Scale => format!("follows the scales \u{00b7} {key}: chords"),
            Follow::Chords => format!("follows chord tones \u{00b7} {key}: voicing"),
            Follow::Voicing => format!("re-voices onto the chords \u{00b7} {key}: off"),
        };
        self.flash(words);
    }

    // ── The ruler's chord row ──

    /// `f` on the chord row: the track the tracks pane is on steps its
    /// follow, as Enter on its follow cell does — the one key between
    /// writing chords and hearing a part play them. Said with the track's
    /// name, which is not in sight from the ruler — where the line has
    /// room for it; a refusal that fills the line is said without it.
    pub(crate) fn follow_from_ruler(&mut self) {
        self.cycle_follow_by("f");
        let name = self.nav.tracks.get(self.nav.track_cursor).map(|t| phosphor_app::state::elide_right(&t.name, 12));
        if let (Some(name), Some((said, when))) = (name, self.status_message.take()) {
            self.status_message = Some((ruler::fitting(vec![format!("{name}: {said}"), said]), when));
        }
    }

    /// The name typed into the field `a` opened on the chord row.
    pub(crate) fn chord_typed(&mut self, text: &str) {
        match phosphor_app::chords::parse(text) {
            Ok(chord) => self.put_chord_here(chord),
            Err(why) => self.flash(format!("{why} \u{00b7} a to try again")),
        }
    }

    /// `chord` at the ruler's cursor, as one undo step, said by name.
    fn put_chord_here(&mut self, chord: Option<phosphor_app::chords::Chord>) {
        let at = self.nav.ruler.cursor;
        let track = ruler::set_chord(&self.nav.chords, at, chord);
        self.change_chords(track, "chord on the ruler");
        let point = phosphor_app::chords::ChordPoint { tick: at, chord };
        self.flash(ruler::chord_words(&self.nav.tempo, &point));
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

    /// Whether a MIDI keyboard is plugged in and open to play into.
    fn midi_keyboard_connected(&self) -> bool {
        #[cfg(test)]
        if self.midi_keyboard_stand_in {
            return true;
        }
        self.midi_inputs.as_ref().is_some_and(crate::midi_in::MidiInputs::any)
    }

    /// `r` on the chord row: listen to the keyboard for a chord.
    pub(crate) fn start_chord_learn(&mut self) {
        // Listening with nothing to listen to would wait forever.
        if !self.midi_keyboard_connected() {
            return self.flash("no MIDI keyboard connected \u{00b7} a types a chord");
        }
        self.nav.ruler.learn = Some(ruler::ChordLearn::default());
        self.flash("play a chord \u{00b7} enter puts it here");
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
            Some(name) => format!("hearing {name} \u{00b7} enter puts it at {at}"),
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
                        self.put_chord_here(Some(chord));
                    }
                    None => self.flash("can't name that \u{00b7} try 3 or more notes \u{00b7} esc cancels"),
                }
            }
            _ => self.flash("listening \u{00b7} play a chord, then enter"),
        }
    }

    /// `P` on the chord row: pick a saved progression to stamp at the
    /// cursor — the chord device's factory bank, then the player's own.
    pub(crate) fn start_stamp(&mut self) {
        let library = phosphor_app::progressions::load_library();
        // The key starts on the chord under the cursor's root: stamping a
        // turnaround into a song already in Bb lands it in Bb.
        let tonic = self.nav.chords.chord_at(self.nav.ruler.cursor).map_or(0, |c| c.root);
        match ruler::StampPick::new(ruler::stampable(&library), tonic) {
            Some(pick) => {
                self.nav.ruler.stamp = Some(pick);
                self.say_stamp_pick();
            }
            None => self.flash("no progressions saved"),
        }
    }

    /// The progression on offer, in its key, cut to the status line.
    fn say_stamp_pick(&mut self) {
        let Some(pick) = self.nav.ruler.stamp.as_ref() else { return };
        let words = phosphor_app::state::elide_right(&format!("progression {}", pick.words()), MESSAGE_COLS);
        self.flash(words);
    }

    /// Keys while picking a progression: j/k walk the list, Enter stamps it
    /// a bar a chord from the cursor as one undo step, Esc puts it away.
    pub(crate) fn handle_stamp_key(&mut self, key: crossterm::event::KeyEvent) {
        let Some(pick) = self.nav.ruler.stamp.as_mut() else { return };
        match key.code {
            KeyCode::Esc => {
                self.nav.ruler.stamp = None;
                self.flash("progression put away");
            }
            KeyCode::Char('j') | KeyCode::Down | KeyCode::Char('k') | KeyCode::Up => {
                pick.step(matches!(key.code, KeyCode::Char('j') | KeyCode::Down));
                self.say_stamp_pick();
            }
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('l') | KeyCode::Right => {
                pick.step_key(matches!(key.code, KeyCode::Char('l') | KeyCode::Right));
                self.say_stamp_pick();
            }
            KeyCode::Enter => {
                let (name, chords) = (pick.current().name.clone(), pick.chords());
                self.nav.ruler.stamp = None;
                let at = self.nav.ruler.cursor;
                let (track, end, replaced) = ruler::stamp(&self.nav.chords, &self.nav.tempo, &chords, at);
                self.change_chords(track, "add a progression");
                let bars = arrange_bars(&self.nav.tempo, at, end);
                let replaced = match replaced {
                    0 => String::new(),
                    n => format!(" \u{00b7} {n} replaced"),
                };
                let words = format!("{name} put in \u{00b7} {bars}{replaced}");
                self.flash(phosphor_app::state::elide_right(&words, MESSAGE_COLS));
            }
            _ => self.flash("picking \u{00b7} j/k which \u{00b7} h/l key \u{00b7} enter \u{00b7} esc"),
        }
    }
}

/// The widest a status message may be: the smallest terminal's width.
const MESSAGE_COLS: usize = 60;

/// "bars 3-5", "bar 3".
fn arrange_bars(map: &phosphor_core::tempo_map::TempoMap, start: i64, end: i64) -> String {
    let (first, last) = (map.bar_at(start) + 1, map.bar_at(end - 1) + 1);
    if first == last {
        format!("bar {first}")
    } else {
        format!("bars {first}-{last}")
    }
}
