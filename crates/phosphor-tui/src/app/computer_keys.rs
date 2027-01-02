//! The computer keyboard as a MIDI keyboard (Ctrl+K).
//!
//! There is no note path of its own: a key's note goes through the two
//! doors a controller's does — the engine's ring for the sound, and
//! [`App::handle_tap`] for everything that listens to the keys (recording,
//! step record, Space+K, the sampler's source mode, chord learn). The
//! layout, the octave and velocity and the held-note tracker are
//! [`phosphor_app::computer_keys`]; this is the keys.

use super::*;

use crossterm::event::KeyEvent;
use phosphor_app::computer_keys::{Edge, LAYOUT_PREF, NOTES};
use phosphor_app::midi_learn::NO_PORT;
use phosphor_app::surface::pads::Tap;
use phosphor_midi::note::note_name;
use phosphor_midi::{clock, MidiMessage};

impl App {
    /// The hook at the top of `take_event`: answers whether the event
    /// was the computer keyboard's, and nothing else should see it.
    pub(crate) fn computer_keys_event(&mut self, event: &Event) -> bool {
        let Event::Key(key) = *event else {
            // A key held while the window loses focus never comes up here.
            // The notes end; the mode stays, so the letters stay notes.
            if *event == Event::FocusLost && self.nav.computer_keys.on {
                self.release_computer_keys();
            }
            return false;
        };
        if key.code == KeyCode::Char('k') && key.modifiers.contains(KeyModifiers::CONTROL) {
            // A question, a text field or a list being typed into has the
            // keys, Ctrl+K among them: it moves up there, beside Ctrl+J.
            // Taken here only when it toggles the keyboard.
            if self.nav.keys_spoken_for() {
                return false;
            }
            if key.kind == KeyEventKind::Press {
                if self.nav.computer_keys.on {
                    self.computer_keys_off();
                } else {
                    self.enter_computer_keys();
                }
            }
            return true;
        }
        // Key-ups whatever has the keys: a question opened while a note was
        // held still owes that note its end.
        if key.kind == KeyEventKind::Release && self.nav.computer_keys.on {
            if let KeyCode::Char(c) = key.code {
                let edges = self.nav.computer_keys.release(c);
                self.play_edges(edges);
            }
            return true;
        }
        // A key a click or the deck pressed does its job and the mode
        // stays on, as Ableton's computer keyboard stays on under clicks.
        if !self.nav.computer_keys_play() || self.pressing {
            return false;
        }
        let found = match key.code {
            KeyCode::Char(c) => self.nav.computer_keys.find(c),
            _ => None,
        };
        // A held note key repeats and its note carries on; every other key
        // repeats as presses, as it always has.
        if key.kind == KeyEventKind::Repeat && found.is_some_and(|at| at < NOTES) {
            return true;
        }
        if self.nav.computer_keys.learning.is_some() {
            return self.learn_computer_key(key);
        }
        // Ctrl's keys still save, quit and redo; Space opens the menu over
        // the mode; Tab and ←/→ move about; + and - set the tempo. Each
        // lets go of the notes first. Alt is not let through: Alt+q is a
        // `q` to a pane, and that quits. Cmd is Ctrl's twin for copy, paste
        // and undo, so it passes too.
        let passes = key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
            || matches!(
                key.code,
                KeyCode::Char(' ' | '+' | '-' | '=') | KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right
            );
        if passes {
            self.release_computer_keys();
            return false;
        }
        let keys = &mut self.nav.computer_keys;
        match (key.code, found) {
            (KeyCode::Esc, _) => self.computer_keys_off(),
            // `u` is a note here.
            (KeyCode::Backspace, _) => {
                self.release_computer_keys();
                self.perform_undo();
            }
            // A controller's previous and next track: the keys play it.
            (KeyCode::Up | KeyCode::Down, _) => {
                self.release_computer_keys();
                self.step_selected_track(if key.code == KeyCode::Up { -1 } else { 1 });
            }
            (KeyCode::Char(c), Some(at)) if at < NOTES => {
                let note = keys.base + at as u8;
                self.play_computer_key(c, note);
            }
            (KeyCode::Char(_), Some(at)) if at < NOTES + 2 => {
                keys.shift_octave(at == NOTES + 1);
                let words = format!("octave {}", note_name(keys.base));
                self.flash(words);
            }
            (KeyCode::Char(_), Some(at)) => {
                let velocity = keys.step_velocity(at == NOTES + 3);
                self.flash(format!("velocity {velocity}"));
            }
            (KeyCode::Char(c), None) if c == keys.learn_key => {
                self.release_computer_keys();
                self.nav.computer_keys.learning = Some(String::new());
                self.flash(self.nav.computer_keys.learn_prompt());
            }
            (KeyCode::Char(c), None) if keys.find(c.to_lowercase().next().unwrap_or(c)).is_some() => {
                self.flash("caps lock on? the keys are small letters");
            }
            // Every other key is the mode's too: nothing falls through to
            // a pane, where `q` would quit and `d` delete.
            _ => {}
        }
        true
    }

    /// Switch the mode on, from Ctrl+K or the Space menu's row. Not in the
    /// practice room, which judges the timing and chords of a real one.
    pub(crate) fn enter_computer_keys(&mut self) {
        if self.nav.practice.open {
            return self.flash("fingers needs a MIDI keyboard");
        }
        // A learn waiting for a knob would take the first note as its answer.
        self.cancel_learn();
        self.nav.space_menu.open = false;
        let keys = &mut self.nav.computer_keys;
        // Each time, so switching the input source between is followed.
        if let Some(typed) = crate::typing_layout::ask() {
            keys.follow(&typed);
        }
        keys.on = true;
        keys.releases = crate::console::report_key_releases(true);
        let words = format!(
            "{} \u{00b7} vel {} \u{00b7} {}",
            note_name(keys.base),
            keys.velocity,
            if keys.releases { "chords and holds work" } else { "one note at a time here" },
        );
        self.flash(self.computer_keys_refusal().map_or(words, str::to_string));
    }

    /// Switch it off, letting go of every note it holds. Quiet: the caller
    /// says why, if anyone needs telling.
    pub(crate) fn leave_computer_keys(&mut self) {
        if !self.nav.computer_keys.on {
            return;
        }
        self.release_computer_keys();
        self.nav.computer_keys.on = false;
        self.nav.computer_keys.learning = None;
        crate::console::report_key_releases(false);
    }

    /// Off by the player's hand — Esc, Ctrl+K or the deck's Back — and
    /// said.
    pub(crate) fn computer_keys_off(&mut self) {
        self.leave_computer_keys();
        self.flash("keys off");
    }

    /// Once a pass: the notes whose keys stopped repeating end.
    pub(crate) fn tick_computer_keys(&mut self) {
        let edges = self.nav.computer_keys.tick(clock::now_micros());
        self.play_edges(edges);
    }

    fn release_computer_keys(&mut self) {
        let edges = self.nav.computer_keys.release_all();
        self.play_edges(edges);
    }

    fn play_computer_key(&mut self, key: char, note: u8) {
        self.aim_input_for_recording();
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        let edges = self.nav.computer_keys.press(key, note, clock::now_micros());
        self.play_edges(edges);
    }

    /// Where the playing goes when a take could start: the track Enter
    /// selected, while it can record; only when it cannot — not armed, not
    /// an instrument, or none selected — an armed instrument track under
    /// the cursor. New tracks arrive armed, so moving the cursor to look at
    /// another row must not take the bass's take away to the chords; but a
    /// take on an armed track with nothing selected that could record used
    /// to go nowhere, without a word.
    pub(crate) fn aim_input_for_recording(&mut self) {
        if self.selected_recorder().is_some() {
            return;
        }
        if self.nav.current_track().is_some_and(records) {
            self.nav.route_live_input();
        }
    }

    /// The track Enter selected, when it is one a take lands on.
    pub(crate) fn selected_recorder(&self) -> Option<usize> {
        self.nav.tracks.iter().position(|t| t.is_midi_target() && records(t))
    }

    /// Why a note would go nowhere: only the selected track, the one the
    /// keys are routed to, hears one — an instrument's, or a track whose
    /// Tune plays to the keyboard — and Tune learning a scale hears them
    /// wherever it is.
    pub(crate) fn computer_keys_refusal(&self) -> Option<&'static str> {
        let heard = self.nav.tracks.iter().any(|t| {
            t.is_midi_target() && (t.kind == TrackKind::Instrument || phosphor_app::fx::tune::played::plays_to_own_keys(t))
        });
        (!heard && self.nav.tune_learn.is_none()).then_some("keys play an instrument track \u{00b7} pick one")
    }

    /// Each note through the doors a controller's notes take.
    fn play_edges(&mut self, edges: Vec<Edge>) {
        for edge in edges {
            match edge {
                Edge::On(note) => self.play_live_note(note, true),
                Edge::Off(note) => self.play_live_note(note, false),
            }
        }
    }

    /// One note starting or ending on the selected track, played as the
    /// computer keyboard plays it — and so as a controller does: heard,
    /// recorded while recording, followed by the sampler's pad cursor. The
    /// mouse's keyboards play through here too.
    pub(crate) fn play_live_note(&mut self, note: u8, on: bool) {
        self.play_live_message(if on { [0x90, note, self.nav.computer_keys.velocity] } else { [0x80, note, 0] });
    }

    /// Any message on the selected track as a controller would send it —
    /// a note, a key's pressure, a bend — through the door a controller's
    /// messages take: heard, and recorded while recording. The CS-80's
    /// ribbon and the pressure of its face's keys play through here.
    pub(crate) fn play_live_message(&mut self, bytes: [u8; 3]) {
        self.witness_live(bytes);
        let Some(mut message) = MidiMessage::from_bytes(&bytes) else { return };
        message.received_micros = Some(clock::now_micros());
        if let Ok(mut ring) = self.keys_ring.lock() {
            ring.push(message);
        }
        // As a MIDI keyboard's key does: see `midi_in`.
        phosphor_midi::out::sender::wake();
        self.handle_tap(Tap { message, deck: false, port: NO_PORT });
    }

    /// A key while learning a layout: a tap, a tap taken back, or the
    /// learn called off with the old layout kept.
    fn learn_computer_key(&mut self, key: KeyEvent) -> bool {
        let keys = &mut self.nav.computer_keys;
        match key.code {
            // Ctrl's keys still copy, quit and save.
            _ if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER) => return false,
            KeyCode::Esc => {
                keys.learning = None;
                self.flash("learn cancelled \u{00b7} old keys kept");
            }
            KeyCode::Backspace => {
                keys.learning.as_mut().and_then(String::pop);
                self.flash(self.nav.computer_keys.learn_prompt());
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::ALT) => {
                if !keys.learn_tap(c) {
                    self.flash("that key is taken \u{00b7} tap the next one");
                } else if keys.learning.is_some() {
                    self.flash(self.nav.computer_keys.learn_prompt());
                } else {
                    // The layout is this computer's, kept as a preference
                    // rather than in the song.
                    if !cfg!(test) {
                        phosphor_app::config::write(LAYOUT_PREF, keys.layout.clone().into());
                    }
                    self.flash("keys learned \u{00b7} r learns them again");
                }
            }
            _ => {}
        }
        true
    }
}

// Last in the file: the key-coverage test reads this file's handlers only
// up to its first test-only line.
impl App {
    /// What the live door sent, kept for the tests of what the mouse plays;
    /// nothing outside a test.
    #[inline]
    fn witness_live(&mut self, bytes: [u8; 3]) {
        #[cfg(test)]
        self.live_sent.push(bytes);
        #[cfg(not(test))]
        let _ = bytes;
    }
}

/// Whether a take played from the keys lands on `track`: an armed
/// instrument track the engine has.
fn records(track: &crate::state::TrackState) -> bool {
    track.armed && track.kind == TrackKind::Instrument && track.is_live()
}
