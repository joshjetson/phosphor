//! The preset window — `w` on an instrument's panel, or on an effect's.
//!
//! A modal rather than extra entries on the patch knob: the patch selector
//! stores a normalised fraction, so lengthening the bank it indexes would
//! remap every value already saved in a session. Browsing presets in their own
//! list moves nothing.
//!
//! On an instrument it lists the player's presets; on a sampler their drum
//! kits below them. On a built-in effect it lists the player's presets of
//! that effect, then the effect's factory sounds below, read-only — the
//! named settings or factory presets of [`crate::sound_search::effects`].
//!
//! UI-free: the rows, the cursor, the filter. What a row does is the front
//! end's.

use crate::preset::Owner;
use crate::sound_ref::SoundRef;
use crate::state::{FxType, InstrumentType};

/// The preset window's state.
#[derive(Debug)]
pub struct PresetModal {
    pub open: bool,
    /// Whose bank this is, on an instrument. `None` until the modal is
    /// opened on a track, and while it is open on an effect.
    pub instrument: Option<InstrumentType>,
    /// The effect, and its slot in the chain, when the window is open on
    /// one.
    pub effect: Option<(FxType, usize)>,
    /// The track the bank was opened for. Held so a load lands on that track
    /// even if something moved the cursor while the modal was up.
    pub track_idx: usize,
    pub cursor: usize,
    /// Preset names A to Z, read when the modal opened.
    pub entries: Vec<String>,
    /// What `/` has had typed, while it is narrowing the list.
    pub filter: Option<String>,
    /// The entries the filter lets through, by their place in `entries`:
    /// worked out when either changes, never while drawing.
    shown: Vec<usize>,
    /// Why the bank could not be read, when it could not.
    pub error: Option<String>,
    /// Name waiting on an overwrite or delete confirmation — a preset's, or
    /// a drum kit's when the question was about one.
    pub pending_name: String,
    /// The drum kits section, when the browser is open on a sampler: the
    /// player's own kits by name, in list order. `None` on every other
    /// instrument, which has no pads to make a kit from.
    pub kits: Option<Vec<String>>,
    /// An effect's factory sounds, in their own order: read-only rows
    /// below the player's. Empty on an instrument.
    pub factory: Vec<String>,
    /// The factory rows the filter lets through, by their place.
    shown_factory: Vec<usize>,
}

/// What a row of the preset browser is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetRow {
    /// "save the current panel".
    Save,
    /// A preset, by its place in [`PresetModal::entries`].
    Preset(usize),
    /// "save pads as a drum kit" — on a sampler only.
    SaveKit,
    /// A drum kit, by its place in the kits list.
    Kit(usize),
    /// An effect's factory sound, by its place among them.
    Factory(usize),
}

impl Default for PresetModal {
    fn default() -> Self {
        Self::new()
    }
}

impl PresetModal {
    /// Row 0 is always "save the current panel"; the presets follow it.
    pub const SAVE_ROW: usize = 0;

    pub fn new() -> Self {
        Self {
            open: false,
            instrument: None,
            effect: None,
            track_idx: 0,
            cursor: 0,
            entries: Vec::new(),
            filter: None,
            shown: Vec::new(),
            error: None,
            pending_name: String::new(),
            kits: None,
            factory: Vec::new(),
            shown_factory: Vec::new(),
        }
    }

    pub fn show(&mut self, instrument: InstrumentType, track_idx: usize, entries: Vec<String>) {
        self.open_on(Some(instrument), None, track_idx, Vec::new());
        self.set_entries(entries);
    }

    /// Open on effect `fx` in slot `slot` of track `track_idx`: the
    /// player's presets of it, A to Z, then its factory sounds.
    pub fn show_effect(&mut self, effect: (FxType, usize), track_idx: usize, entries: Vec<String>, factory: Vec<String>) {
        self.open_on(None, Some(effect), track_idx, factory);
        self.set_entries(entries);
    }

    fn open_on(&mut self, instrument: Option<InstrumentType>, effect: Option<(FxType, usize)>, track_idx: usize, factory: Vec<String>) {
        self.open = true;
        self.instrument = instrument;
        self.effect = effect;
        self.track_idx = track_idx;
        self.cursor = 0;
        self.filter = None;
        self.error = None;
        self.pending_name.clear();
        self.kits = None;
        self.shown_factory = (0..factory.len()).collect();
        self.factory = factory;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.entries.clear();
        self.shown.clear();
        self.filter = None;
        self.error = None;
        self.pending_name.clear();
        self.cursor = 0;
        self.kits = None;
        self.factory.clear();
        self.shown_factory.clear();
    }

    /// Whose bank the window is open on.
    #[must_use]
    pub fn owner(&self) -> Option<Owner> {
        match (self.effect, self.instrument) {
            (Some((fx, _)), _) => Some(Owner::Effect(fx)),
            (None, Some(instrument)) => Some(Owner::Instrument(instrument)),
            (None, None) => None,
        }
    }

    /// The name a favourite keeps the player's preset `name` of this bank
    /// by.
    #[must_use]
    pub fn sound_of(&self, name: &str) -> Option<SoundRef> {
        match self.owner()? {
            Owner::Effect(fx) => Some(SoundRef::effect_preset(fx, name)),
            Owner::Instrument(instrument) => SoundRef::preset(instrument, name),
        }
    }

    /// Rows in the list: the save row plus one per preset shown, then — on
    /// a sampler — the kit save row plus one per kit, or an effect's
    /// factory sounds shown.
    pub fn item_count(&self) -> usize {
        self.shown.len() + 1 + self.kits.as_ref().map_or(0, |k| k.len() + 1) + self.shown_factory.len()
    }

    /// How many presets the filter lets through.
    #[must_use]
    pub fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// What row `index` is.
    #[must_use]
    pub fn row_at(&self, index: usize) -> PresetRow {
        let presets = self.shown.len();
        match index {
            0 => PresetRow::Save,
            i if i <= presets => PresetRow::Preset(self.shown[i - 1]),
            i if self.kits.is_none() => {
                PresetRow::Factory(self.shown_factory.get(i - presets - 1).copied().unwrap_or_default())
            }
            i if i == presets + 1 => PresetRow::SaveKit,
            i => PresetRow::Kit(i - presets - 2),
        }
    }

    /// The row the preset called `name` is on, when the filter shows it.
    #[must_use]
    pub fn preset_row(&self, name: &str) -> Option<usize> {
        self.shown.iter().position(|&i| self.entries[i] == name).map(|at| at + 1)
    }

    /// The row factory sound `index` is on, when the filter shows it.
    #[must_use]
    pub fn factory_row(&self, index: usize) -> Option<usize> {
        self.shown_factory.iter().position(|&i| i == index).map(|at| at + self.shown.len() + 1)
    }

    /// `/`: start narrowing the list.
    pub fn start_filter(&mut self) {
        self.filter = Some(String::new());
        self.refilter();
    }

    /// A letter typed into the filter, or backspace (`None`). Backspace on
    /// an empty filter ends it.
    pub fn type_filter(&mut self, ch: Option<char>) {
        let Some(text) = self.filter.as_mut() else { return };
        match ch {
            Some(ch) if !ch.is_control() => text.push(ch),
            Some(_) => return,
            None => {
                if text.pop().is_none() {
                    self.filter = None;
                }
            }
        }
        self.refilter();
    }

    /// Esc in the filter: the whole list again, the cursor on the preset it
    /// was on.
    pub fn clear_filter(&mut self) {
        let was = self.row();
        let name = self.selected_name().map(str::to_string);
        self.filter = None;
        self.refilter();
        let back = match was {
            PresetRow::Factory(index) => self.factory_row(index),
            _ => name.and_then(|name| self.preset_row(&name)),
        };
        if let Some(row) = back {
            self.cursor = row;
        }
    }

    fn refilter(&mut self) {
        let wanted = self.filter.as_deref().map(str::to_lowercase).unwrap_or_default();
        let shows = |names: &[String]| -> Vec<usize> {
            (0..names.len()).filter(|&i| names[i].to_lowercase().contains(&wanted)).collect()
        };
        self.shown = shows(&self.entries);
        self.shown_factory = shows(&self.factory);
        // Typing lands on the first match; the save row stays row 0.
        if self.filter.is_some() {
            self.cursor = usize::from(!self.shown.is_empty() || !self.shown_factory.is_empty());
        }
        let max = self.item_count() - 1;
        if self.cursor > max {
            self.cursor = max;
        }
    }

    /// What the cursor is on.
    #[must_use]
    pub fn row(&self) -> PresetRow {
        self.row_at(self.cursor)
    }

    /// The row a kit sits on, for putting the cursor back on it after a
    /// save.
    #[must_use]
    pub fn kit_row(&self, name: &str) -> Option<usize> {
        let at = self.kits.as_ref()?.iter().position(|k| k == name)?;
        Some(self.shown.len() + 2 + at)
    }

    /// Name of the selected drum kit, or `None` when the cursor is not on
    /// one.
    pub fn selected_kit(&self) -> Option<&str> {
        match self.row() {
            PresetRow::Kit(i) => self.kits.as_ref()?.get(i).map(String::as_str),
            _ => None,
        }
    }

    /// Replace the kits list after a save or delete, keeping the cursor on
    /// something that exists.
    pub fn set_kits(&mut self, kits: Vec<String>) {
        self.kits = Some(kits);
        let max = self.item_count() - 1;
        if self.cursor > max {
            self.cursor = max;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.item_count() {
            self.cursor += 1;
        }
    }

    /// Name of the selected preset, or `None` off the presets.
    pub fn selected_name(&self) -> Option<&str> {
        match self.row() {
            PresetRow::Preset(i) => self.entries.get(i).map(String::as_str),
            _ => None,
        }
    }

    /// Replace the list after a save, a rename or a delete — A to Z, as
    /// [`crate::preset::PresetFile::sorted_names`] gives it — keeping the
    /// filter and the cursor on something that exists.
    pub fn set_entries(&mut self, entries: Vec<String>) {
        self.entries = entries;
        let keep = self.cursor;
        self.shown = (0..self.entries.len()).collect();
        if self.filter.is_some() {
            self.refilter();
        }
        self.cursor = keep.min(self.item_count() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_reverb() -> PresetModal {
        let mut modal = PresetModal::new();
        let factory = ["small room", "big hall", "plate"].map(String::from).to_vec();
        modal.show_effect((FxType::Reverb, 1), 0, vec!["my hall".into()], factory);
        modal
    }

    /// On an effect: the save row, the player's presets, then the factory
    /// sounds — and the owner is the effect.
    #[test]
    fn an_effects_rows() {
        let modal = on_reverb();
        assert_eq!(modal.owner(), Some(Owner::Effect(FxType::Reverb)));
        assert_eq!(modal.instrument, None);
        assert_eq!(modal.item_count(), 5);
        let rows: Vec<_> = (0..5).map(|i| modal.row_at(i)).collect();
        assert_eq!(
            rows,
            [PresetRow::Save, PresetRow::Preset(0), PresetRow::Factory(0), PresetRow::Factory(1), PresetRow::Factory(2)]
        );
        assert_eq!(modal.factory_row(1), Some(3));
        assert_eq!(modal.sound_of("my hall"), Some(SoundRef::effect_preset(FxType::Reverb, "my hall")));
    }

    /// `/` narrows the factory rows as it does the player's, and Esc puts
    /// the cursor back on the factory sound it was on.
    #[test]
    fn the_filter_narrows_both() {
        let mut modal = on_reverb();
        modal.start_filter();
        for ch in "hall".chars() {
            modal.type_filter(Some(ch));
        }
        assert_eq!(modal.item_count(), 3, "my hall, big hall and the save row");
        modal.cursor = 2;
        assert_eq!(modal.row(), PresetRow::Factory(1));
        modal.clear_filter();
        assert_eq!(modal.row(), PresetRow::Factory(1));
        assert_eq!(modal.cursor, 3);
    }

    /// Opened on an instrument again, the effect's rows are gone.
    #[test]
    fn an_instrument_has_no_factory_rows() {
        let mut modal = on_reverb();
        modal.show(InstrumentType::Juno60, 0, vec!["pad".into()]);
        assert_eq!(modal.owner(), Some(Owner::Instrument(InstrumentType::Juno60)));
        assert_eq!(modal.item_count(), 2);
    }
}
