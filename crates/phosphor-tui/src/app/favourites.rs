//! App methods: favourites — the star (`*`) wherever a sound is, and the
//! favourites view (Space then capital F).
//!
//! The list is [`phosphor_app::favourites`], one for every instrument and
//! the same in every song. A star is a preference of this computer, not an
//! edit to the song, so it is never an undo step; loading a favourite onto
//! a track, or adding a track with it, is.
//!
//! Enter on a favourite of the instrument the track already plays loads it
//! there and leaves the view up, so the next can be heard on the same
//! keys; on another instrument it adds a track after this one, playing it,
//! and the view goes. `a` always adds a track.

use std::collections::HashMap;

use super::*;
use crate::state::favourites_view::FavEntry;
use phosphor_app::sound_ref::{Resolved, SoundRef};
use phosphor_app::state::add_browser::Pick;

impl App {
    // ── The star ──

    /// `f` on an instrument's panel: star the sound it is — the preset it
    /// was loaded from, or the factory patch it is on. Starring never
    /// saves: a panel moved since says how to keep the moves.
    pub(crate) fn star_panel(&mut self) {
        let track_idx = self.nav.track_cursor;
        let Some(sound) = self.nav.panel_sound(track_idx) else {
            return self.flash("nothing to star here \u{00b7} this track has no patches");
        };
        let moved = self.panel_moved(track_idx, &sound);
        let starred = self.nav.favourites_mut().toggle(sound.clone());
        if self.say_favourites_error() {
            return;
        }
        let name = phosphor_app::state::elide_right(&sound.name(), 24);
        self.flash(match (starred, moved) {
            (true, true) => format!("\u{2605} {name} \u{00b7} your changes: W saves them"),
            (true, false) => format!("\u{2605} {name} is a favourite \u{00b7} spc F lists them"),
            (false, _) => format!("{name} is no longer a favourite"),
        });
    }

    /// Whether the panel has been moved off the factory patch it stars —
    /// the one case where a star is not the sound the player hears.
    fn panel_moved(&self, track_idx: usize, sound: &SoundRef) -> bool {
        let Some(Resolved::Factory(instrument, index)) = sound.resolve() else { return false };
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        phosphor_app::factory::sound(instrument, index).is_some_and(|s| s.params != track.synth_params)
    }

    /// `*` on a row of the preset window: star that preset — the player's,
    /// or an effect's factory one.
    pub(crate) fn star_preset_row(&mut self) {
        let modal = &self.nav.preset_modal;
        let sound = match modal.row() {
            crate::state::PresetRow::Preset(i) => modal.sound_of(&modal.entries[i]),
            crate::state::PresetRow::Factory(i) => modal.effect.and_then(|(fx, _)| SoundRef::effect_factory(fx, i)),
            _ => None,
        };
        let Some(sound) = sound else {
            return self.flash("* stars a preset \u{00b7} move onto one");
        };
        self.toggle_star(sound);
    }

    /// Star `sound`, or unstar it, and say which — or why it was not saved.
    pub(crate) fn toggle_star(&mut self, sound: SoundRef) {
        let starred = self.nav.favourites_mut().toggle(sound.clone());
        if !self.say_favourites_error() {
            let name = phosphor_app::state::elide_right(&sound.name(), 30);
            self.flash(if starred { format!("\u{2605} {name} is a favourite") } else { format!("{name} is no longer a favourite") });
        }
    }

    /// Say why the last change to the favourites was not saved, when it was
    /// not. Answers whether there was anything to say.
    pub(crate) fn say_favourites_error(&mut self) -> bool {
        let Some(why) = self.nav.favourites_mut().take_error() else { return false };
        self.flash(phosphor_app::state::elide_right(&why, 60));
        true
    }

    // ── The view ──

    /// Space F: every favourite, grouped by instrument.
    pub(crate) fn open_favourites(&mut self) {
        // A starred Dream patch shows the name it has now.
        self.nav.dream.library.reload();
        let library = &self.nav.dream.library;
        self.nav.instrument_modal.prefs.favourites.rename_dreams(|id| library.patch(id).map(|p| p.name.clone()));
        let present = self.favourites_presence();
        let favourites = self.nav.favourites().clone();
        self.nav.favourites_view.show(&favourites, &|sound, resolved| present.answer(sound, resolved));
        if self.nav.favourites_view.entry_count() == 0 {
            self.flash("no favourites yet \u{00b7} f on a patch stars it");
        }
    }

    /// Build the rows again after a change, keeping the cursor.
    fn refresh_favourites(&mut self) {
        let present = self.favourites_presence();
        let favourites = self.nav.favourites().clone();
        self.nav.favourites_view.rebuild(&favourites, &|sound, resolved| present.answer(sound, resolved));
    }

    /// What is still there, read once for a build of the view: each
    /// instrument's preset bank that a favourite names, the kit library's
    /// names, and which plugins are installed.
    fn favourites_presence(&self) -> Presence {
        let mut banks: HashMap<InstrumentType, Vec<String>> = HashMap::new();
        let mut effect_banks: Vec<(crate::state::FxType, Vec<String>)> = Vec::new();
        if let Some(dir) = self.preset_dir.as_deref() {
            let names = |owner: phosphor_app::preset::Owner| {
                phosphor_app::preset::load_bank(dir, owner).map(|b| b.sorted_names()).unwrap_or_default()
            };
            for sound in self.nav.favourites().list() {
                match sound.resolve() {
                    Some(Resolved::Preset(instrument, _)) => {
                        banks.entry(instrument).or_insert_with(|| names(instrument.into()));
                    }
                    Some(Resolved::EffectPreset(fx, _)) if !effect_banks.iter().any(|(f, _)| *f == fx) => {
                        effect_banks.push((fx, names(fx.into())));
                    }
                    _ => {}
                }
            }
        }
        let kits = self.nav.kit_library.iter().map(|k| k.name.clone()).collect();
        let dreams = self.nav.dream.library.banks().iter().flat_map(|b| b.patches.iter().map(|p| p.id.clone())).collect();
        Presence { banks, effect_banks, kits, dreams }
    }

    /// A key while the view is up. It takes every key.
    pub(crate) fn handle_favourites_key(&mut self, key: crossterm::event::KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Ctrl+F: the find carried over to the library, every sound.
        if ctrl && key.code == KeyCode::Char('f') {
            let text = self.nav.favourites_view.filter.clone().unwrap_or_default();
            self.nav.favourites_view.close();
            return self.open_library(&text);
        }
        if self.nav.favourites_view.filter.is_some() {
            match key.code {
                KeyCode::Esc => {
                    self.nav.favourites_view.filter = None;
                    self.refresh_favourites();
                }
                KeyCode::Enter => self.favourite_enter(false),
                KeyCode::Down => self.nav.favourites_view.step(1),
                KeyCode::Up => self.nav.favourites_view.step(-1),
                KeyCode::Backspace => {
                    let view = &mut self.nav.favourites_view;
                    if view.filter.as_mut().and_then(String::pop).is_none() {
                        view.filter = None;
                    }
                    self.refresh_favourites();
                }
                KeyCode::Char(ch) if !ctrl => {
                    if let Some(text) = self.nav.favourites_view.filter.as_mut() {
                        text.push(ch);
                    }
                    self.nav.favourites_view.cursor = 0;
                    self.refresh_favourites();
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.favourites_view.close(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.favourites_view.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.favourites_view.step(-1),
            KeyCode::Char('g') | KeyCode::Home => self.nav.favourites_view.cursor = 0,
            KeyCode::Char('G') | KeyCode::End => self.nav.favourites_view.step(isize::MAX / 2),
            KeyCode::Char('/') => {
                self.nav.favourites_view.filter = Some(String::new());
                self.refresh_favourites();
            }
            KeyCode::Enter => self.favourite_enter(false),
            KeyCode::Char('a') => self.favourite_enter(true),
            KeyCode::Char('d') => self.request_favourite_remove(),
            _ => {}
        }
    }

    /// `d`: ask, then take the favourite off the list.
    fn request_favourite_remove(&mut self) {
        let Some(entry) = self.nav.favourites_view.selected().cloned() else { return };
        let name = phosphor_app::state::elide_right(&entry.name, 28);
        self.nav.favourites_view.pending = Some(entry.sound);
        self.nav.confirm_modal.show(ConfirmKind::RemoveFavourite, &format!("Remove '{name}' from favourites?  y/n"));
    }

    /// The yes to [`Self::request_favourite_remove`].
    pub(crate) fn do_remove_favourite(&mut self) {
        let Some(sound) = self.nav.favourites_view.pending.take() else { return };
        self.nav.favourites_mut().remove(&sound);
        if !self.say_favourites_error() {
            let name = phosphor_app::state::elide_right(&sound.name(), 30);
            self.flash(format!("{name} is no longer a favourite"));
        }
        self.refresh_favourites();
    }

    /// Enter (`add` false) or `a` (`add` true) on a favourite.
    fn favourite_enter(&mut self, add: bool) {
        let Some(entry) = self.nav.favourites_view.selected().cloned() else { return };
        let FavEntry { resolved: Some(resolved), missing: false, .. } = entry else {
            return self.flash("that sound is gone \u{00b7} d removes the favourite");
        };
        self.open_sound(resolved, &entry.name, add);
    }

    /// Enter on a sound in a list of sounds — the favourites, the library:
    /// onto the track the cursor is on when it plays that instrument (and
    /// `add` is false), the list left up so the next can be heard on the
    /// same keys; else a track added after it playing the sound, and the
    /// list goes. A whole instrument, or a kind of track, is always added.
    /// One undo step either way.
    pub(crate) fn open_sound(&mut self, resolved: Resolved, name: &str, add: bool) -> Opened {
        let here = self.nav.track_cursor;
        let plays = |app: &Self, instrument: InstrumentType| {
            app.nav.tracks.get(here).is_some_and(|t| t.instrument_type == Some(instrument) && !t.is_audio())
        };
        let name = phosphor_app::state::elide_right(name, 24);
        // A frozen track plays its frozen audio, so a sound laid over its
        // panel would not be heard: it asks to be unfrozen first, and a yes
        // plays this Enter again.
        let frozen = |app: &mut Self| app.ask_unfreeze_to_edit(here);
        match resolved {
            Resolved::Factory(instrument, index) if !add && plays(self, instrument) => {
                if frozen(self) {
                    return Opened::Nothing;
                }
                self.load_factory_onto(here, instrument, index);
                self.flash(format!("loaded {name} \u{00b7} u undoes"));
                Opened::Here
            }
            Resolved::Preset(instrument, preset) if !add && plays(self, instrument) => {
                if frozen(self) {
                    return Opened::Nothing;
                }
                if self.load_preset_onto(here, &preset) { Opened::Here } else { Opened::Nothing }
            }
            Resolved::Kit(kit) => {
                let Some(index) = self.nav.kit_library.iter().position(|k| k.name == kit) else {
                    self.flash(format!("drum kit '{name}' is gone"));
                    return Opened::Nothing;
                };
                if !add && self.nav.tracks.get(here).is_some_and(|t| t.takes_user_kits()) {
                    if frozen(self) {
                        return Opened::Nothing;
                    }
                    self.load_kit_onto(here, index);
                    self.flash(format!("loaded {name} \u{00b7} u undoes"));
                    return Opened::Here;
                }
                self.close_sound_lists();
                self.add_user_kit_track(index);
                Opened::Added
            }
            Resolved::Preset(instrument, preset) => {
                self.close_sound_lists();
                self.add_preset_track(instrument, &preset);
                Opened::Added
            }
            Resolved::Dream(id) => self.open_dream_favourite(&id, &name, add),
            // An effect's sound goes on that effect on this track, or on
            // a new one.
            sound @ (Resolved::EffectFactory(..) | Resolved::EffectPreset(..)) => self.load_effect_sound(&sound, add),
            // A whole instrument, a kind of track, or a patch of another
            // instrument: a track of its own, as the add browser adds it.
            other => {
                let Some(pick) = Pick::of(&other) else { return Opened::Nothing };
                self.close_sound_lists();
                self.add_pick(pick);
                Opened::Added
            }
        }
    }

    /// The lists of sounds put away, as a track comes from one of them.
    pub(crate) fn close_sound_lists(&mut self) {
        self.nav.favourites_view.close();
        self.nav.library.close();
    }

    /// Factory patch `index` laid over track `track_idx`'s panel, whole, as
    /// one undo step — the sound the add browser adds a track on.
    pub(crate) fn load_factory_onto(&mut self, track_idx: usize, instrument: InstrumentType, index: usize) {
        let Some(sound) = phosphor_app::factory::sound(instrument, index) else { return };
        let before = self.nav.undo_checkpoint(self.nav.panel_undo_scope(track_idx, None));
        let kit = self.nav.rows_kit(track_idx);
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.synth_params = sound.params;
            track.kit = None;
        }
        // As a turn of the patch control onto it would.
        self.nav.recall_patch_on(track_idx, instrument);
        self.reconcile_wavetables();
        self.reconcile_user_kits();
        self.nav.follow_kit_rows(track_idx, kit);
        self.nav.commit_undo(before, "load favourite");
        self.push_params_to_audio(track_idx);
        self.send_kit_rows(track_idx);
    }

    /// One of the player's kits, by its place in the library, on track
    /// `track_idx`'s Drum Rack, as one undo step — as the kit knob steps
    /// onto it.
    fn load_kit_onto(&mut self, track_idx: usize, index: usize) {
        let Some(kit) = self.nav.kit_library.get(index).cloned() else { return };
        let before = self.nav.undo_checkpoint(self.nav.panel_undo_scope(track_idx, None));
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.kit = Some(kit);
            track.preset = None;
        }
        self.reconcile_user_kits();
        self.nav.commit_undo(before, "load favourite");
    }
}

/// What [`App::open_sound`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opened {
    /// Loaded onto the track the cursor is on.
    Here,
    /// Something new made for it — a track playing it, an effect on the
    /// track — and the list put away.
    Added,
    /// Neither: the bottom bar has said why.
    Nothing,
}

/// What is still there, for one build of the view.
struct Presence {
    banks: HashMap<InstrumentType, Vec<String>>,
    /// The effects' banks a favourite names: a few at most, so a list.
    effect_banks: Vec<(crate::state::FxType, Vec<String>)>,
    kits: Vec<String>,
    /// The Dream library's patches, by id.
    dreams: std::collections::HashSet<String>,
}

impl Presence {
    fn answer(&self, _sound: &SoundRef, resolved: &Resolved) -> bool {
        match resolved {
            Resolved::Preset(instrument, name) => self.banks.get(instrument).is_some_and(|b| b.iter().any(|n| n == name)),
            Resolved::EffectPreset(fx, name) => {
                self.effect_banks.iter().any(|(f, bank)| f == fx && bank.iter().any(|n| n == name))
            }
            Resolved::Kit(name) => self.kits.iter().any(|k| k == name),
            Resolved::Dream(id) => self.dreams.contains(id),
            Resolved::Instrument(instrument) => Pick::instrument(*instrument).is_available(),
            Resolved::Factory(..) | Resolved::Track(_) | Resolved::EffectFactory(..) => true,
        }
    }
}
