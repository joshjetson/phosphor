//! The Dream Synth panel's keys, in the `[inst]` tab.
//!
//! Bank row, patch row, then the layer table. `j`/`k` walk the rows; on a
//! layer `h`/`l` walk the columns until Enter holds one, and then turn it
//! (keys and velocity by the right-left trick). `[`/`]` step the patch from
//! any row. `a` adds, `n` names, `d` deletes (asks), `y`/`p` copy and
//! paste, `J`/`K` reorder, `r` learns from the keyboard, `m` mutes, `U`
//! takes the library's newer version and `W` saves the song's over it.
//! Enter toggles a layer's pedal and hold, and opens its effects in the
//! track's rack; `*` stars the patch, on the panel and on the stage, where
//! 1–4 toggle each layer's hold.

use crossterm::event::{KeyCode, KeyEvent};

use phosphor_app::dream::column::Column;
use phosphor_app::state::dream_panel::{Learn, Row};

use super::App;

impl App {
    /// A key on a Dream Synth's panel. Answers whether it was one.
    pub(crate) fn dream_keys(&mut self, key: KeyEvent) -> bool {
        let Some(idx) = self.dream_here() else { return false };
        self.dream_focus(idx);
        let layers = self.dream_layers(idx);
        if self.nav.dream.hardware.is_some() {
            return self.dream_hardware_keys(idx, key);
        }
        if self.nav.dream.stage {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('v') => self.nav.dream.stage = false,
                KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('[') => self.step_dream_patch(idx, false),
                KeyCode::Char('l') | KeyCode::Right | KeyCode::Char(']') => self.step_dream_patch(idx, true),
                KeyCode::Char('k') | KeyCode::Up => self.step_dream_bank(idx, false),
                KeyCode::Char('j') | KeyCode::Down => self.step_dream_bank(idx, true),
                KeyCode::Char('*') => self.star_dream_patch(idx),
                // 1–4: that layer's hold, with the eyes on the stage.
                KeyCode::Char(c @ '1'..='4') => self.toggle_dream_hold(idx, usize::from(c as u8 - b'1')),
                _ => return false,
            }
            return true;
        }
        if self.nav.dream.learn.is_some() {
            if key.code == KeyCode::Esc {
                self.nav.dream.learn = None;
                self.flash("learn cancelled");
            }
            return true;
        }
        let row = self.nav.dream.row;
        if self.nav.dream.held {
            let Some(layer) = self.nav.dream.layer(layers) else {
                self.nav.dream.held = false;
                return true;
            };
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.nav.dream.held = false,
                KeyCode::Char('h') | KeyCode::Left => self.press_dream_cell(idx, layer, false, false),
                KeyCode::Char('l') | KeyCode::Right => self.press_dream_cell(idx, layer, true, false),
                KeyCode::Char('H') => self.press_dream_cell(idx, layer, false, true),
                KeyCode::Char('L') => self.press_dream_cell(idx, layer, true, true),
                // Moving off a held cell lets go of it, as on every panel.
                KeyCode::Char('j') | KeyCode::Down => self.nav.dream.step_row(true, layers),
                KeyCode::Char('k') | KeyCode::Up => self.nav.dream.step_row(false, layers),
                _ => {}
            }
            return true;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.escape(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.dream.step_row(true, layers),
            KeyCode::Char('k') | KeyCode::Up => self.nav.dream.step_row(false, layers),
            KeyCode::Char('[') => self.step_dream_patch(idx, false),
            KeyCode::Char(']') => self.step_dream_patch(idx, true),
            KeyCode::Char('U') => self.take_library_version(idx),
            KeyCode::Char('W') => self.save_to_library(idx, false),
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('l') | KeyCode::Right => {
                let up = matches!(key.code, KeyCode::Char('l') | KeyCode::Right);
                match row {
                    Row::Bank => self.step_dream_bank(idx, up),
                    Row::Patch => self.step_dream_patch(idx, up),
                    Row::Layer(_) => self.nav.dream.column = self.nav.dream.column.beside(up),
                }
            }
            KeyCode::Char('J') | KeyCode::Char('K') => self.move_dream_item(idx, key.code == KeyCode::Char('J')),
            KeyCode::Char('a') => match row {
                Row::Bank => self.new_dream_bank(idx),
                Row::Patch => self.new_dream_patch(idx),
                Row::Layer(_) => self.open_layer_picker(idx, None),
            },
            KeyCode::Char('n') => match row {
                Row::Bank | Row::Patch => self.ask_dream_name(row == Row::Bank, false),
                Row::Layer(_) => self.flash("layers take their sound's name \u{b7} n on the patch row"),
            },
            KeyCode::Char('d') => self.ask_dream_delete(idx),
            KeyCode::Char('y') => self.copy_dream_item(idx),
            KeyCode::Char('p') => self.paste_dream_item(idx),
            KeyCode::Char('*') if row == Row::Patch => self.star_dream_patch(idx),
            KeyCode::Enter => self.dream_enter(idx, layers),
            KeyCode::Char('m') => match self.nav.dream.layer(layers) {
                Some(layer) => self.mute_dream_layer(idx, layer),
                None => self.flash("m mutes a layer \u{b7} move onto one"),
            },
            KeyCode::Char('r') => self.start_dream_learn(layers),
            KeyCode::Char('v') => {
                self.nav.dream.stage = true;
                self.flash("stage view \u{b7} h/l patch \u{b7} v back to the layers");
            }
            _ => return false,
        }
        true
    }

    /// Enter: on a layer's sound, the picker to swap it in place; on the
    /// pedal, a toggle; on another cell, hold it; on the "+ layer" row, add.
    fn dream_enter(&mut self, idx: usize, layers: usize) {
        match (self.nav.dream.row, self.nav.dream.layer(layers)) {
            (Row::Layer(_), None) => self.open_layer_picker(idx, None),
            (Row::Layer(_), Some(layer)) => match self.nav.dream.column {
                // A hardware layer's sound is its port and program.
                Column::Sound if self.layer_external(idx, layer).is_some() => {
                    self.nav.dream.hardware = Some(layer);
                    self.nav.midi_out.row = 0;
                    self.flash("enter on port picks the synth \u{b7} esc back to the layers");
                }
                Column::Sound => self.open_layer_picker(idx, Some(layer)),
                Column::Ped => self.press_dream_cell(idx, layer, true, false),
                Column::Hold => self.toggle_dream_hold(idx, layer),
                Column::Fx => self.open_layer_rack(idx, layer),
                column => {
                    self.nav.dream.held = true;
                    self.flash(column.held_hint());
                }
            },
            (Row::Bank | Row::Patch, _) => self.flash("h/l chooses \u{b7} [ ] steps patches from any row"),
        }
    }

    /// `r`: listen to the keyboard for the cell under the cursor.
    fn start_dream_learn(&mut self, layers: usize) {
        let Some(layer) = self.nav.dream.layer(layers) else {
            return self.flash("r learns a layer's zone \u{b7} move onto one");
        };
        let (learn, words) = match self.nav.dream.column {
            Column::Vel => (Learn::Vel { layer, low: None }, "play your softest hit \u{b7} Esc cancels"),
            Column::Plays => (Learn::Plays { layer }, "play what the zone's lowest key sounds"),
            _ => (Learn::Keys { layer, low: None }, "play the lowest key \u{b7} Esc cancels"),
        };
        self.nav.dream.learn = Some(learn);
        self.flash(words);
    }

    /// A key played while a learn waits: the answer to it. Answers whether
    /// the learn took the note — it still sounds, as every learn's does.
    pub(crate) fn dream_learn_note(&mut self, note: u8, velocity: u8) -> bool {
        let Some(learn) = self.nav.dream.learn else { return false };
        let Some(idx) = self.dream_here() else {
            self.nav.dream.learn = None;
            return false;
        };
        use phosphor_core::dream::Field;
        let set = |app: &mut Self, layer: usize, pairs: Vec<(Field, i32)>, label: &'static str| {
            app.edit_dream(idx, label, None, super::dream_ops::Tell::Controls, |patch| {
                let Some(l) = patch.layers.get_mut(layer) else { return false };
                let before = l.clone();
                for (field, value) in pairs {
                    phosphor_app::dream::snapshot::set_value(l, field, value);
                }
                *l != before
            });
        };
        let words = match learn {
            Learn::Keys { layer, low: None } => {
                self.nav.dream.learn = Some(Learn::Keys { layer, low: Some(note) });
                format!("{} \u{b7} now the highest key", phosphor_app::dream::note_name(note.into()))
            }
            Learn::Keys { layer, low: Some(low) } => {
                self.nav.dream.learn = None;
                let (lo, hi) = (low.min(note), low.max(note));
                set(self, layer, vec![(Field::Low, 0), (Field::High, hi.into()), (Field::Low, lo.into())], "learn zone");
                self.dream_cell_words(idx, layer, Column::Keys)
            }
            Learn::Vel { layer, low: None } => {
                self.nav.dream.learn = Some(Learn::Vel { layer, low: Some(velocity) });
                format!("softest {velocity} \u{b7} now your hardest hit")
            }
            Learn::Vel { layer, low: Some(low) } => {
                self.nav.dream.learn = None;
                let (lo, hi) = (low.min(velocity), low.max(velocity));
                set(self, layer, vec![(Field::VelLow, 1), (Field::VelHigh, hi.into()), (Field::VelLow, lo.into())], "learn velocity");
                self.dream_cell_words(idx, layer, Column::Vel)
            }
            Learn::Plays { layer } => {
                self.nav.dream.learn = None;
                let low = self.dream_layer(idx, layer).map_or(0, |l| l.zone.low);
                set(self, layer, vec![(Field::Shift, i32::from(note) - i32::from(low))], "learn plays");
                self.dream_cell_words(idx, layer, Column::Plays)
            }
        };
        self.flash(phosphor_app::state::elide_right(&words, 60));
        true
    }
}
