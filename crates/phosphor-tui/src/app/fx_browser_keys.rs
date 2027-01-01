//! App methods: the effects browser's keys (`-- FX --`, and `-- FX ·
//! FILTER --` while `/` has a search going) — the add browser's grammar.
//!
//! Browsing: j/k move, h/l walk the columns (sections · list), `w` on an
//! effect opens its presets under it and folds them again, Enter adds,
//! `1`–`4` add a recent, `*` stars, `/` searches, Esc closes. Searching:
//! every letter types, so the arrows and Ctrl+J/K move, Enter adds, Esc
//! clears the text and a second Esc closes. On the Plugins section, l or
//! Enter opens the plugins' own list, which takes the keys until Esc.

use super::*;
use crossterm::event::KeyEvent;
use phosphor_app::state::fx_browser::{rows_of, Entry, Section};

impl App {
    /// A key while the browser is up. It takes every key: it is a sheet
    /// over the screen, and nothing under it should move.
    pub(crate) fn handle_fx_browser_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let searching = self.nav.fx_menu.filter.is_some();
        let menu = &mut self.nav.fx_menu;
        match key.code {
            KeyCode::Esc => self.nav.escape(),
            KeyCode::Down => menu.step(1),
            KeyCode::Up => menu.step(-1),
            KeyCode::Char('j' | 'n') if ctrl => menu.step(1),
            KeyCode::Char('k' | 'p') if ctrl => menu.step(-1),
            KeyCode::Left => menu.left(),
            KeyCode::Right | KeyCode::Tab => self.fx_browser_right(),
            KeyCode::Enter => self.fx_browser_enter(),
            KeyCode::Backspace if searching => {
                if !menu.backspace() {
                    menu.clear_filter();
                }
            }
            KeyCode::Char(_) if ctrl => {}
            KeyCode::Char(ch) if searching => menu.type_letter(ch),
            KeyCode::Char('j') => menu.step(1),
            KeyCode::Char('k') => menu.step(-1),
            KeyCode::Char('h') => menu.left(),
            KeyCode::Char('l') => self.fx_browser_right(),
            KeyCode::Char('w') => self.fx_browser_presets(),
            KeyCode::Char('/') => menu.start_filter(),
            KeyCode::Char('*') => self.fx_browser_favourite(),
            KeyCode::Char('q') => self.nav.fx_menu.close(),
            KeyCode::Char(digit @ '1'..='4') => {
                let number = digit.to_digit(10).map_or(0, |d| d as usize);
                match self.nav.fx_menu.recent(number) {
                    Some(entry) => {
                        self.nav.fx_menu.point_at(entry);
                        self.fx_browser_enter();
                    }
                    None => self.flash(format!("no recent effect {number} yet \u{b7} enter adds one")),
                }
            }
            _ => {}
        }
    }

    /// `w`, the presets' key everywhere: on an effect in the list, its
    /// presets opened under it — or folded, when they are open and the
    /// cursor is on it or them. A track's chain only: a circle's takes none.
    fn fx_browser_presets(&mut self) {
        if self.nav.fx_menu.fold() {
            return;
        }
        let Some(fx) = self.nav.fx_menu.can_unfold() else {
            return self.flash("w opens an effect's presets \u{b7} move onto one in the list");
        };
        if self.nav.loop_fx().is_some() {
            return self.flash("presets are for a track's effects");
        }
        let own = match self.preset_dir.as_deref() {
            Some(dir) => self.nav.library.preset_names.names(dir, fx).map(<[String]>::to_vec).unwrap_or_default(),
            None => Vec::new(),
        };
        self.nav.fx_menu.unfold(fx, rows_of(fx, own));
    }

    /// l, →, Tab: into the list — or, on the Plugins section, into the
    /// plugins' own list.
    fn fx_browser_right(&mut self) {
        let menu = &mut self.nav.fx_menu;
        menu.right();
        if menu.section == Section::Plugins {
            self.fx_browser_enter();
        }
    }

    /// Enter: add what is under the cursor, or say why it cannot go.
    fn fx_browser_enter(&mut self) {
        let menu = &self.nav.fx_menu;
        if menu.row().is_none() {
            let said = match menu.section {
                Section::Recent => "nothing added yet \u{b7} what you add lands here",
                Section::Favourites => "no favourites yet \u{b7} * stars a row",
                _ => "nothing here matches \u{b7} esc clears",
            };
            return self.flash(said);
        }
        if let Some(why) = self.nav.fx_entry_refusal(menu.entry()) {
            return self.flash(why);
        }
        self.fx_menu_choose();
    }

    /// `*`: star or unstar — a preference of the player's, so not an undo
    /// step.
    fn fx_browser_favourite(&mut self) {
        // A preset open under its effect is a sound: its star is the one
        // every list of sounds shares.
        if let Some(sound) = self.nav.fx_menu.preset().and_then(|(_, sound)| phosphor_app::sound_ref::SoundRef::of(sound)) {
            return self.toggle_star(sound);
        }
        let entry = self.nav.fx_menu.entry();
        let name = entry.label();
        match self.nav.fx_menu.toggle_favourite() {
            Some(true) => self.flash(format!("\u{2605} {name} is a favourite")),
            Some(false) => self.flash(format!("{name} is no longer a favourite")),
            None if entry == Entry::Plugins => self.flash("the plugins keep their own recent ones \u{b7} l opens them"),
            None => {}
        }
    }
}
