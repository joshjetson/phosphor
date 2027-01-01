//! App methods: the add browser's keys (`-- ADD --`, and `-- ADD · FILTER
//! --` while `/` has a search going).
//!
//! Browsing: j/k move, h/l walk the columns (families · list · patches),
//! Enter adds, `1`–`4` add a recent, `*` stars, `/` searches, Esc closes.
//! Searching: every letter types — h, j, k and l too — so the arrows and
//! Ctrl+J/K move, Tab opens the patches, Enter adds, Esc clears the text
//! and a second Esc closes.

use super::*;
use crossterm::event::KeyEvent;
use phosphor_app::state::add_browser::{Column, Item, Pick};
use phosphor_app::state::InstrumentPick;

impl App {
    /// A key while the browser is up. It takes every key: it is a sheet
    /// over the screen, and nothing under it should move.
    pub(crate) fn handle_add_browser_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let searching = self.nav.instrument_modal.filter.is_some();
        match key.code {
            KeyCode::Esc => self.nav.escape(),
            KeyCode::Down => self.nav.step_add_browser(1),
            KeyCode::Up => self.nav.step_add_browser(-1),
            KeyCode::Char('j' | 'n') if ctrl => self.nav.step_add_browser(1),
            KeyCode::Char('k' | 'p') if ctrl => self.nav.step_add_browser(-1),
            KeyCode::Left => self.nav.instrument_modal.left(),
            KeyCode::Right | KeyCode::Tab => self.add_browser_right(),
            KeyCode::Enter => self.add_browser_enter(),
            KeyCode::Backspace if searching => self.nav.add_browser_backspace(),
            // The find carried over to the library: presets, effects and
            // the rest beside the patches. Not for a pad's source, which
            // the library does not choose.
            KeyCode::Char('f') if ctrl && self.nav.instrument_modal.target == InstrumentPick::NewTrack => {
                let text = self.nav.instrument_modal.filter.clone().unwrap_or_default();
                self.nav.instrument_modal.close();
                self.open_library(&text);
            }
            KeyCode::Char(_) if ctrl => {}
            KeyCode::Char(ch) if searching => self.nav.add_browser_type(ch),
            KeyCode::Char('j') => self.nav.step_add_browser(1),
            KeyCode::Char('k') => self.nav.step_add_browser(-1),
            KeyCode::Char('h') => self.nav.instrument_modal.left(),
            KeyCode::Char('l') => self.add_browser_right(),
            KeyCode::Char('/') => self.nav.instrument_modal.start_filter(),
            KeyCode::Char('*') => self.add_browser_favourite(),
            KeyCode::Char(digit @ '1'..='4') if self.nav.instrument_modal.target == InstrumentPick::NewTrack => {
                let number = digit.to_digit(10).map_or(0, |d| d as usize);
                match self.nav.instrument_modal.recent(number) {
                    Some(pick) => self.add_pick(pick),
                    None => self.flash(format!("no recent add {number} yet \u{b7} enter adds one")),
                }
            }
            _ => {}
        }
    }

    /// l, →, Tab: a column to the right — and when there is none, say why.
    fn add_browser_right(&mut self) {
        let in_list = self.nav.instrument_modal.column == Column::List;
        if !self.nav.add_browser_right() && in_list {
            if let Some(pick) = self.nav.add_choice() {
                let name = phosphor_app::state::elide_right(&pick.label(), 26);
                self.flash(format!("{name} has no patches \u{b7} enter adds it"));
            }
        }
    }

    /// Enter: add what is under the cursor — or, on the plugin scan's
    /// rows, look again.
    fn add_browser_enter(&mut self) {
        let item = self.nav.instrument_modal.selected_item(self.nav.add_plugins());
        // A Dream layer's sound: a patch from the third column, or the row.
        if let target @ InstrumentPick::DreamLayer { .. } = self.nav.instrument_modal.target {
            let item = match item {
                Some(Item::Pick(_)) => self.nav.add_choice().map(Item::Pick),
                other => other,
            };
            return self.dream_layer_chosen(target, item);
        }
        match item {
            Some(Item::Rescan | Item::Skipped(_)) => return self.start_plugin_scan(true),
            Some(Item::UserKit(index)) => return self.add_user_kit_track(index),
            Some(Item::Favourite(at)) => {
                // A starred Dream patch: a Dream track playing it.
                let sound = self.nav.favourites().list().get(at).cloned();
                if let Some(phosphor_app::sound_ref::SoundRef::Dream { patch, name }) = sound {
                    self.nav.instrument_modal.close();
                    self.open_dream_favourite(&patch, &name.0, true);
                    return;
                }
                return match self.nav.instrument_modal.favourite_row(at) {
                    Some((_, Some(instrument), Some(name))) => {
                        self.nav.instrument_modal.close();
                        self.add_preset_track(instrument, &name);
                    }
                    _ => self.flash("that sound is gone \u{b7} * takes the star off"),
                };
            }
            _ => {}
        }
        let Some(pick) = self.nav.add_choice() else { return };
        match self.nav.instrument_modal.target {
            InstrumentPick::NewTrack => self.add_pick(pick),
            target => {
                let Pick::Sound { instrument, patch } = pick else { return };
                self.nav.instrument_modal.close();
                self.enter_sampler_source(target, instrument, patch);
            }
        }
    }

    /// f: star or unstar — a preference of the player's, so not an undo
    /// step.
    fn add_browser_favourite(&mut self) {
        let Some((name, starred)) = self.nav.add_browser_favourite() else { return };
        if self.say_favourites_error() {
            return;
        }
        let name = phosphor_app::state::elide_right(&name, 30);
        self.flash(if starred {
            format!("\u{2605} {name} is a favourite")
        } else {
            format!("{name} is no longer a favourite")
        });
    }
}
