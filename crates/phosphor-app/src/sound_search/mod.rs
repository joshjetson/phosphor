//! The library: every sound in Phosphor in one list, found as it is typed —
//! Space then capital L.
//!
//! Every built-in instrument's factory and library patches, the drum kits,
//! the effects' named settings, the player's own presets and kits, and the
//! instruments themselves, installed plugins among them. The built-in part
//! is the same every run and is built once, the first time the library
//! opens ([`factory`]); the player's part is looked at again each time it
//! opens ([`own`]), so a preset saved a minute ago is in it — a bank file
//! read again only when it has been written since ([`PresetNames`]).
//!
//! A typed line is cut into words, and every word must meet the sound
//! somewhere — its name, its instrument, its bank, its tags — as a whole
//! word, the start of one, inside one, or with a typo ([`words`]). What
//! comes back is ranked by how it met ([`rank`]): the exact name first,
//! then names that start with the line, then whole words, then words
//! found inside others, then typos — those only while there are few better
//! answers. Inside a rank a match on the name beats one on the bank, then
//! a favourite and the track's own instrument come first.
//!
//! UI-free: the entries, the words and the ranking. The list, its cursor and
//! what is typed are [`crate::state::library_view`]'s; what Enter does is
//! the front end's.

mod catalog;
pub mod effects;
mod presets;
mod rank;
pub mod words;

use crate::sound_ref::{Resolved, SoundRef};
use crate::state::{FxType, InstrumentType};

pub use catalog::{factory, own, Factory, Own};
pub use presets::PresetNames;
pub use rank::{score, Query, Tier};
use words::Words;

/// What an entry puts on a track.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// An instrument, a patch, a preset or a kit — as a favourite names it.
    Sound(Resolved),
    /// Setting `index` of an effect's named settings ([`effects`]).
    Effect { fx: FxType, index: usize },
}

/// What kind of sound an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A built-in instrument's factory or library patch.
    Patch,
    /// A built-in drum kit.
    Kit,
    /// One of the player's presets.
    Preset,
    /// One of the player's drum kits.
    UserKit,
    /// One of the player's Dream Synth patches.
    Dream,
    /// A whole instrument, a plugin among them.
    Instrument,
    /// An effect's named setting.
    Effect,
}

impl Kind {
    /// The word a row says it is.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Kit => "kit",
            Self::Preset => "preset",
            Self::UserKit => "your kit",
            Self::Dream => "dream",
            Self::Instrument => "instrument",
            Self::Effect => "effect",
        }
    }

    /// Whether the player made it.
    #[must_use]
    pub fn is_own(self) -> bool {
        matches!(self, Self::Preset | Self::UserKit | Self::Dream)
    }
}

/// One sound the library lists.
#[derive(Debug, Clone)]
pub struct Entry {
    pub target: Target,
    pub kind: Kind,
    /// Its name, as its instrument's panel spells it, runs of spaces closed.
    pub name: String,
    /// The instrument it plays on, or the effect it is a setting of.
    pub owner: String,
    /// The bank or category it is filed in; empty where there is none.
    pub bank: String,
    /// The name a favourite keeps it by, where that is cheap to know now:
    /// everything but a factory patch, whose star is asked by its place
    /// ([`crate::favourites::Favourites::has_factory`]). `None` for an
    /// effect's setting too, which cannot be a favourite yet.
    pub sound: Option<SoundRef>,
    words: Words,
}

impl Entry {
    fn new(target: Target, kind: Kind, name: String, owner: String, bank: String, tags: &str) -> Self {
        let words = Words::new(&[
            (words::Field::Name, &name),
            (words::Field::Owner, &owner),
            (words::Field::Bank, &bank),
            (words::Field::Tag, tags),
        ]);
        let sound = match &target {
            Target::Sound(Resolved::Factory(..)) | Target::Effect { .. } => None,
            Target::Sound(Resolved::Instrument(i)) => SoundRef::instrument(*i),
            Target::Sound(Resolved::Preset(i, name)) => SoundRef::preset(*i, name),
            Target::Sound(Resolved::Kit(name)) => Some(SoundRef::Kit { name: name.clone() }),
            Target::Sound(Resolved::Track(track)) => Some(SoundRef::Track { track: *track }),
            Target::Sound(Resolved::Dream(id)) => {
                Some(SoundRef::Dream { patch: id.clone(), name: crate::sound_ref::Shown(name.clone()) })
            }
        };
        Self { target, kind, name, owner, bank, sound, words }
    }

    /// The instrument it plays on, when it plays one.
    #[must_use]
    pub fn instrument(&self) -> Option<InstrumentType> {
        match &self.target {
            Target::Sound(resolved) => resolved.instrument(),
            Target::Effect { .. } => None,
        }
    }

    /// Whether it is among what `scope` shows, `starred` saying whether it
    /// is a favourite.
    #[must_use]
    pub fn in_scope(&self, scope: Scope, starred: bool) -> bool {
        let drums = self.instrument() == Some(InstrumentType::DrumRack);
        match scope {
            Scope::All => true,
            Scope::Synths => !drums && matches!(self.kind, Kind::Patch | Kind::Preset | Kind::Dream),
            Scope::Drums => drums,
            Scope::Effects => self.kind == Kind::Effect,
            Scope::Instruments => self.kind == Kind::Instrument,
            Scope::Mine => self.kind.is_own(),
            Scope::Starred => starred,
        }
    }
}

/// What Tab narrows the list to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    All,
    Synths,
    Drums,
    Effects,
    Instruments,
    Mine,
    Starred,
}

impl Scope {
    pub const ALL: [Self; 7] =
        [Self::All, Self::Synths, Self::Drums, Self::Effects, Self::Instruments, Self::Mine, Self::Starred];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Synths => "synths",
            Self::Drums => "drums",
            Self::Effects => "effects",
            Self::Instruments => "instruments",
            Self::Mine => "mine",
            Self::Starred => "starred",
        }
    }

    /// The next scope along (`forward`) or the one before, coming round.
    #[must_use]
    pub fn step(self, forward: bool) -> Self {
        let at = Self::ALL.iter().position(|&s| s == self).unwrap_or(0);
        let n = Self::ALL.len();
        Self::ALL[if forward { (at + 1) % n } else { (at + n - 1) % n }]
    }
}
