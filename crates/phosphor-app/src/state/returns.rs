//! The returns as the player sees them: which rows they are, the letter
//! each wears and what each is called.
//!
//! A return is addressed by its slot ([`ReturnSlot`]), which never changes
//! while it lives, so a send always feeds the return it was turned up on.
//! Its *letter* is its place among the returns in the track list, A for the
//! first, as Ableton letters them: delete B and C becomes B. Everything that
//! shows a letter asks here, so the row, the send cells, the hint bar and
//! the sends block can never disagree about which return is "B".

use phosphor_core::fx::ReturnSlot;

use super::NavState;

impl NavState {
    /// Every return, in the order its rows stand: the row's index and the
    /// return's slot.
    pub fn returns(&self) -> impl Iterator<Item = (usize, ReturnSlot)> + '_ {
        self.tracks.iter().enumerate().filter_map(|(row, t)| Some((row, t.return_slot()?)))
    }

    /// The return in place `place` — 0 is the one lettered A — if there are
    /// that many.
    #[must_use]
    pub fn return_at_place(&self, place: usize) -> Option<ReturnSlot> {
        self.returns().nth(place).map(|(_, slot)| slot)
    }

    /// Where the return in `slot` stands among the returns, A being 0.
    #[must_use]
    pub fn return_place(&self, slot: ReturnSlot) -> Option<usize> {
        self.returns().position(|(_, s)| s == slot)
    }

    /// The row the return in `slot` is.
    #[must_use]
    pub fn return_row(&self, slot: ReturnSlot) -> Option<usize> {
        self.returns().find(|&(_, s)| s == slot).map(|(row, _)| row)
    }

    /// The letter the return in `slot` wears: its place, A for the first.
    #[must_use]
    pub fn return_letter(&self, slot: ReturnSlot) -> Option<char> {
        self.return_place(slot).map(place_letter)
    }

    /// What the return in `slot` is called on the screen: see
    /// [`crate::fx::bus_label`].
    #[must_use]
    pub fn return_name(&self, slot: ReturnSlot) -> Option<String> {
        let row = self.return_row(slot)?;
        Some(crate::fx::bus_label(&self.tracks[row].fx_chain, self.return_letter(slot)?).into_owned())
    }

    /// What row `row` is called where it is named: a track or a group by
    /// its own name, a return by what is in it, the master as the master.
    #[must_use]
    pub fn strip_name(&self, row: usize) -> String {
        let Some(track) = self.tracks.get(row) else { return String::new() };
        match track.return_slot() {
            Some(slot) => self.return_name(slot).unwrap_or_default(),
            None if track.is_master() => "master".into(),
            None => track.name.clone(),
        }
    }

    /// The letter row `row` wears at its left: a track's place among the
    /// tracks, a return's among the returns — so "send A" and the row
    /// lettered A are the same A — and M for the master.
    #[must_use]
    pub fn row_letter(&self, row: usize) -> char {
        match self.tracks.get(row).map(|t| (t.return_slot(), t.is_master())) {
            Some((Some(slot), _)) => self.return_letter(slot).unwrap_or('?'),
            Some((None, true)) => 'M',
            _ => place_letter(row),
        }
    }
}

/// The letter of place `place` among the returns: A, B, C…
#[must_use]
pub fn place_letter(place: usize) -> char {
    char::from(b'A' + (place % 26) as u8)
}

/// A return slot's own letter, A for the first: what a saved key — a
/// learned knob, an LFO — names it by. Not the letter the screen shows,
/// which is the return's place among the live ones.
#[must_use]
pub fn slot_letter(slot: ReturnSlot) -> char {
    place_letter(slot.index())
}
