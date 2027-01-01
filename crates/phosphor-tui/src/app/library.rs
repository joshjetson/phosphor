//! App methods: the library — Space then capital L, and Ctrl+F from the
//! add browser's or the favourites' find, which brings what was typed.
//!
//! The list is [`phosphor_app::state::library_view`]'s; here is what it is
//! opened on, what its keys do, and what Enter puts on the track. Enter
//! does what it does in the favourites — the same code, [`App::open_sound`]
//! — and an effect's setting or preset goes onto the effect the player is
//! on when it is that kind, else onto a new one put where the effect menu
//! puts it ([`App::load_effect_sound`]). Ctrl+T always makes a new
//! track (or a new effect). `*` stars; it never types, as no sound has a
//! star in its name.

use crossterm::event::KeyEvent;

use super::favourites::Opened;
use super::*;
use crate::state::FxType;
use phosphor_app::state::library_view::LibraryView;
use phosphor_app::state::plugin_browser::{PluginBrowser, Row};
use phosphor_app::sound_search::{own, own_effects, Entry, Own};

impl App {
    /// Open the library on `text` already typed, with the player's sounds
    /// as they are now.
    pub(crate) fn open_library(&mut self, text: &str) {
        let own = self.library_own();
        let current = self.nav.tracks.get(self.nav.track_cursor).and_then(|t| t.instrument_type);
        let nav = &mut self.nav;
        nav.library.show(own, current, text, &nav.instrument_modal.prefs.favourites);
    }

    /// The player's sounds: every instrument's presets, the kits, the
    /// Dream patches, the instrument plugins installed and every built-in
    /// effect's presets — looked at now, so a preset saved a moment ago is
    /// there, each bank read again only when its file has been written
    /// since. A bank that will not read is passed over and left alone; the
    /// preset window says why when it is opened on it.
    fn library_own(&mut self) -> Vec<Entry> {
        let plugins: Vec<_> = PluginBrowser::new(true)
            .rows(&self.nav.plugin_scan, &self.nav.recent_plugins)
            .into_iter()
            .filter_map(|row| match row {
                Row::Plugin(id) => Some(id),
                _ => None,
            })
            .collect();
        let mut presets = Vec::new();
        let mut effect_presets = Vec::new();
        if let Some(dir) = self.preset_dir.as_deref() {
            let names = &mut self.nav.library.preset_names;
            let built_in = InstrumentType::ALL.iter().copied().filter(|i| !i.is_sequencer());
            for instrument in built_in.chain(plugins.iter().map(|&id| InstrumentType::Plugin(id))) {
                match names.names(dir, instrument) {
                    Ok(names) if !names.is_empty() => presets.push((instrument, names.to_vec())),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("library: {instrument:?} presets not read: {e}"),
                }
            }
            for &fx in FxType::ALL {
                match names.names(dir, fx) {
                    Ok(names) if !names.is_empty() => effect_presets.push((fx, names.to_vec())),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("library: {fx:?} presets not read: {e}"),
                }
            }
        }
        // The Dream library as it is on the disk now: a patch made in
        // another Phosphor is found too.
        self.nav.dream.library.reload();
        let mut entries =
            own(&Own { presets: &presets, kits: &self.nav.kit_library, plugins: &plugins, dream: self.nav.dream.library.banks() });
        entries.extend(own_effects(&effect_presets));
        entries
    }

    /// A key while the library is up. It takes every key: every letter
    /// types, Space and h j k l too, so the arrows and Ctrl+J/K move.
    pub(crate) fn handle_library_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let nav = &mut self.nav;
        let favourites = &nav.instrument_modal.prefs.favourites;
        let view = &mut nav.library;
        match key.code {
            KeyCode::Esc => {
                if !view.clear(favourites) {
                    view.close();
                }
            }
            KeyCode::Enter => self.library_enter(false),
            KeyCode::Char('t') if ctrl => self.library_enter(true),
            KeyCode::Down => view.step(1),
            KeyCode::Up => view.step(-1),
            // Ctrl+J/K, and Ctrl+N/P, as in the add browser.
            KeyCode::Char('j' | 'n') if ctrl => view.step(1),
            KeyCode::Char('k' | 'p') if ctrl => view.step(-1),
            KeyCode::PageDown => view.page_step(true),
            KeyCode::PageUp => view.page_step(false),
            KeyCode::Home => view.cursor = 0,
            KeyCode::End => view.step(isize::MAX / 2),
            KeyCode::Tab => view.step_scope(true, favourites),
            KeyCode::BackTab => view.step_scope(false, favourites),
            KeyCode::Backspace => view.backspace(favourites),
            KeyCode::Char('w') if ctrl => view.delete_word(favourites),
            KeyCode::Char('u') if ctrl => view.clear_line(favourites),
            KeyCode::Char('*') => self.library_star(),
            KeyCode::Char(ch) if !ctrl => view.type_char(ch, favourites),
            _ => {}
        }
    }

    /// `*`: star the sound under the cursor, or take its star off.
    fn library_star(&mut self) {
        let Some(entry) = self.nav.library.selected() else { return };
        let Some(sound) = LibraryView::sound_ref(entry) else { return };
        self.toggle_star(sound);
        let nav = &mut self.nav;
        nav.library.refresh(&nav.instrument_modal.prefs.favourites);
    }

    /// Enter (`add` false) or Ctrl+T (`add` true) on the sound under the
    /// cursor.
    fn library_enter(&mut self, add: bool) {
        let Some(entry) = self.nav.library.selected().cloned() else {
            return self.flash("nothing found \u{00b7} Backspace, or Esc for all");
        };
        let opened = self.open_sound(entry.target.clone(), &entry.name, add);
        if opened == Opened::Nothing {
            return;
        }
        self.nav.library.note_loaded(entry.target);
        let nav = &mut self.nav;
        if nav.library.open {
            nav.library.refresh(&nav.instrument_modal.prefs.favourites);
        }
    }
}
