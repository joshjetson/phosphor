//! The library's window — Space then capital L: a line to type into, and
//! every sound that answers it, best first.
//!
//! UI-free: what is typed, the scope Tab narrows to, the ranked list and
//! its cursor. The list is ranked again on every keystroke that changes the
//! line or the scope, never while drawing, into lists kept between
//! keystrokes so a search allocates next to nothing once it is warm. With nothing
//! typed it is the sounds loaded from here this run, then the favourites —
//! and, when there are neither, everything in the scope, in the add
//! browser's order.
//!
//! What Enter does is the front end's, which has the engine and the undo
//! stack.

use std::cell::Cell;
use std::cmp::Reverse;

use crate::favourites::Favourites;
use crate::sound_ref::{Resolved, SoundRef};
use crate::sound_search::{factory, score, Entry, Query, Scope};
use crate::state::InstrumentType;

/// While this many sounds or more meet the line properly, the ones met only
/// with a typo are left out: they are a rescue for a line nothing answers,
/// not noise under one that is answered.
pub const TYPO_ROOM: usize = 20;

/// How many sounds loaded from here are remembered, newest first.
pub const RECENT: usize = 10;

/// The window's state.
#[derive(Debug, Default)]
pub struct LibraryView {
    pub open: bool,
    /// What is typed.
    pub query: String,
    /// What Tab narrows the list to.
    pub scope: Scope,
    /// The cursor, as a place in the list.
    pub cursor: usize,
    /// The list: places in the library, built-in first ([`factory`]), then
    /// the player's own after them.
    results: Vec<usize>,
    /// The ranking's working list, kept so a keystroke reuses it.
    ranked: Vec<(Reverse<u32>, usize)>,
    /// The line as last ranked, for lighting the letters it met.
    parsed: Query,
    /// The player's own sounds, read when the window opened.
    own: Vec<Entry>,
    /// The instrument of the track the window was opened on.
    current: Option<InstrumentType>,
    /// What was loaded from here this run, newest first.
    recent: Vec<Resolved>,
    /// The first row drawn, kept from frame to frame so the list scrolls
    /// only when the cursor would leave it.
    pub top: Cell<usize>,
    /// How many rows the last frame drew: what a page is.
    pub page: Cell<usize>,
    /// The player's preset names, kept across opens and read again from a
    /// bank only when its file has been written since.
    pub preset_names: crate::sound_search::PresetNames,
}

impl LibraryView {
    /// Open on `text` already typed — empty, or a line brought from another
    /// window's find — with the player's sounds as they are now.
    pub fn show(&mut self, own: Vec<Entry>, current: Option<InstrumentType>, text: &str, favourites: &Favourites) {
        self.open = true;
        self.own = own;
        self.current = current;
        self.query = text.to_string();
        self.scope = Scope::All;
        self.cursor = 0;
        self.top.set(0);
        self.rebuild(favourites);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.own = Vec::new();
        self.results.clear();
    }

    /// Every sound the library holds, built-in and the player's.
    #[must_use]
    pub fn total(&self) -> usize {
        factory().entries.len() + self.own.len()
    }

    /// The sound at place `at` in the library.
    #[must_use]
    pub fn entry(&self, at: usize) -> Option<&Entry> {
        let built_in = &factory().entries;
        built_in.get(at).or_else(|| self.own.get(at - built_in.len()))
    }

    /// How many sounds the list holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.results.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.results.is_empty()
    }

    /// Row `row` of the list: its place in the library, and the sound.
    #[must_use]
    pub fn row(&self, row: usize) -> Option<(usize, &Entry)> {
        let at = *self.results.get(row)?;
        Some((at, self.entry(at)?))
    }

    /// The sound under the cursor.
    #[must_use]
    pub fn selected(&self) -> Option<&Entry> {
        self.row(self.cursor).map(|(_, e)| e)
    }

    /// The line as last ranked.
    #[must_use]
    pub fn parsed(&self) -> &Query {
        &self.parsed
    }

    /// Whether `entry` is a favourite: a factory patch by its place, in
    /// constant time, anything else by its name.
    #[must_use]
    pub fn starred(entry: &Entry, favourites: &Favourites) -> bool {
        match &entry.target {
            Resolved::Factory(instrument, index) => favourites.has_factory(*instrument, *index),
            _ => entry.sound.as_ref().is_some_and(|s| favourites.contains(s)),
        }
    }

    /// The name a favourite keeps `entry` by, worked out now where the
    /// library did not keep it.
    #[must_use]
    pub fn sound_ref(entry: &Entry) -> Option<SoundRef> {
        entry.sound.clone().or_else(|| SoundRef::of(&entry.target))
    }

    // ── Typing ──

    pub fn type_char(&mut self, ch: char, favourites: &Favourites) {
        if ch.is_control() {
            return;
        }
        self.query.push(ch);
        self.edited(favourites);
    }

    /// Backspace: a letter back. On nothing it does nothing — a held
    /// Backspace never closes the window.
    pub fn backspace(&mut self, favourites: &Favourites) {
        if self.query.pop().is_some() {
            self.edited(favourites);
        }
    }

    /// Ctrl+W: the last word back, and the spaces after it.
    pub fn delete_word(&mut self, favourites: &Favourites) {
        let kept = self.query.trim_end().rfind(char::is_whitespace).map_or(0, |at| at + 1);
        if kept < self.query.len() {
            self.query.truncate(kept);
            self.edited(favourites);
        }
    }

    /// Ctrl+U: the whole line back, the scope kept.
    pub fn clear_line(&mut self, favourites: &Favourites) {
        if !self.query.is_empty() {
            self.query.clear();
            self.edited(favourites);
        }
    }

    /// Esc: the line and the scope cleared, answering whether there was
    /// anything to clear — with nothing, Esc closes the window instead.
    pub fn clear(&mut self, favourites: &Favourites) -> bool {
        let had = !self.query.is_empty() || self.scope != Scope::All;
        if had {
            self.query.clear();
            self.scope = Scope::All;
            self.edited(favourites);
        }
        had
    }

    /// Tab, Shift+Tab: the next scope, or the one before.
    pub fn step_scope(&mut self, forward: bool, favourites: &Favourites) {
        self.scope = self.scope.step(forward);
        self.edited(favourites);
    }

    /// The line changed: ranked again, the cursor back on the best.
    fn edited(&mut self, favourites: &Favourites) {
        self.rebuild(favourites);
        self.cursor = 0;
        self.top.set(0);
    }

    // ── Moving ──

    /// Along the list, held to it.
    pub fn step(&mut self, delta: isize) {
        let last = self.results.len().saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize).saturating_add(delta).clamp(0, last.max(0)) as usize;
    }

    /// PgDn, PgUp: a screenful along.
    pub fn page_step(&mut self, down: bool) {
        let page = self.page.get().max(1) as isize;
        self.step(if down { page } else { -page });
    }

    /// A sound was loaded from here: it heads the list shown with nothing
    /// typed.
    pub fn note_loaded(&mut self, target: Resolved) {
        self.recent.retain(|t| *t != target);
        self.recent.insert(0, target);
        self.recent.truncate(RECENT);
    }

    // ── Ranking ──

    /// Rank the library against the line again after a star or a load,
    /// keeping the cursor on the sound it was on where that is still
    /// listed.
    pub fn refresh(&mut self, favourites: &Favourites) {
        let was = self.results.get(self.cursor).copied();
        self.rebuild(favourites);
        self.cursor = was
            .and_then(|at| self.results.iter().position(|&r| r == at))
            .unwrap_or(self.cursor)
            .min(self.results.len().saturating_sub(1));
    }

    /// The list made again from the line and the scope.
    fn rebuild(&mut self, favourites: &Favourites) {
        self.parsed = Query::new(&self.query);
        self.results.clear();
        if self.parsed.is_empty() {
            self.list_untyped(favourites);
        } else {
            self.rank(favourites);
        }
    }

    /// Every sound against the line, best first. A walk of the whole
    /// library a keystroke — it is a search — but constant work a sound: its
    /// few words against the line's few, in bytes already lower case, most
    /// sounds passed over on one test of the letters they hold. Measured
    /// at about a millisecond for the slowest line over the 4,400 sounds
    /// in a release build (`a_keystroke_is_quick`). Typos
    /// are the dear part, so they are looked for in a second pass, and only
    /// when the first found fewer than [`TYPO_ROOM`].
    fn rank(&mut self, favourites: &Favourites) {
        self.rank_pass(favourites, false);
        if self.ranked.len() < TYPO_ROOM {
            self.rank_pass(favourites, true);
        }
        self.ranked.sort_unstable();
        self.results.extend(self.ranked.iter().map(|&(_, at)| at));
    }

    fn rank_pass(&mut self, favourites: &Favourites, typos: bool) {
        self.ranked.clear();
        for at in 0..self.total() {
            let Some(entry) = self.entry(at) else { continue };
            let Some((tier, weight)) = score(entry, &self.parsed, typos) else { continue };
            let starred = Self::starred(entry, favourites);
            if !entry.in_scope(self.scope, starred) {
                continue;
            }
            // Inside a tier: the name's share of the match, then a
            // favourite, then the track's own instrument, then the shorter
            // name; the library's own order last, by place.
            let boost = u32::from(starred) * 2 + u32::from(self.current.is_some() && entry.instrument() == self.current);
            let short = 255 - entry.name.len().min(255) as u32;
            let key = (tier as u32) << 24 | u32::from(weight) << 16 | boost << 8 | short;
            self.ranked.push((Reverse(key), at));
        }
    }

    /// With nothing typed: what was loaded from here, then the favourites
    /// in the order they were starred — or, in a scope other than all or
    /// with neither to show, everything in the scope.
    fn list_untyped(&mut self, favourites: &Favourites) {
        let in_scope = |view: &Self, at: usize| {
            view.entry(at).is_some_and(|e| e.in_scope(view.scope, Self::starred(e, favourites)))
        };
        if matches!(self.scope, Scope::All | Scope::Starred) {
            let mut seen = Vec::new();
            let recent = self.recent.iter().filter_map(|t| self.place_of_target(t));
            let starred = favourites.list().iter().filter_map(|s| self.place_of_sound(s));
            for at in recent.chain(starred) {
                if !seen.contains(&at) && in_scope(self, at) {
                    seen.push(at);
                }
            }
            self.results = seen;
            if !self.results.is_empty() || self.scope == Scope::Starred {
                return;
            }
        }
        let all: Vec<usize> = (0..self.total()).filter(|&at| in_scope(self, at)).collect();
        self.results = all;
    }

    /// Where `target` is listed.
    fn place_of_target(&self, target: &Resolved) -> Option<usize> {
        if let Resolved::Factory(instrument, index) = target {
            return factory().place(*instrument, *index);
        }
        (0..self.total()).find(|&at| self.entry(at).is_some_and(|e| e.target == *target))
    }

    /// Where the favourite `sound` is listed, when it is: a factory patch by
    /// its place, a preset or a kit among the player's own few, and only a
    /// whole instrument by a walk of everything.
    fn place_of_sound(&self, sound: &SoundRef) -> Option<usize> {
        let built_in = factory().entries.len();
        let named = |at: &usize| self.entry(*at).is_some_and(|e| e.sound.as_ref() == Some(sound));
        match sound.resolve()? {
            Resolved::Factory(instrument, index) => factory().place(instrument, index),
            Resolved::Preset(..) | Resolved::Kit(_) | Resolved::EffectPreset(..) | Resolved::Dream(_) => {
                (built_in..self.total()).find(named)
            }
            _ => (0..self.total()).find(named),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound_search::{own, Kind, Own, Tier};

    fn open(text: &str, favourites: &Favourites) -> LibraryView {
        let presets = [(InstrumentType::Cs80, vec!["glass pad".to_string()])];
        let mine = own(&Own { presets: &presets, kits: &[], plugins: &[], dream: &[] });
        let mut view = LibraryView::default();
        view.show(mine, Some(InstrumentType::Juno106), text, favourites);
        view
    }

    fn names(view: &LibraryView, n: usize) -> Vec<String> {
        (0..n.min(view.len())).filter_map(|r| view.row(r)).map(|(_, e)| format!("{} / {}", e.name, e.owner)).collect()
    }

    fn typed(view: &mut LibraryView, text: &str, favourites: &Favourites) {
        for ch in text.chars() {
            view.type_char(ch, favourites);
        }
    }

    /// The owner's searches: a warm pad across synths, an acid line, and a
    /// typo that still finds the brass.
    #[test]
    fn the_owners_searches() {
        let favs = Favourites::load(None);
        let mut view = open("", &favs);
        typed(&mut view, "warm pad", &favs);
        assert!(view.len() > 3, "warm pad: {:?}", names(&view, 10));
        let owners: std::collections::HashSet<String> =
            (0..view.len()).filter_map(|r| view.row(r)).map(|(_, e)| e.owner.clone()).collect();
        assert!(owners.len() > 1, "warm pad found one synth only: {owners:?}");

        view.clear(&favs);
        typed(&mut view, "acid", &favs);
        assert!(!view.is_empty());
        assert!(view.selected().unwrap().name.to_lowercase().contains("acid"));

        view.clear(&favs);
        typed(&mut view, "brsas", &favs);
        assert!(!view.is_empty(), "the typo found nothing");
        assert!(
            (0..5.min(view.len())).filter_map(|r| view.row(r)).any(|(_, e)| e.name.to_lowercase().contains("brass")),
            "brsas: {:?}",
            names(&view, 5)
        );
    }

    /// An exact name comes first, then names that start with it, then
    /// words; a typo is dropped while proper answers are plenty.
    #[test]
    fn exact_before_prefix_before_word() {
        let favs = Favourites::load(None);
        let mut view = open("", &favs);
        typed(&mut view, "brass", &favs);
        let first = view.selected().unwrap();
        assert_eq!(first.name.to_lowercase(), "brass", "{:?}", names(&view, 5));
        let tiers: Vec<Tier> =
            (0..view.len()).filter_map(|r| view.row(r)).map(|(_, e)| score(e, view.parsed(), true).unwrap().0).collect();
        assert!(tiers.windows(2).all(|w| w[0] >= w[1]), "the list is not in tier order");
        assert!(view.len() >= TYPO_ROOM);
        assert!(tiers.iter().all(|&t| t > Tier::Typo), "typos listed under plenty of answers");
    }

    /// A favourite and the track's own instrument come first inside a tier.
    #[test]
    fn favourites_and_the_track_come_first() {
        let mut favs = Favourites::load(None);
        let mut view = open("", &favs);
        typed(&mut view, "strings", &favs);
        let first = view.selected().unwrap().clone();
        let tier = score(&first, view.parsed(), true).unwrap().0;
        // The Juno-106 is the track's: where one of its patches is in the
        // best tier, one of them leads it.
        let juno_in_best = (0..view.len()).filter_map(|r| view.row(r)).any(|(_, e)| {
            e.instrument() == Some(InstrumentType::Juno106) && score(e, view.parsed(), true).unwrap().0 == tier
        });
        if juno_in_best {
            assert_eq!(first.instrument(), Some(InstrumentType::Juno106), "{:?}", names(&view, 5));
        }
        // Star the last of the best tier: it moves to the top of it.
        let last = (0..view.len())
            .filter_map(|r| view.row(r))
            .filter(|(_, e)| score(e, view.parsed(), true).unwrap().0 == tier)
            .last()
            .map(|(_, e)| e.clone())
            .unwrap();
        favs.toggle(LibraryView::sound_ref(&last).unwrap());
        view.refresh(&favs);
        view.cursor = 0;
        assert_eq!(view.selected().unwrap().target, last.target, "the favourite did not lead its tier");
    }

    /// Nothing typed lists what was loaded, then the favourites; with
    /// neither, everything.
    #[test]
    fn nothing_typed() {
        let mut favs = Favourites::load(None);
        let mut view = open("", &favs);
        assert_eq!(view.len(), view.total(), "an empty library window");
        let dx7 = SoundRef::factory(InstrumentType::DX7, 5).unwrap();
        favs.toggle(dx7);
        view.note_loaded(Resolved::Factory(InstrumentType::Juno60, 3));
        view.refresh(&favs);
        assert_eq!(view.len(), 2);
        assert_eq!(view.row(0).unwrap().1.target, Resolved::Factory(InstrumentType::Juno60, 3));
        assert_eq!(view.row(1).unwrap().1.target, Resolved::Factory(InstrumentType::DX7, 5));
    }

    /// Tab narrows: the effects alone, the player's own alone.
    #[test]
    fn scopes_narrow() {
        let favs = Favourites::load(None);
        let mut view = open("", &favs);
        while view.scope != Scope::Effects {
            view.step_scope(true, &favs);
        }
        assert!(!view.is_empty());
        assert!((0..view.len()).all(|r| view.row(r).unwrap().1.kind == Kind::Effect));
        typed(&mut view, "flange", &favs);
        assert!(view.selected().is_some_and(|e| e.name.contains("flange")));
        view.clear(&favs);
        assert_eq!(view.scope, Scope::All, "Esc kept the scope");
        while view.scope != Scope::Mine {
            view.step_scope(true, &favs);
        }
        assert_eq!(view.len(), 1);
        assert_eq!(view.selected().unwrap().name, "glass pad");
    }

    /// Ctrl+W takes a word back, Backspace on nothing does nothing, Esc
    /// clears before it closes.
    #[test]
    fn editing_the_line() {
        let favs = Favourites::load(None);
        let mut view = open("warm pad", &favs);
        view.delete_word(&favs);
        assert_eq!(view.query, "warm ");
        view.delete_word(&favs);
        assert_eq!(view.query, "");
        view.backspace(&favs);
        assert!(view.open);
        assert!(!view.clear(&favs), "nothing to clear, so Esc closes");
    }

    /// The owner's bound: under two milliseconds a keystroke, built once.
    /// Measured in a release build; a debug build is held to a looser
    /// bound. A loaded machine can't promise either, so it runs on purpose:
    /// `cargo test --release -p phosphor-app a_keystroke_is_quick -- --ignored --nocapture`.
    #[test]
    #[ignore = "wall-clock bound; run alone on a quiet machine"]
    fn a_keystroke_is_quick() {
        let favs = Favourites::load(None);
        // The first open builds the library, when nothing else in this run
        // has yet.
        let start = std::time::Instant::now();
        let mut view = open("", &favs);
        eprintln!("library: opened in {:?}", start.elapsed());
        let lines = ["b", "br", "bra", "bras", "brass", "brsas", "warm pad", "dx7 bass", "e piano", "strngs"];
        // The slowest line, each timed over a few rounds so one hiccup of
        // the machine is not what is measured.
        let rounds = 5;
        let (worst, line) = lines
            .iter()
            .map(|&line| {
                let start = std::time::Instant::now();
                for _ in 0..rounds {
                    view.query = line.to_string();
                    view.refresh(&favs);
                }
                let took = start.elapsed() / rounds;
                eprintln!("  {line}: {took:?}, {} found", view.len());
                (took, line)
            })
            .max()
            .unwrap();
        eprintln!("library: {worst:?} for '{line}', the slowest line, over {} sounds", view.total());
        let bound = if cfg!(debug_assertions) { 150.0 } else { 2.0 };
        assert!(worst.as_secs_f64() * 1000.0 < bound, "{worst:?} for '{line}' over {} sounds", view.total());
    }
}
