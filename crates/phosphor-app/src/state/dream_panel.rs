//! The Dream Synth's panel, UI-free: the library it browses, where the
//! cursor is, what a learn is waiting for, and the copy and paste.
//!
//! Rows top to bottom: the bank row, the patch row, then one row a layer
//! and a last "+ layer" row while the patch has room. `j`/`k` walk them;
//! on the layer rows `h`/`l` walk the columns until Enter holds one.
//! What a key does to the song — and its undo, and the library — is the
//! front end's, which has the engine.

use crate::dream::column::Column;
use crate::dream::library::{Bank, Library};
use crate::dream::snapshot::DreamTrack;
use crate::dream::{Layer, Patch};

/// A row of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Row {
    Bank,
    #[default]
    Patch,
    /// A layer, by its place; one past the last is the "+ layer" row.
    Layer(usize),
}

/// What `r` is waiting to hear from the keyboard, for layer `layer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learn {
    /// The lowest key, then the highest.
    Keys { layer: usize, low: Option<u8> },
    /// The softest hit, then the hardest.
    Vel { layer: usize, low: Option<u8> },
    /// The key the zone's lowest key should sound.
    Plays { layer: usize },
}

/// What a "… y/n" is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Bank(String),
    Patch(String),
    Layer(usize),
    /// `W`: the song's copy over the library's.
    SaveOver,
}

/// The panel's state, and the library it shows.
#[derive(Debug, Default)]
pub struct DreamPanel {
    /// The banks on this computer.
    pub library: Library,
    pub row: Row,
    pub column: Column,
    /// Whether the column under the cursor is held for h/l to turn.
    pub held: bool,
    /// The bank the bank row stands on.
    pub bank: usize,
    pub learn: Option<Learn>,
    pub pending: Option<Pending>,
    /// What `y` copied, for `p`.
    pub copied_layer: Option<Layer>,
    pub copied_patch: Option<Patch>,
    pub copied_bank: Option<Bank>,
    /// The track the bank row last followed: a panel opened on another
    /// Dream track stands on that track's bank (see [`DreamPanel::follow`]).
    pub followed: Option<usize>,
    /// The hardware layer whose settings are open in place of the table:
    /// the external synth's own rows, and its port list.
    pub hardware: Option<usize>,
    /// A controller's bank select (CC 0), waiting for the program change
    /// that picks a patch in that bank, as the MIDI standard has it.
    pub bank_select: Option<u8>,
    /// The performance view (`v`): the patch's name large, the ones either
    /// side of it, and the keyboard with every zone labelled.
    pub stage: bool,
    /// The layer whose own effects and sends have the track's rack, while
    /// they do (see [`crate::dream::rack`]).
    pub rack: Option<crate::dream::rack::LayerRack>,
    /// What an undo or a redo of a Dream step has to say in place of the
    /// step's name — a bank made again, a patch changed elsewhere — until
    /// the status bar says it.
    pub note: Option<String>,
}

impl DreamPanel {
    /// The panel over `library`.
    #[must_use]
    pub fn new(library: Library) -> Self {
        Self { library, ..Self::default() }
    }

    /// Stand the bank row on the bank `dream`'s patch is in, when the
    /// library has it — what the panel does when it opens on a track.
    pub fn follow(&mut self, track: usize, dream: &DreamTrack) {
        if self.followed == Some(track) {
            return;
        }
        self.followed = Some(track);
        self.held = false;
        self.learn = None;
        self.hardware = None;
        if let Some(at) = dream.patch.as_ref().and_then(|p| self.library.find(&p.id)) {
            self.bank = at.bank;
        }
        self.bank = self.bank.min(self.library.banks().len().saturating_sub(1));
    }

    /// The bank the bank row stands on.
    #[must_use]
    pub fn bank(&self) -> Option<&Bank> {
        self.library.banks().get(self.bank)
    }

    /// One row down (or up), across the layers of a patch of `layers` and
    /// its "+ layer" row while it has room. Moving lets go of a held cell.
    pub fn step_row(&mut self, down: bool, layers: usize) {
        let last = if layers < crate::dream::MAX_LAYERS { layers } else { layers.saturating_sub(1) };
        self.row = match (self.row, down) {
            (Row::Bank, true) => Row::Patch,
            (Row::Bank, false) => Row::Bank,
            (Row::Patch, true) => Row::Layer(0),
            (Row::Patch, false) => Row::Bank,
            (Row::Layer(0), false) => Row::Patch,
            (Row::Layer(n), false) => Row::Layer(n - 1),
            (Row::Layer(n), true) => Row::Layer((n + 1).min(last)),
        };
        self.held = false;
    }

    /// The layer the cursor is on, when it is on one the patch has.
    #[must_use]
    pub fn layer(&self, layers: usize) -> Option<usize> {
        match self.row {
            Row::Layer(n) if n < layers => Some(n),
            _ => None,
        }
    }

    /// Keep the cursor on a row that exists after the patch changed.
    pub fn clamp(&mut self, layers: usize) {
        if let Row::Layer(n) = self.row {
            let last = if layers < crate::dream::MAX_LAYERS { layers } else { layers.saturating_sub(1) };
            self.row = Row::Layer(n.min(last));
        }
        self.bank = self.bank.min(self.library.banks().len().saturating_sub(1));
    }

    /// The hint bar's keys for where the cursor is, the everyday ones
    /// first so a narrow bar keeps them. `newer` puts `U` in front: the
    /// library has a newer version of the song's patch.
    #[must_use]
    /// `cramped` when the table shows only some of its columns, the rest
    /// brought into view by h/l.
    pub fn keys(&self, newer: bool, cramped: bool) -> Vec<(&'static str, &'static str)> {
        if self.learn.is_some() {
            return vec![("keys", "play the answer"), ("esc", "cancel")];
        }
        if self.stage {
            return vec![("hl", "patch"), ("jk", "bank"), ("1-4", "hold"), ("*", "star"), ("v", "panel"), ("esc", "back")];
        }
        if self.held {
            return self.column.held_keys().to_vec();
        }
        let mut keys = if newer { vec![("U", "take library's"), ("W", "save over")] } else { Vec::new() };
        // What Enter does on the cell under the cursor.
        let enter = match self.column {
            Column::Sound => "sound",
            Column::Ped | Column::Hold => "toggle",
            Column::Fx => "effects",
            _ => "hold",
        };
        if matches!(self.row, Row::Layer(_)) {
            keys.extend([("hl", if cramped { "more columns" } else { "column" }), ("enter", enter)]);
        }
        keys.extend_from_slice(match self.row {
            Row::Bank => &[("hl", "bank"), ("a", "new"), ("n", "name"), ("d", "delete"), ("y/p", "copy"), ("J/K", "order")][..],
            Row::Patch => &[("hl", "patch"), ("*", "star"), ("a", "new"), ("n", "name"), ("d", "delete"), ("y/p", "copy"), ("J/K", "order")][..],
            Row::Layer(_) => &[("a", "layer"), ("r", "learn"), ("m", "mute"), ("d", "delete"), ("y/p", "copy")][..],
        });
        keys.extend([("[]", "patch"), ("v", "stage"), ("jk", "row"), ("esc", "back")]);
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_walk_bank_patch_layers_and_the_add_row() {
        let mut p = DreamPanel::default();
        p.step_row(false, 2);
        assert_eq!(p.row, Row::Bank);
        for _ in 0..5 {
            p.step_row(true, 2);
        }
        assert_eq!(p.row, Row::Layer(2), "the + layer row is the last");
        assert_eq!(p.layer(2), None);
        p.step_row(true, crate::dream::MAX_LAYERS);
        assert_eq!(p.row, Row::Layer(3), "a full patch has no + layer row");
        p.clamp(1);
        assert_eq!(p.row, Row::Layer(1));
    }
}
