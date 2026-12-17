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
use phosphor_app::computer_keys::{Edge, Learned, LAYOUT_PREF};
use phosphor_app::midi_learn::NO_PORT;
use phosphor_app::surface::pads::Tap;
use phosphor_midi::{clock, MidiMessage};

impl App {
    /// The hook at the top of `dispatch_event`: answers whether the event
    /// was the computer keyboard's, and nothing else should see it.
    pub(crate) fn computer_keys_event(&mut self, event: &Event) -> bool {
        let Event::Key(key) = *event else {
            // A key held while the window loses focus never comes up here.
            if *event == Event::FocusLost {
                self.computer_keys_off();
            }
            return false;
        };
        if key.code == KeyCode::Char('k') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.kind == KeyEventKind::Press && !self.nav.keys_spoken_for() {
                if self.nav.computer_keys.on {
                    self.computer_keys_off();
                } else {
                    self.enter_computer_keys();
                }
            }
            return true;
        }
        if !self.nav.computer_keys_play() {
            return false;
        }
        match key.kind {
            KeyEventKind::Release => {
                if let KeyCode::Char(c) = key.code {
                    let edges = self.nav.computer_keys.held.release(c);
                    self.play_edges(edges);
                }
                return true;
            }
            // The terminal says the key is held; its note carries on.
            KeyEventKind::Repeat => return true,
            KeyEventKind::Press => {}
        }
        if self.nav.computer_keys.learning.is_some() {
            return self.learn_computer_key(key);
        }
        // Ctrl's keys still save, quit and redo; Space opens the menu over
        // the mode; Tab and ←/→ move about; + and - set the tempo. Each
        // lets go of the notes first. Alt is not let through: Alt+q is a
        // `q` to a pane, and that quits.
        let passes = key.modifiers.contains(KeyModifiers::CONTROL)
            || matches!(
                key.code,
                KeyCode::Char(' ' | '+' | '-' | '=') | KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right
            );
        if passes {
            self.release_computer_keys();
            return false;
        }
        let keys = &mut self.nav.computer_keys;
        match key.code {
            KeyCode::Esc => self.computer_keys_off(),
            // `u` is a note here.
            KeyCode::Backspace => self.perform_undo(),
            // A controller's previous and next track: the keys play it.
            KeyCode::Up | KeyCode::Down => {
                self.release_computer_keys();
                self.step_selected_track(if key.code == KeyCode::Up { -1 } else { 1 });
            }
            KeyCode::Char(c @ ('z' | 'x')) => {
                let words = if keys.shift_octave(c == 'x') {
                    let name = keys.octave_name();
                    format!("octave {name} ({} = {name})", keys.span().0)
                } else {
                    (if c == 'x' { "highest octave" } else { "lowest octave" }).to_string()
                };
                self.flash(words);
            }
            KeyCode::Char(c @ ('c' | 'v')) => {
                let velocity = keys.step_velocity(c == 'v');
                self.flash(format!("velocity {velocity}"));
            }
            KeyCode::Char('r') => {
                self.release_computer_keys();
                self.nav.computer_keys.learning = Some(Vec::new());
                self.flash_learn_prompt();
            }
            KeyCode::Char('R') => {
                keys.reset_layout();
                self.keep_computer_keys_layout();
                self.flash("keys back to qwerty");
            }
            KeyCode::Char(c) => self.play_computer_key(c),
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
        self.nav.space_menu.open = false;
        let releases = *self.key_releases.get_or_insert_with(crate::console::key_releases_supported);
        crate::console::report_key_releases(releases);
        let keys = &mut self.nav.computer_keys;
        keys.on = true;
        keys.held.releases = releases;
        let words = format!(
            "{} \u{00b7} vel {} \u{00b7} {}",
            keys.octave_name(),
            keys.velocity,
            if releases { "chords and holds work" } else { "one note at a time here" },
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

    /// Off by the player's hand — Esc, Ctrl+K, the window left — and said.
    fn computer_keys_off(&mut self) {
        if self.nav.computer_keys.on {
            self.leave_computer_keys();
            self.flash("keys off");
        }
    }

    /// Once a pass: the notes whose keys stopped repeating end.
    pub(crate) fn tick_computer_keys(&mut self) {
        let edges = self.nav.computer_keys.held.tick(clock::now_micros());
        self.play_edges(edges);
    }

    fn release_computer_keys(&mut self) {
        let edges = self.nav.computer_keys.held.release_all();
        self.play_edges(edges);
    }

    fn play_computer_key(&mut self, key: char) {
        let Some(note) = self.nav.computer_keys.note_of(key) else { return };
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        let edges = self.nav.computer_keys.held.press(key, note, clock::now_micros());
        self.play_edges(edges);
    }

    /// Why a note would go nowhere: only an instrument track plays one,
    /// and only the track the keys are routed to, as a controller's are.
    fn computer_keys_refusal(&self) -> Option<&'static str> {
        let heard = self.nav.tracks.iter().any(|t| t.kind == TrackKind::Instrument && t.is_midi_target());
        (!heard).then_some("keys play an instrument track \u{00b7} pick one")
    }

    /// Each note through the doors a controller's notes take.
    fn play_edges(&mut self, edges: Vec<Edge>) {
        for edge in edges {
            let bytes = match edge {
                Edge::On(note) => [0x90, note, self.nav.computer_keys.velocity],
                Edge::Off(note) => [0x80, note, 0],
            };
            let Some(mut message) = MidiMessage::from_bytes(&bytes) else { continue };
            message.received_micros = Some(clock::now_micros());
            if let Ok(mut ring) = self.keys_ring.lock() {
                ring.push(message);
            }
            self.handle_tap(Tap { message, deck: false, port: NO_PORT });
        }
    }

    /// A key while learning a layout: a tap, a tap taken back, or the
    /// learn called off with the old layout kept.
    fn learn_computer_key(&mut self, key: KeyEvent) -> bool {
        let keys = &mut self.nav.computer_keys;
        match key.code {
            // Ctrl+C still quits, Ctrl+S still saves.
            _ if key.modifiers.contains(KeyModifiers::CONTROL) => return false,
            KeyCode::Esc => {
                keys.learning = None;
                self.flash("learn cancelled \u{00b7} old keys kept");
            }
            KeyCode::Backspace => {
                if let Some(taps) = keys.learning.as_mut() {
                    taps.pop();
                }
                self.flash_learn_prompt();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::ALT) => match keys.learn_tap(c) {
                Learned::Next => self.flash_learn_prompt(),
                Learned::Taken => self.flash("that key is taken \u{00b7} tap the next one"),
                Learned::Done => {
                    self.keep_computer_keys_layout();
                    self.flash("keys learned \u{00b7} R puts qwerty back");
                }
            },
            _ => {}
        }
        true
    }

    fn flash_learn_prompt(&mut self) {
        let keys = &self.nav.computer_keys;
        let taps = keys.learning.as_ref().map_or(0, Vec::len);
        let words = format!("tap your {} key \u{00b7} {} of {}", keys.learning_name(), taps + 1, keys.layout_len());
        self.flash(words);
    }

    /// The layout is this computer's, kept as a preference rather than in
    /// the song.
    fn keep_computer_keys_layout(&self) {
        if !cfg!(test) {
            phosphor_app::config::write(LAYOUT_PREF, self.nav.computer_keys.layout().into());
        }
    }
}
