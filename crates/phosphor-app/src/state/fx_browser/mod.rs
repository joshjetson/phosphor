//! The effects browser — `a` in a strip's rack — built the way the add
//! browser is: sections down the left, the open section's entries in the
//! middle, a card for the one under the cursor, `/` to search, `*` to star
//! and `1`–`4` for the last four added.
//!
//! The cursor is an entry's place in the one order of
//! [`catalog::entry_at`], whatever section is open: the section is where
//! the eye is, the cursor is what Enter adds. A row the strip cannot take
//! stays listed, dimmed, with the reason said — see [`refusal`].
//!
//! UI-free: what is listed, where the cursor is and why a row is refused.
//! Adding the effect is the front end's (it has the engine and the undo
//! stack), and so is drawing.

pub mod catalog;
pub mod prefs;
mod refusal;
mod unfold;

pub use catalog::{Entry, Process, Section};
pub use prefs::FxPrefs;
pub use unfold::{rows_of, Unfolded};

use super::PluginBrowser;

/// Which column has the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FxColumn {
    Sections,
    #[default]
    List,
}

/// The browser's state.
#[derive(Debug)]
pub struct FxMenu {
    pub open: bool,
    /// The entry under the cursor, by its place in the one order.
    pub cursor: usize,
    /// The effect plugins' own list, while the keys are in it — see
    /// [`super::plugin_browser`].
    pub plugins: Option<PluginBrowser>,
    pub section: Section,
    pub column: FxColumn,
    /// The search, while `/` has one going (empty text included).
    pub filter: Option<String>,
    /// The entry each section was left on, so walking back into one finds
    /// it where it was.
    places: [usize; Section::ALL.len()],
    /// Where the browser was last left, for the next opening.
    left_on: (Section, usize),
    pub prefs: FxPrefs,
    /// The effect under the cursor's presets, while `l` has them open —
    /// see [`unfold`].
    pub unfolded: Option<Unfolded>,
}

impl Default for FxMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl FxMenu {
    /// Closed, standing on the EQ — where a first opening starts.
    #[must_use]
    pub fn new() -> Self {
        let places = Section::ALL.map(|s| catalog::section_entries(s).first().map_or(0, |&e| catalog::index_of(e)));
        Self {
            open: false,
            cursor: 0,
            plugins: None,
            section: Section::EqFilter,
            column: FxColumn::List,
            filter: None,
            places,
            left_on: (Section::EqFilter, 0),
            prefs: FxPrefs::default(),
            unfolded: None,
        }
    }

    /// Open where it was last left, the plugins' list put away.
    pub fn open_at_top(&mut self) {
        self.open = true;
        self.plugins = None;
        self.unfolded = None;
        self.filter = None;
        self.column = FxColumn::List;
        (self.section, self.cursor) = self.left_on;
        // A recent or a favourite since unstarred: the entry's own section.
        if !self.items().contains(&self.entry()) {
            self.section = catalog::section_of(self.entry());
        }
    }

    /// Put it away, remembering where.
    pub fn close(&mut self) {
        if self.filter.is_none() {
            self.left_on = (self.section, self.cursor);
        }
        self.open = false;
        self.filter = None;
        self.plugins = None;
        self.unfolded = None;
    }

    /// Every entry there is — the size of the one order.
    #[must_use]
    pub fn item_count(&self) -> usize {
        catalog::ENTRY_COUNT
    }

    /// The entry under the cursor.
    #[must_use]
    pub fn entry(&self) -> Entry {
        catalog::entry_at(self.cursor).unwrap_or(Entry::Fx(super::FxType::Eq))
    }

    /// Whether the cursor is on the way into the plugins.
    #[must_use]
    pub fn on_plugins_row(&self) -> bool {
        self.entry() == Entry::Plugins
    }

    // ── What is listed ──

    /// The entries of `section`, as the search has them.
    #[must_use]
    pub fn section_items(&self, section: Section) -> Vec<Entry> {
        let wanted = self.filter.as_deref().map(str::to_lowercase).filter(|w| !w.is_empty());
        let list = match section {
            Section::Recent => self.prefs.recent.clone(),
            Section::Favourites => self.prefs.favourites.clone(),
            section => catalog::section_entries(section),
        };
        list.into_iter().filter(|e| wanted.as_deref().is_none_or(|w| e.matches(w))).collect()
    }

    /// The open section's entries.
    #[must_use]
    pub fn items(&self) -> Vec<Entry> {
        self.section_items(self.section)
    }

    /// The cursor's row in the open section's list as it is drawn
    /// ([`Self::rows`]), when it is listed there.
    #[must_use]
    pub fn row(&self) -> Option<usize> {
        let here = (self.entry(), self.unfolded.as_ref().and_then(|u| u.at));
        self.rows().iter().position(|&row| row == here)
    }

    // ── Moving ──

    /// j/k: down or up the column the cursor is in, stopping at both ends.
    pub fn step(&mut self, delta: isize) {
        match self.column {
            FxColumn::Sections => {
                let here = self.section.index() as isize;
                let to = (here + delta).clamp(0, Section::ALL.len() as isize - 1) as usize;
                self.set_section(Section::ALL[to]);
            }
            // Along the rows as drawn: an open effect's presets among them.
            FxColumn::List => {
                let rows = self.rows();
                if rows.is_empty() {
                    return;
                }
                let here = self.row().map_or(0, |r| r as isize + delta);
                let to = here.clamp(0, rows.len() as isize - 1) as usize;
                self.stand_on(rows[to]);
            }
        }
    }

    pub fn move_up(&mut self) {
        self.step(-1);
    }

    pub fn move_down(&mut self) {
        self.step(1);
    }

    /// h: to the sections.
    pub fn left(&mut self) {
        self.column = FxColumn::Sections;
        self.unfolded = None;
    }

    /// l: into the list. Answers whether it moved.
    pub fn right(&mut self) -> bool {
        let moved = self.column == FxColumn::Sections;
        self.column = FxColumn::List;
        moved
    }

    /// Open `section`, on the entry it was left on — or its first, when
    /// that one is no longer listed there.
    pub fn set_section(&mut self, section: Section) {
        self.unfolded = None;
        if self.filter.is_none() && self.row().is_some() {
            self.places[self.section.index()] = self.cursor;
        }
        self.section = section;
        let items = self.items();
        let kept = catalog::entry_at(self.places[section.index()]).filter(|e| items.contains(e));
        if let Some(entry) = kept.or_else(|| items.first().copied()) {
            self.cursor = catalog::index_of(entry);
        }
    }

    /// Put the cursor on `entry`, in its own section.
    pub fn point_at(&mut self, entry: Entry) {
        self.set_section(catalog::section_of(entry));
        self.cursor = catalog::index_of(entry);
    }

    // ── The search ──

    /// `/`: start a search.
    pub fn start_filter(&mut self) {
        self.unfolded = None;
        if self.filter.is_none() {
            self.left_on = (self.section, self.cursor);
        }
        self.filter = Some(String::new());
        self.column = FxColumn::List;
    }

    /// A letter typed into the search: the lists narrow, the cursor goes
    /// to the open section's first hit — or to the first section that has
    /// any, when this one has none.
    pub fn type_letter(&mut self, ch: char) {
        let Some(text) = self.filter.as_mut() else { return };
        if ch.is_control() {
            return;
        }
        text.push(ch);
        self.refilter();
    }

    /// Backspace in the search. `false` when there was nothing to take back.
    pub fn backspace(&mut self) -> bool {
        let had = self.filter.as_mut().and_then(String::pop).is_some();
        if had {
            self.refilter();
        }
        had
    }

    /// Esc in the search: the text goes, and the browser is where it was.
    pub fn clear_filter(&mut self) {
        self.unfolded = None;
        self.filter = None;
        (self.section, self.cursor) = self.left_on;
        self.column = FxColumn::List;
    }

    fn refilter(&mut self) {
        self.unfolded = None;
        let catalogue = Section::ALL.iter().copied().filter(|s| !s.is_own());
        let section = std::iter::once(self.section)
            .chain(catalogue)
            .find(|&s| !self.section_items(s).is_empty())
            .unwrap_or(self.section);
        self.section = section;
        if let Some(&first) = self.items().first() {
            self.cursor = catalog::index_of(first);
        }
        self.column = FxColumn::List;
    }

    // ── The player's lists ──

    /// `*`: star or unstar the entry under the cursor. Answers whether it
    /// is a favourite now; `None` on the plugins row.
    pub fn toggle_favourite(&mut self) -> Option<bool> {
        let entry = self.entry();
        (entry != Entry::Plugins).then(|| self.prefs.toggle_favourite(entry))
    }

    /// The recent add `1`–`4` names, counting from one.
    #[must_use]
    pub fn recent(&self, number: usize) -> Option<Entry> {
        self.prefs.recent.get(number.checked_sub(1)?).copied()
    }

    /// `entry` was added: it goes to the recents, and the next opening
    /// stands on it.
    pub fn added(&mut self, entry: Entry) {
        self.prefs.remember(entry);
        if self.filter.is_none() && self.row().is_some() {
            self.left_on = (self.section, catalog::index_of(entry));
        } else {
            self.left_on = (catalog::section_of(entry), catalog::index_of(entry));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{FxType, MidiFxType};

    fn open() -> FxMenu {
        let mut menu = FxMenu::new();
        menu.open_at_top();
        menu
    }

    /// A first opening stands on the EQ, the first entry of the one order.
    #[test]
    fn it_first_opens_on_the_eq() {
        let menu = open();
        assert_eq!(menu.section, Section::EqFilter);
        assert_eq!((menu.cursor, menu.entry()), (0, Entry::Fx(FxType::Eq)));
    }

    /// j/k walk a section's list and stop at its ends; the sections walk
    /// the same way, each opening where it was left.
    #[test]
    fn walks_a_section_and_the_sections() {
        let mut menu = open();
        menu.step(1);
        assert_eq!(menu.entry(), Entry::Fx(FxType::Filter));
        menu.step(5);
        assert_eq!(menu.entry(), Entry::Fx(FxType::Filter), "walked off the end of the section");
        menu.left();
        menu.step(1);
        assert_eq!(menu.section, Section::Dynamics);
        assert_eq!(menu.entry(), Entry::Fx(FxType::Compressor));
        menu.step(-1);
        assert_eq!(menu.entry(), Entry::Fx(FxType::Filter), "the section forgot where it was left");
        menu.step(-10);
        assert_eq!(menu.section, Section::Recent);
        menu.step(99);
        assert_eq!(menu.section, Section::Plugins);
        assert!(menu.on_plugins_row());
    }

    /// Esc remembers where; a search is forgotten.
    #[test]
    fn reopens_where_it_was_left() {
        let mut menu = open();
        menu.point_at(Entry::Midi(MidiFxType::Arp));
        menu.close();
        menu.open_at_top();
        assert_eq!((menu.section, menu.entry()), (Section::Midi, Entry::Midi(MidiFxType::Arp)));
        menu.start_filter();
        menu.type_letter('r');
        menu.close();
        menu.open_at_top();
        assert_eq!(menu.entry(), Entry::Midi(MidiFxType::Arp));
        assert!(menu.filter.is_none());
    }

    /// Typing narrows; an empty section gives way to one with hits; Esc
    /// puts the browser back.
    #[test]
    fn the_search_finds_across_sections() {
        let mut menu = open();
        menu.start_filter();
        for ch in "chop".chars() {
            menu.type_letter(ch);
        }
        assert_eq!(menu.section, Section::Processing);
        assert_eq!(menu.entry(), Entry::Process(Process::AutoChop));
        assert!(menu.backspace());
        menu.clear_filter();
        assert_eq!(menu.entry(), Entry::Fx(FxType::Eq));
    }

    #[test]
    fn recents_and_favourites_fill_their_sections() {
        let mut menu = open();
        menu.point_at(Entry::Fx(FxType::Reverb));
        assert_eq!(menu.toggle_favourite(), Some(true));
        menu.added(Entry::Fx(FxType::Reverb));
        menu.added(Entry::Fx(FxType::Delay));
        assert_eq!(menu.recent(1), Some(Entry::Fx(FxType::Delay)));
        menu.set_section(Section::Favourites);
        assert_eq!(menu.items(), vec![Entry::Fx(FxType::Reverb)]);
        assert_eq!(menu.entry(), Entry::Fx(FxType::Reverb));
        menu.set_section(Section::Recent);
        assert_eq!(menu.items().len(), 2);
    }
}
