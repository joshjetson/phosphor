//! The external-synth panel's keys, in the `[inst]` tab: j/k a row, h/l
//! (H/L by more) its value, Enter on the port row for the port list. Every
//! change is a step of undo; the engine and the synth follow on the next
//! frame (see `midi_out`).

use crossterm::event::{KeyCode, KeyEvent};

use phosphor_app::midi_out::{short_name, Field, UNNAMED};
use phosphor_app::state::undo::{StateSlice, UndoGesture, UndoScope};

use super::App;

impl App {
    /// A key on an external synth's panel. Answers whether it was one.
    pub(crate) fn external_keys(&mut self, key: KeyEvent) -> bool {
        let index = self.nav.track_cursor;
        let Some(ext) = self.nav.tracks.get(index).and_then(|t| t.external_out()).cloned() else { return false };
        if let Some(cursor) = self.nav.midi_out.chooser {
            let choices = self.nav.midi_out.choices(&ext.port);
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.nav.midi_out.chooser = None,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.nav.midi_out.chooser = Some((cursor + 1).min(choices.len().saturating_sub(1)));
                }
                KeyCode::Char('k') | KeyCode::Up => self.nav.midi_out.chooser = Some(cursor.saturating_sub(1)),
                KeyCode::Enter => {
                    self.nav.midi_out.chooser = None;
                    if let Some(choice) = choices.get(cursor) {
                        self.pick_external_port(index, &choice.name);
                    }
                }
                _ => {}
            }
            return true;
        }
        let rows = Field::ALL.len();
        let row = self.nav.midi_out.row.min(rows - 1);
        let field = Field::ALL[row];
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.escape(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.midi_out.row = (row + 1).min(rows - 1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.midi_out.row = row.saturating_sub(1),
            KeyCode::Enter if field == Field::Port => self.open_port_list(&ext.port),
            KeyCode::Enter => self.flash("h/l changes it \u{b7} H/L by more"),
            KeyCode::Char('h') | KeyCode::Left => self.step_external(index, field, false, false),
            KeyCode::Char('l') | KeyCode::Right => self.step_external(index, field, true, false),
            KeyCode::Char('H') => self.step_external(index, field, false, true),
            KeyCode::Char('L') => self.step_external(index, field, true, true),
            _ => return false,
        }
        true
    }

    /// The port list, its cursor on the track's port, read fresh.
    pub(crate) fn open_port_list(&mut self, current: &str) {
        self.rescan_midi_out();
        let choices = self.nav.midi_out.choices(current);
        let at = choices.iter().position(|c| c.name == current).unwrap_or(0);
        self.nav.midi_out.chooser = Some(at);
    }

    /// One press on a row, as a step of undo that a run of presses on the
    /// same row folds into.
    fn step_external(&mut self, index: usize, field: Field, up: bool, big: bool) {
        if field == Field::Port {
            return self.flash("enter picks the port");
        }
        let before = self.nav.undo_checkpoint(UndoScope::External { track_idx: index });
        let Some(ext) = self.nav.tracks.get_mut(index).and_then(|t| t.external.as_mut()) else { return };
        if !field.step(ext, up, big) {
            return;
        }
        let words = format!("{} {}", field.label(), field.value(ext));
        let row = Field::ALL.iter().position(|f| *f == field).unwrap_or(0);
        self.nav.commit_undo_coalesced(before, "external synth", UndoGesture::External { track_idx: index, row });
        self.flash(words);
    }

    /// The port picked from the list: one step of undo, the track named
    /// after it while it still has the name it was made with.
    pub(crate) fn pick_external_port(&mut self, index: usize, name: &str) {
        let Some(track) = self.nav.tracks.get(index) else { return };
        if track.external.as_ref().is_some_and(|e| e.port == name) {
            return;
        }
        let rename = track.name == UNNAMED
            || track.external.as_ref().is_some_and(|e| !e.port.is_empty() && track.name == short_name(&e.port));
        let before = StateSlice::Group(vec![
            StateSlice::capture(&self.nav, UndoScope::External { track_idx: index }),
            StateSlice::capture(&self.nav, UndoScope::TrackName { track_idx: index }),
        ]);
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        if let Some(ext) = track.external.as_mut() {
            ext.port = name.to_string();
        }
        if rename {
            track.name = if name.is_empty() { UNNAMED.to_string() } else { short_name(name) };
        }
        let after = StateSlice::Group(vec![
            StateSlice::capture(&self.nav, UndoScope::External { track_idx: index }),
            StateSlice::capture(&self.nav, UndoScope::TrackName { track_idx: index }),
        ]);
        self.nav.push_undo_step(before, after, "external port");
        let deck = phosphor_app::surface::layout::is_deck_port(name);
        self.flash(match name {
            "" => "no port \u{b7} the track sends nothing".to_string(),
            _ if deck => format!("{name} \u{b7} the deck's port: its lights use it too"),
            _ if self.midi_in_shares_name(name) => {
                format!("{name} \u{b7} playing its own keys? set Local Off on the synth")
            }
            _ => format!("notes go out to {name}"),
        });
    }

    /// Whether a MIDI input has the same device name as `port` — a synth
    /// whose own keys are heard too, and that plays them twice unless its
    /// keys are cut from its sound.
    fn midi_in_shares_name(&self, port: &str) -> bool {
        let device = port.split_whitespace().next().unwrap_or(port);
        phosphor_midi::ports::list_input_ports()
            .map(|ins| ins.iter().any(|p| p.name.split_whitespace().next() == Some(device)))
            .unwrap_or(false)
    }
}
