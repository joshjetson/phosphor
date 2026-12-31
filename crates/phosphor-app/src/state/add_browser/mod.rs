//! The add browser — Space A — and the pad-source picker, which is the same
//! browser asking a different question.
//!
//! Families down the left (recent, favourites, synths, drums, samplers,
//! plugins, track kinds), what the open family holds in the middle, and a
//! card for the thing under the cursor. `l` on an instrument opens its
//! factory patches in a third column; `/` searches instruments, kits and
//! every patch name. The browser reopens where it was left.
//!
//! UI-free: what is listed, where the cursor is and what Enter would add.
//! Building the track is the front end's (it has the engine and the undo
//! stack); drawing is the front end's too.

pub mod cards;
pub mod catalog;
pub mod filter;
mod landing;
pub mod prefs;

pub use catalog::{Family, Pick};
pub use landing::Landing;

use crate::plugins::PluginId;
use crate::state::{InstrumentType, PluginBrowser, PluginScanView};

/// What the browser's answer is for.
///
/// One browser, two jobs, and the difference is in the type rather than in
/// a second menu that would drift out of step with the first: the lists,
/// the drawing and every key are the same, and only what Enter does — and
/// which families are offered — differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstrumentPick {
    /// Space+a: the choice makes a track.
    #[default]
    NewTrack,
    /// `i` on a sampler pad: the choice is played live on the track and
    /// recorded onto the pad.
    PadSource { track_idx: usize, pad: usize },
}

/// Which column has the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Column {
    Families,
    #[default]
    List,
    /// The highlighted instrument's factory patches.
    Patches,
}

/// One row of the middle column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Pick(Pick),
    /// The plugin scan's own row: look again.
    Rescan,
    /// A plugin file the scan skipped, by its place in the report.
    Skipped(usize),
    /// One of the player's own drum kits, by its place in the kit library.
    /// Not a [`Pick`]: a kit of the player's can be renamed or deleted, so
    /// it is never kept among the recents. A favourite keeps it by name.
    UserKit(usize),
    /// A favourite that is not a pick as it is, by its place in the
    /// favourites list: one of the player's presets, or a sound that is no
    /// longer there (drawn red).
    Favourite(usize),
}

impl Item {
    #[must_use]
    pub fn pick(self) -> Option<Pick> {
        match self {
            Self::Pick(pick) => Some(pick),
            _ => None,
        }
    }
}

/// What the rows that are not built in are read from, all of it on the
/// navigation state: the plugin scan and the recent plugins, and the
/// player's own drum kits.
#[derive(Clone, Copy)]
pub struct Plugins<'a> {
    pub scan: &'a PluginScanView,
    pub recent: &'a [PluginId],
    pub kits: &'a [std::sync::Arc<crate::kits::UserKit>],
}

/// The browser's state.
#[derive(Debug, Default)]
pub struct InstrumentModal {
    pub open: bool,
    /// What the answer is for. Reset by whichever door opened the browser,
    /// so a cancelled pad pick cannot leave the next Space+a building a
    /// track out of a pad's answer.
    pub target: InstrumentPick,
    /// What the pad already remembers being recorded from, when it
    /// remembers anything: the browser opens on it and marks it.
    pub remembered: Option<InstrumentType>,
    pub family: Family,
    pub column: Column,
    /// The row in the open family's list.
    pub cursor: usize,
    /// The row in the patch list.
    pub patch_cursor: usize,
    /// The search, while `/` has one going (empty text included).
    pub filter: Option<String>,
    /// What the search finds among the built-ins, worked out once a letter.
    hits: Vec<Pick>,
    /// The row each family was left on, and the family itself, so Space A
    /// reopens there — whatever a pad pick did in between.
    places: [usize; Family::ALL.len()],
    left_on: Family,
    /// The player's recents and favourites.
    pub prefs: prefs::Prefs,
}

impl InstrumentModal {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open for a new track, where it was left last time — the family and
    /// the row, not the search.
    pub fn open_for_track(&mut self) {
        self.open = true;
        self.target = InstrumentPick::NewTrack;
        self.remembered = None;
        self.filter = None;
        self.column = Column::List;
        self.family = self.left_on;
        self.cursor = self.places[self.family.index()];
    }

    /// Open to choose what a pad is recorded from: the synths and the
    /// kits, standing on what the pad remembers when it remembers one — or
    /// on Phosphor's own synth, the first row.
    pub fn open_for_pad(&mut self, track_idx: usize, pad: usize, current: Option<InstrumentType>) {
        self.open = true;
        self.target = InstrumentPick::PadSource { track_idx, pad };
        self.remembered = current;
        self.filter = None;
        self.column = Column::List;
        let (family, row) = match current {
            Some(InstrumentType::DrumRack) => (Family::Drums, 0),
            Some(want) => (Family::Synths, catalog::synths().position(|i| i == want).unwrap_or(0)),
            None => (Family::Synths, 0),
        };
        self.family = family;
        self.cursor = row;
    }

    /// Put it away, remembering where it was.
    pub fn close(&mut self) {
        if self.target == InstrumentPick::NewTrack && self.filter.is_none() {
            self.places[self.family.index()] = self.cursor;
            self.left_on = self.family;
        }
        self.open = false;
        self.filter = None;
        self.hits.clear();
    }

    /// The families on offer: all of them for a new track; a pad is
    /// recorded from a synth or a kit.
    #[must_use]
    pub fn families(&self) -> &'static [Family] {
        match self.target {
            InstrumentPick::NewTrack => &Family::ALL,
            InstrumentPick::PadSource { .. } => &[Family::Synths, Family::Drums],
        }
    }

    /// Whether the pad already stands on this instrument.
    #[must_use]
    pub fn is_remembered(&self, instrument: InstrumentType) -> bool {
        matches!(self.target, InstrumentPick::PadSource { .. }) && self.remembered == Some(instrument)
    }

    /// What the browser says it is for.
    #[must_use]
    pub fn title(&self) -> String {
        match self.target {
            InstrumentPick::NewTrack => "add instrument".to_string(),
            InstrumentPick::PadSource { pad, .. } => match self.remembered {
                Some(instrument) => format!(
                    "source for {} \u{00b7} now: {}",
                    crate::sampler::SamplerState::pad_label(pad),
                    instrument.label().to_lowercase(),
                ),
                None => "record this pad from".to_string(),
            },
        }
    }

    // ── What is listed ──

    /// The rows of `family`, as the search has them.
    #[must_use]
    pub fn family_items(&self, family: Family, plugins: Plugins) -> Vec<Item> {
        let wanted = self.filter.as_deref().map(str::to_lowercase).filter(|w| !w.is_empty());
        let keep = |pick: &Pick| wanted.as_deref().is_none_or(|w| filter::matches(*pick, w));
        let picks = |list: Vec<Pick>| list.into_iter().filter(keep).map(Item::Pick).collect::<Vec<_>>();
        match family {
            Family::Recent => picks(self.prefs.recent.clone()),
            Family::Favourites => self.favourite_items(plugins, wanted.as_deref()),
            Family::Plugins => {
                let browser = PluginBrowser { instrument: true, filter: wanted.unwrap_or_default(), cursor: 0 };
                browser
                    .rows(plugins.scan, plugins.recent)
                    .into_iter()
                    .map(|row| match row {
                        crate::state::plugin_browser::Row::Plugin(id) => Item::Pick(Pick::instrument(InstrumentType::Plugin(id))),
                        crate::state::plugin_browser::Row::Rescan => Item::Rescan,
                        crate::state::plugin_browser::Row::Skipped(i) => Item::Skipped(i),
                    })
                    .collect()
            }
            family => {
                let mut items: Vec<Item> = if wanted.is_some() {
                    self.hits.iter().copied().filter(|p| p.family() == family).map(Item::Pick).collect()
                } else {
                    catalog::family_picks(family).into_iter().map(Item::Pick).collect()
                };
                // The player's own kits after the machines, as on the kit
                // knob — for a new track; a pad is recorded from a sound,
                // and a kit of samples is one already.
                if family == Family::Drums && self.target == InstrumentPick::NewTrack {
                    let named = |name: &str| wanted.as_deref().is_none_or(|w| filter::find(name, w).is_some());
                    items.extend(plugins.kits.iter().enumerate().filter(|(_, k)| named(&k.name)).map(|(i, _)| Item::UserKit(i)));
                }
                items.retain(|item| item.pick().is_none_or(|pick| self.offers(pick)));
                items
            }
        }
    }

    /// Whether this question can be answered with `pick`: anything makes a
    /// track; a pad is recorded only from what makes a sound of its own.
    #[must_use]
    pub fn offers(&self, pick: Pick) -> bool {
        match self.target {
            InstrumentPick::NewTrack => true,
            InstrumentPick::PadSource { .. } => pick.instrument_type().is_none_or(InstrumentType::is_recordable_source),
        }
    }

    /// The Favourites family: every favourite, in family order and in the
    /// order starred within a family — a pick where the browser adds it as
    /// it is, a kit by its place in the library, and the rest (presets, and
    /// sounds that are gone) as rows of the list's own.
    fn favourite_items(&self, plugins: Plugins, wanted: Option<&str>) -> Vec<Item> {
        let mut rows: Vec<(usize, Item)> = Vec::new();
        for (at, sound) in self.prefs.favourites.list().iter().enumerate() {
            let resolved = sound.resolve();
            let (item, family) = match resolved.as_ref().map(|r| (Pick::of(r), r)) {
                Some((Some(pick), _)) => (Item::Pick(pick), pick.family()),
                Some((None, crate::sound_ref::Resolved::Kit(name))) => {
                    let found = plugins.kits.iter().position(|k| &k.name == name);
                    (found.map_or(Item::Favourite(at), Item::UserKit), Family::Drums)
                }
                Some((None, r)) => (Item::Favourite(at), r.instrument().map_or(Family::Synths, |i| Pick::instrument(i).family())),
                None => (Item::Favourite(at), Family::Synths),
            };
            let shown = match item {
                Item::Pick(pick) => wanted.is_none_or(|w| filter::matches(pick, w)),
                _ => wanted.is_none_or(|w| filter::find(&sound.name(), w).is_some()),
            };
            if shown {
                rows.push((family.index(), item));
            }
        }
        rows.sort_by_key(|&(family, _)| family);
        rows.into_iter().map(|(_, item)| item).collect()
    }

    /// A favourite row of the list's own ([`Item::Favourite`]): its name,
    /// the instrument it plays when this build knows it, and the preset it
    /// is when it is one. A sound gone is a name with neither.
    #[must_use]
    pub fn favourite_row(&self, at: usize) -> Option<(String, Option<InstrumentType>, Option<String>)> {
        let sound = self.prefs.favourites.list().get(at)?;
        Some(match sound.resolve() {
            Some(crate::sound_ref::Resolved::Preset(instrument, name)) => (sound.name(), Some(instrument), Some(name)),
            _ => (sound.name(), None, None),
        })
    }

    /// The rows of the open family.
    #[must_use]
    pub fn items(&self, plugins: Plugins) -> Vec<Item> {
        self.family_items(self.family, plugins)
    }

    /// The row under the cursor, the cursor held to the list.
    #[must_use]
    pub fn selected_item(&self, plugins: Plugins) -> Option<Item> {
        let items = self.items(plugins);
        items.get(self.cursor.min(items.len().saturating_sub(1))).copied()
    }

    /// The instrument the cursor's row builds, from the built-in families —
    /// the pad picker's answer.
    #[must_use]
    pub fn selected_instrument(&self) -> Option<InstrumentType> {
        let none = PluginScanView::default();
        self.chosen(Plugins { scan: &none, recent: &[], kits: &[] }).and_then(Pick::instrument_type)
    }

    /// The patches the highlighted row opens with `l`: the places of an
    /// instrument's factory set in its bank, from nought. A kit is a sound
    /// already; an instrument with one sound, or none, has nothing to choose
    /// between. A range, not a list: drawing asks for it every frame.
    #[must_use]
    pub fn patch_list(&self, plugins: Plugins) -> std::ops::Range<usize> {
        0..self.patches_of(plugins).map_or(0, catalog::patch_count)
    }

    /// Whether the highlighted row has patches to open — the same answer as
    /// a non-empty [`InstrumentModal::patch_list`], without making the list.
    #[must_use]
    pub fn has_patches(&self, plugins: Plugins) -> bool {
        self.patches_of(plugins).is_some()
    }

    /// The instrument whose patches the highlighted row opens.
    fn patches_of(&self, plugins: Plugins) -> Option<InstrumentType> {
        let Some(Item::Pick(Pick::Sound { instrument, .. })) = self.selected_item(plugins) else { return None };
        (instrument != InstrumentType::DrumRack && catalog::patch_count(instrument) >= 2).then_some(instrument)
    }

    /// What Enter adds: the patch under the cursor in the patch column,
    /// else the row's pick.
    #[must_use]
    pub fn chosen(&self, plugins: Plugins) -> Option<Pick> {
        let pick = self.selected_item(plugins)?.pick()?;
        if self.column != Column::Patches {
            return Some(pick);
        }
        // A patch list is the bank's places from nought — every instrument
        // with one has no retired places — so the cursor is the place.
        let instrument = self.patches_of(plugins)?;
        let patch = self.patch_cursor.min(catalog::patch_count(instrument) - 1);
        Some(Pick::Sound { instrument, patch: Some(patch) })
    }

    // ── Moving ──

    /// j/k: down or up the column the cursor is in, held to `len` rows.
    pub fn step(&mut self, delta: isize, plugins: Plugins) {
        let walk = |at: usize, len: usize| (at as isize + delta).clamp(0, len.saturating_sub(1) as isize) as usize;
        match self.column {
            Column::Families => {
                let families = self.families();
                let here = families.iter().position(|&f| f == self.family).unwrap_or(0);
                self.set_family(families[walk(here, families.len())]);
            }
            Column::List => {
                let len = self.items(plugins).len();
                self.cursor = walk(self.cursor.min(len.saturating_sub(1)), len);
                self.patch_cursor = 0;
            }
            Column::Patches => {
                let len = self.patches_of(plugins).map_or(0, catalog::patch_count);
                self.patch_cursor = walk(self.patch_cursor, len);
            }
        }
    }

    /// h: a column to the left.
    pub fn left(&mut self) {
        self.column = match self.column {
            Column::Patches => Column::List,
            _ => Column::Families,
        };
    }

    /// l: a column to the right — into the list, or into the patches of
    /// the instrument under the cursor. Answers whether it moved.
    pub fn right(&mut self, plugins: Plugins) -> bool {
        match self.column {
            Column::Families => self.column = Column::List,
            Column::List if self.has_patches(plugins) => {
                // A patch found by the search opens its list standing on it.
                self.patch_cursor = match self.selected_item(plugins) {
                    Some(Item::Pick(Pick::Sound { patch: Some(p), .. })) => p,
                    _ => 0,
                };
                self.column = Column::Patches;
            }
            _ => return false,
        }
        true
    }

    /// Open `family`, on the row it was left on.
    pub fn set_family(&mut self, family: Family) {
        if family == self.family {
            return;
        }
        if self.target == InstrumentPick::NewTrack && self.filter.is_none() {
            self.places[self.family.index()] = self.cursor;
        }
        self.family = family;
        self.cursor = if self.filter.is_some() { 0 } else { self.places[family.index()] };
        self.patch_cursor = 0;
        if self.column == Column::Patches {
            self.column = Column::List;
        }
    }

    // ── The search ──

    /// `/`: start a search.
    pub fn start_filter(&mut self) {
        // Where the browsing was, kept: Esc out of the search comes back
        // to it, and so does the next Space A.
        if self.filter.is_none() && self.target == InstrumentPick::NewTrack {
            self.places[self.family.index()] = self.cursor;
            self.left_on = self.family;
        }
        self.filter = Some(String::new());
        self.hits.clear();
        if self.column == Column::Families {
            self.column = Column::List;
        }
    }

    /// A letter typed into the search. The list narrows, the cursor goes
    /// to its top — and when the open family has nothing left, the first
    /// family that has something opens instead.
    pub fn type_letter(&mut self, ch: char, plugins: Plugins) {
        let Some(text) = self.filter.as_mut() else { return };
        if ch.is_control() {
            return;
        }
        text.push(ch);
        self.refilter(plugins);
    }

    /// Backspace in the search. `false` when there was nothing to take
    /// back.
    pub fn backspace(&mut self, plugins: Plugins) -> bool {
        let had = self.filter.as_mut().and_then(String::pop).is_some();
        if had {
            self.refilter(plugins);
        }
        had
    }

    /// Esc in the search: the text goes, and the browser is as it was.
    pub fn clear_filter(&mut self) {
        self.filter = None;
        self.hits.clear();
        if self.target == InstrumentPick::NewTrack {
            self.family = self.left_on;
            self.cursor = self.places[self.family.index()];
        }
        self.column = Column::List;
    }

    fn refilter(&mut self, plugins: Plugins) {
        let wanted = self.filter.as_deref().unwrap_or_default().to_lowercase();
        self.hits = if wanted.is_empty() { Vec::new() } else { filter::hits(&wanted) };
        self.cursor = 0;
        self.patch_cursor = 0;
        self.column = Column::List;
        if self.items(plugins).is_empty() {
            if let Some(&found) = self.families().iter().find(|&&f| !self.family_items(f, plugins).is_empty()) {
                self.family = found;
            }
        }
    }

    // ── The player's lists ──

    /// `f`: star or unstar what the cursor is on — the patch, in the patch
    /// column. Answers the pick and whether it is a favourite now.
    pub fn toggle_favourite(&mut self, plugins: Plugins) -> Option<(Pick, bool)> {
        let pick = self.chosen(plugins)?;
        Some((pick, self.prefs.toggle_favourite(pick)))
    }

    /// The recent pick `1`–`4` names, counting from one.
    #[must_use]
    pub fn recent(&self, number: usize) -> Option<Pick> {
        self.prefs.recent.get(number.checked_sub(1)?).copied()
    }
}

impl crate::state::NavState {
    /// j/k in the browser, from wherever the keys come — the keyboard or a
    /// controller's NAVIGATE.
    pub fn step_add_browser(&mut self, delta: isize) {
        let plugins = Plugins { scan: &self.plugin_scan, recent: &self.recent_plugins, kits: &self.kit_library };
        self.instrument_modal.step(delta, plugins);
    }

    /// l in the browser — see [`InstrumentModal::right`].
    pub fn add_browser_right(&mut self) -> bool {
        let plugins = Plugins { scan: &self.plugin_scan, recent: &self.recent_plugins, kits: &self.kit_library };
        self.instrument_modal.right(plugins)
    }

    /// A letter typed into the browser's search.
    pub fn add_browser_type(&mut self, ch: char) {
        let plugins = Plugins { scan: &self.plugin_scan, recent: &self.recent_plugins, kits: &self.kit_library };
        self.instrument_modal.type_letter(ch, plugins);
    }

    /// Backspace in the search; on an empty one, the search goes.
    pub fn add_browser_backspace(&mut self) {
        let plugins = Plugins { scan: &self.plugin_scan, recent: &self.recent_plugins, kits: &self.kit_library };
        if !self.instrument_modal.backspace(plugins) {
            self.instrument_modal.clear_filter();
        }
    }

    /// f in the browser: star or unstar the row — a pick, one of the
    /// player's kits, or a favourite of the list's own. Answers its name
    /// and whether it is a favourite now.
    pub fn add_browser_favourite(&mut self) -> Option<(String, bool)> {
        let plugins = Plugins { scan: &self.plugin_scan, recent: &self.recent_plugins, kits: &self.kit_library };
        let modal = &mut self.instrument_modal;
        let own = match modal.selected_item(plugins).filter(|_| modal.column != Column::Patches) {
            Some(Item::UserKit(index)) => {
                plugins.kits.get(index).map(|kit| crate::sound_ref::SoundRef::Kit { name: kit.name.clone() })
            }
            Some(Item::Favourite(at)) => modal.prefs.favourites.list().get(at).cloned(),
            _ => None,
        };
        if let Some(sound) = own {
            let name = sound.name();
            return Some((name, modal.prefs.favourites.toggle(sound)));
        }
        modal.toggle_favourite(plugins).map(|(pick, starred)| (pick.label(), starred))
    }

    /// What Enter in the browser would add now.
    #[must_use]
    pub fn add_choice(&self) -> Option<Pick> {
        self.instrument_modal.chosen(self.add_plugins())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> PluginScanView {
        PluginScanView::default()
    }

    /// It opens on Phosphor's own synth, walks the synths, and opens the
    /// patches of the one under the cursor.
    #[test]
    fn walks_the_synths_and_opens_their_patches() {
        let scan = none();
        let p = Plugins { scan: &scan, recent: &[], kits: &[] };
        let mut b = InstrumentModal::new();
        b.open_for_track();
        assert_eq!(b.chosen(p), Some(Pick::instrument(InstrumentType::Synth)));
        b.step(1, p);
        assert_eq!(b.chosen(p), Some(Pick::instrument(InstrumentType::Wavetable)));
        b.step(1, p);
        assert_eq!(b.chosen(p), Some(Pick::instrument(InstrumentType::Juno60)));
        assert!(b.right(p));
        b.step(2, p);
        assert_eq!(b.chosen(p), Some(Pick::Sound { instrument: InstrumentType::Juno60, patch: Some(2) }));
        b.left();
        b.left();
        b.step(1, p);
        assert_eq!(b.family, Family::Drums);
        assert!(matches!(b.chosen(p), Some(Pick::Sound { instrument: InstrumentType::DrumRack, patch: Some(_) })));
        assert!(b.right(p), "l did not step into the list");
        assert!(!b.right(p), "a kit has no patch list");
    }

    /// Esc remembers the family and the row; the search is forgotten.
    #[test]
    fn reopens_where_it_was_left_without_the_search() {
        let scan = none();
        let p = Plugins { scan: &scan, recent: &[], kits: &[] };
        let mut b = InstrumentModal::new();
        b.open_for_track();
        b.set_family(Family::Drums);
        b.step(3, p);
        b.start_filter();
        b.close();
        b.open_for_track();
        assert_eq!((b.family, b.filter.as_deref()), (Family::Drums, None));
        b.clear_filter();
        assert_eq!(b.cursor, 3);
    }

    /// Typing narrows every family; one with nothing gives way to one with
    /// something; Esc clears.
    #[test]
    fn the_search_narrows_and_moves_to_a_family_with_hits() {
        let scan = none();
        let p = Plugins { scan: &scan, recent: &[], kits: &[] };
        let mut b = InstrumentModal::new();
        b.open_for_track();
        b.set_family(Family::Samplers);
        b.start_filter();
        for ch in "basement".chars() {
            b.type_letter(ch, p);
        }
        assert_eq!(b.family, Family::Drums, "the empty family stayed open");
        assert_eq!(b.chosen(p).map(Pick::label).as_deref(), Some("Basement Twelve"));
        assert!(b.backspace(p));
        b.clear_filter();
        assert!(b.filter.is_none());
    }

    /// The pad picker offers synths and kits only, and opens on what the
    /// pad remembers.
    #[test]
    fn the_pad_picker_offers_what_can_be_recorded() {
        let scan = none();
        let p = Plugins { scan: &scan, recent: &[], kits: &[] };
        let mut b = InstrumentModal::new();
        b.open_for_pad(0, 0, Some(InstrumentType::DX7));
        assert_eq!(b.families(), &[Family::Synths, Family::Drums]);
        assert_eq!(b.selected_instrument(), Some(InstrumentType::DX7));
        let offered: Vec<_> = b
            .families()
            .iter()
            .flat_map(|&f| b.family_items(f, p))
            .filter_map(|i| i.pick()?.instrument_type())
            .collect();
        assert!(offered.iter().all(|i| i.is_recordable_source()));
        b.open_for_pad(0, 0, Some(InstrumentType::DrumRack));
        assert_eq!(b.selected_instrument(), Some(InstrumentType::DrumRack));
        b.open_for_pad(0, 0, None);
        assert_eq!(b.selected_instrument(), Some(InstrumentType::Synth));
    }

    /// A pad that remembers an instrument says which pad and which
    /// instrument on the title, and the browser opens standing on it.
    #[test]
    fn the_pad_picker_says_what_the_pad_already_remembers() {
        let mut modal = InstrumentModal::new();
        let pad = crate::sampler::SamplerState::pad_of_note(60).unwrap();
        modal.open_for_pad(2, pad, None);
        assert_eq!(modal.title(), "record this pad from");
        assert!(!modal.is_remembered(modal.selected_instrument().unwrap()));
        modal.open_for_pad(2, pad, Some(InstrumentType::DX7));
        assert_eq!(modal.title(), "source for C4 \u{00b7} now: dx7");
        assert_eq!(modal.selected_instrument(), Some(InstrumentType::DX7), "the cursor is not on it");
        assert!(modal.is_remembered(InstrumentType::DX7));
        assert!(!modal.is_remembered(InstrumentType::Rhodes), "a second row was marked");
    }

    /// The add-track browser is not a pad picker, whatever the last pad
    /// pick left behind.
    #[test]
    fn the_add_track_browser_never_wears_a_pads_memory() {
        let mut modal = InstrumentModal::new();
        modal.open_for_pad(0, 0, Some(InstrumentType::DX7));
        modal.open_for_track();
        assert_eq!(modal.title(), "add instrument");
        assert_eq!(modal.remembered, None);
        assert_eq!(modal.families().len(), Family::ALL.len());
        for &instrument in InstrumentType::ALL {
            assert!(!modal.is_remembered(instrument), "{instrument:?} was marked on a track menu");
        }
    }

    /// The longest pad title still fits an eighty-column terminal, with
    /// room for the tag and the padding around it.
    #[test]
    fn the_longest_pad_title_still_fits_an_eighty_column_terminal() {
        let mut modal = InstrumentModal::new();
        let longest = InstrumentType::ALL
            .iter()
            .copied()
            .filter(|i| i.is_recordable_source())
            .map(|i| {
                modal.open_for_pad(0, 0, Some(i));
                modal.title().chars().count()
            })
            .max()
            .unwrap();
        modal.open_for_pad(0, 1, Some(InstrumentType::Synth));
        assert!(modal.title().contains("A#0"), "{}", modal.title());
        assert!(longest + 12 <= 80, "a {longest}-column title needs a box wider than the screen");
    }

    /// A star lands on the patch under the cursor, and the favourites
    /// family lists it.
    #[test]
    fn a_patch_can_be_a_favourite() {
        let scan = none();
        let p = Plugins { scan: &scan, recent: &[], kits: &[] };
        let mut b = InstrumentModal::new();
        b.open_for_track();
        b.right(p);
        b.step(5, p);
        let (pick, starred) = b.toggle_favourite(p).unwrap();
        assert!(starred && pick.is_patch());
        b.left();
        b.set_family(Family::Favourites);
        assert_eq!(b.items(p), vec![Item::Pick(pick)]);
    }

    /// The player's own kits follow the machines in Drums, a search finds
    /// them by name, and a pad's source list leaves them out.
    #[test]
    fn your_own_kits_follow_the_machines() {
        let scan = none();
        let kits = vec![std::sync::Arc::new(crate::kits::UserKit::new("garage", crate::sampler::SamplerState::new()))];
        let p = Plugins { scan: &scan, recent: &[], kits: &kits };
        let mut b = InstrumentModal::new();
        b.open_for_track();
        b.set_family(Family::Drums);
        assert_eq!(b.items(p).last(), Some(&Item::UserKit(0)));
        assert_eq!(b.items(p).len(), catalog::family_picks(Family::Drums).len() + 1);
        b.start_filter();
        for ch in "gara".chars() {
            b.type_letter(ch, p);
        }
        assert!(b.family_items(Family::Drums, p).contains(&Item::UserKit(0)), "the search missed the kit");
        b.open_for_pad(0, 0, None);
        b.set_family(Family::Drums);
        assert!(!b.items(p).contains(&Item::UserKit(0)), "a pad offered a kit as its source");
    }
}
