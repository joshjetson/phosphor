//! An effect's presets, opened under its row in the effects browser with
//! `w` — the presets' key everywhere — and folded with it again, the
//! player's first, then the factory ones —
//! so adding `reverb · big hall` is one step, as a device opens onto its
//! presets in Live's browser.
//!
//! One effect is open at a time, and only until the browser closes or
//! moves to another section or search: no list of which were open is kept.
//! While it is open its presets are rows of the list like any other —
//! j/k walk through them, a click lands on one — and the cursor may stand
//! on the effect's own row, where Enter adds it at its defaults, or on one
//! of its presets, where Enter adds it with that preset.

use super::{catalog, Entry, FxColumn, FxMenu};
use crate::sound_ref::Resolved;
use crate::sound_search::effects;
use crate::state::FxType;

/// The presets open under an effect's row.
#[derive(Debug, Clone, PartialEq)]
pub struct Unfolded {
    pub fx: FxType,
    /// Each preset's name and what it is, the player's first.
    pub rows: Vec<(String, Resolved)>,
    /// The preset the cursor is on; `None` off them.
    pub at: Option<usize>,
}

/// Every preset of built-in effect `fx` a browser row opens onto: the
/// player's `own`, A to Z as their bank reads, then its factory sounds.
#[must_use]
pub fn rows_of(fx: FxType, own: Vec<String>) -> Vec<(String, Resolved)> {
    let mut rows: Vec<_> = own.into_iter().map(|name| (name.clone(), Resolved::EffectPreset(fx, name))).collect();
    if let Some(sounds) = effects::of(fx) {
        rows.extend((0..sounds.count).map(|i| ((sounds.name)(i).0.to_string(), Resolved::EffectFactory(fx, i))));
    }
    rows
}

impl FxMenu {
    /// The built-in effect `l` would open, when the cursor is on one in
    /// the list that is not open already.
    #[must_use]
    pub fn can_unfold(&self) -> Option<FxType> {
        let Entry::Fx(fx) = self.entry() else { return None };
        let listed = self.column == FxColumn::List && self.row().is_some();
        let open = self.unfolded.as_ref().is_some_and(|u| u.fx == fx);
        (listed && fx.plugin().is_none() && !open).then_some(fx)
    }

    /// Open `rows` under the effect the cursor is on — in place of any
    /// other open — the cursor on the first of them.
    pub fn unfold(&mut self, fx: FxType, rows: Vec<(String, Resolved)>) {
        if self.can_unfold() == Some(fx) && !rows.is_empty() {
            self.unfolded = Some(Unfolded { fx, rows, at: Some(0) });
        }
    }

    /// `w` on an open effect or one of its presets: fold it, the cursor on
    /// the effect's own row. Answers whether it folded.
    pub fn fold(&mut self) -> bool {
        let on_it = self.unfolded.as_ref().is_some_and(|u| self.entry() == Entry::Fx(u.fx));
        if on_it {
            self.unfolded = None;
        }
        on_it
    }

    /// The preset the cursor is on, when it is on one.
    #[must_use]
    pub fn preset(&self) -> Option<&(String, Resolved)> {
        let open = self.unfolded.as_ref()?;
        open.rows.get(open.at?)
    }

    /// The open section's rows as they are drawn: each entry, and an open
    /// effect's presets under it by their place.
    #[must_use]
    pub fn rows(&self) -> Vec<(Entry, Option<usize>)> {
        let open = self.unfolded.as_ref();
        self.items()
            .into_iter()
            .flat_map(|entry| {
                let presets = open.filter(|u| entry == Entry::Fx(u.fx)).map_or(0, |u| u.rows.len());
                std::iter::once((entry, None)).chain((0..presets).map(move |p| (entry, Some(p))))
            })
            .collect()
    }

    /// The cursor onto drawn row `row` of [`Self::rows`].
    pub(super) fn stand_on(&mut self, (entry, preset): (Entry, Option<usize>)) {
        self.cursor = catalog::index_of(entry);
        if let Some(open) = self.unfolded.as_mut() {
            open.at = preset.filter(|_| entry == Entry::Fx(open.fx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_reverb() -> FxMenu {
        let mut menu = FxMenu::new();
        menu.open_at_top();
        menu.point_at(Entry::Fx(FxType::Reverb));
        menu
    }

    /// `w` opens the reverb's presets, the player's first; j/k walk them,
    /// the effect's own row and on past them, and they stay open below
    /// until `w` on them folds them.
    #[test]
    fn open_walk_and_fold() {
        let mut menu = on_reverb();
        assert_eq!(menu.can_unfold(), Some(FxType::Reverb));
        let rows = rows_of(FxType::Reverb, vec!["my hall".into()]);
        assert_eq!(rows[0].1, Resolved::EffectPreset(FxType::Reverb, "my hall".into()));
        assert_eq!(rows[1].1, Resolved::EffectFactory(FxType::Reverb, 0));
        let count = rows.len();
        let row = menu.row().unwrap();
        menu.unfold(FxType::Reverb, rows);
        assert_eq!(menu.preset().map(|p| p.0.as_str()), Some("my hall"));
        assert_eq!(menu.row(), Some(row + 1));
        menu.step(-1);
        assert_eq!(menu.preset(), None, "k from the first preset is the effect's own row");
        assert_eq!(menu.row(), Some(row));
        menu.step(count as isize);
        assert_eq!(menu.preset().map(|p| p.0.as_str()), Some("spring"));
        menu.step(1);
        assert_ne!(menu.entry(), Entry::Fx(FxType::Reverb), "j past the last preset stayed on the reverb");
        assert_eq!(menu.row(), Some(row + count + 1));
        assert!(menu.unfolded.is_some());
        assert!(!menu.fold(), "w off the reverb folded it");
        menu.step(-1);
        assert_eq!(menu.preset().map(|p| p.0.as_str()), Some("spring"), "k back lands on the last preset");
        assert!(menu.fold());
        assert_eq!((menu.entry(), menu.row()), (Entry::Fx(FxType::Reverb), Some(row)));
    }

    /// A search, a section or a close folds it.
    #[test]
    fn folding() {
        let mut menu = on_reverb();
        menu.unfold(FxType::Reverb, rows_of(FxType::Reverb, Vec::new()));
        menu.start_filter();
        assert!(menu.unfolded.is_none());
        menu.clear_filter();
        menu.point_at(Entry::Fx(FxType::Reverb));
        menu.unfold(FxType::Reverb, rows_of(FxType::Reverb, Vec::new()));
        menu.close();
        assert!(menu.unfolded.is_none());
    }
}
