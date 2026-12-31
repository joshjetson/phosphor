//! What the browser's answer is for, and everything that differs by it:
//! the door that opens it, the families it offers, the rows it lets
//! through and its title.

use super::{catalog, Column, Family, InstrumentModal, Item};
use crate::state::InstrumentType;

/// What the browser's answer is for.
///
/// One browser, three jobs, and the difference is in the type rather than
/// in a second menu that would drift out of step with the first: the
/// lists, the drawing and every key are the same, and only what Enter does
/// — and which families and rows are offered — differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstrumentPick {
    /// Space+a: the choice makes a track.
    #[default]
    NewTrack,
    /// `i` on a sampler pad: the choice is played live on the track and
    /// recorded onto the pad.
    PadSource { track_idx: usize, pad: usize },
    /// `a` on a Dream Synth's layer rows, or Enter on a layer's sound: the
    /// choice becomes a layer of the patch — a new one, or layer `slot`'s
    /// sound swapped in place, its zone and mix kept.
    DreamLayer { track_idx: usize, slot: Option<usize> },
}

impl InstrumentModal {
    /// Open to choose what a pad is recorded from: the synths and the
    /// kits, standing on what the pad remembers when it remembers one — or
    /// on Phosphor's own synth, the first row.
    pub fn open_for_pad(&mut self, track_idx: usize, pad: usize, current: Option<InstrumentType>) {
        let (family, row) = match current {
            Some(InstrumentType::DrumRack) => (Family::Drums, 0),
            Some(want) => (Family::Synths, catalog::synths().position(|i| i == want).unwrap_or(0)),
            None => (Family::Synths, 0),
        };
        self.open_for(InstrumentPick::PadSource { track_idx, pad }, current, family, row);
    }

    /// Open to choose a sound for a Dream patch's layer: on the favourites,
    /// the sounds the Dream Synth is made of.
    pub fn open_for_dream_layer(&mut self, track_idx: usize, slot: Option<usize>) {
        self.open_for(InstrumentPick::DreamLayer { track_idx, slot }, None, Family::Favourites, 0);
    }

    fn open_for(&mut self, target: InstrumentPick, remembered: Option<InstrumentType>, family: Family, row: usize) {
        self.open = true;
        self.target = target;
        self.remembered = remembered;
        self.filter = None;
        self.column = Column::List;
        self.family = family;
        self.cursor = row;
    }

    /// The families on offer: all of them for a new track; a pad is
    /// recorded from a synth or a kit; a layer is a favourite, a synth's
    /// sound, a kit, or a hardware synth from the track kinds.
    #[must_use]
    pub fn families(&self) -> &'static [Family] {
        match self.target {
            InstrumentPick::NewTrack => &Family::ALL,
            InstrumentPick::PadSource { .. } => &[Family::Synths, Family::Drums],
            InstrumentPick::DreamLayer { .. } => &[Family::Favourites, Family::Synths, Family::Drums, Family::Tracks],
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
            InstrumentPick::DreamLayer { slot: Some(slot), .. } => format!("a new sound for layer {}", slot + 1),
            InstrumentPick::DreamLayer { slot: None, .. } => "a sound for a new layer".to_string(),
        }
    }

    /// Whether this question can be answered with `item`: anything makes a
    /// track; a pad is recorded only from what makes a sound of its own; a
    /// Dream layer is a sound made from its panel alone, or a hardware
    /// synth. A kit of the player's samples is a track's sound only.
    #[must_use]
    pub fn offers(&self, item: Item) -> bool {
        let instrument = match item {
            Item::Pick(pick) => pick.instrument_type(),
            Item::Favourite(at) => self.favourite_row(at).and_then(|(_, instrument, _)| instrument),
            Item::UserKit(_) => return self.target == InstrumentPick::NewTrack,
            Item::Rescan | Item::Skipped(_) => None,
        };
        match self.target {
            InstrumentPick::NewTrack => true,
            InstrumentPick::PadSource { .. } => instrument.is_none_or(InstrumentType::is_recordable_source),
            InstrumentPick::DreamLayer { .. } => {
                instrument.is_some_and(|i| i == InstrumentType::External || crate::dream::can_layer(i))
            }
        }
    }
}
