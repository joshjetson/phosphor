//! The name a sound goes by when something outside the song keeps it: a
//! favourite now, a search result and a Dream Synth bank entry later — and
//! an effect's slot, which keeps the preset it was loaded from.
//!
//! Never a place in a list. A factory patch is kept as its instrument, the
//! bank it is in and its own name — `juno106 / A1 / Brass` — because banks
//! grow: the add browser once kept `juno60#12`, and a bank added in front
//! of the twelfth patch would have quietly made it another sound. A name
//! that is no longer in its bank finds nothing, which the player can see
//! (the row goes red) and act on, where a moved index plays the wrong
//! sound with nothing on screen to say so.
//!
//! A bank may repeat a name — two factory charts both called `Strings` — so
//! the identity carries which of them it is, counting from nought inside
//! the bank, and is absent from the file when it is the first.
//!
//! Instruments are named by the key a session stores them under
//! ([`crate::session::instrument_key`]), and a plugin by its format and id
//! (`plugin:clap:com.u-he.diva`), the way the recent plugins are kept.

use serde::{Deserialize, Serialize};

use crate::state::{FxType, InstrumentType};

/// What a stored instrument name begins with when it is a plugin.
const PLUGIN_PREFIX: &str = "plugin:";

/// One sound, by a name that survives banks growing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SoundRef {
    /// A whole instrument, on its first sound: an instrument row starred
    /// in the add browser.
    Instrument { synth: String },
    /// One factory patch.
    Factory {
        synth: String,
        /// The bank's name as the instrument's own panel shows it; empty
        /// for an instrument whose set is one list (the drum machines).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        bank: String,
        patch: String,
        /// Which of the bank's patches by this name, from nought.
        #[serde(default, skip_serializing_if = "is_zero")]
        repeat: usize,
    },
    /// One of the player's own presets, by the name it was saved under.
    Preset { synth: String, name: String },
    /// One of the player's own drum kits, by its name.
    Kit { name: String },
    /// A kind of track the add browser makes: an audio track, a group, a
    /// return.
    Track { track: TrackKind },
    /// One of a built-in effect's factory sounds — a named setting on its
    /// first row, or a factory preset — by its name, the effect by its
    /// session key ([`FxType::key`]).
    EffectFactory { effect: String, name: String },
    /// One of the player's own presets of a built-in effect.
    EffectPreset { effect: String, name: String },
    /// One of the player's Dream Synth patches, by its id — which no rename
    /// and no move to another bank changes — and the name it had when it
    /// was last seen, shown where the library no longer has it.
    Dream {
        patch: String,
        #[serde(default, skip_serializing_if = "Shown::is_empty")]
        name: Shown,
    },
}

/// A name kept beside an identity only to be shown: two of them are always
/// the same as far as the identity goes, so a patch renamed is still the
/// same favourite.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shown(pub String);

impl Shown {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl PartialEq for Shown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Shown {}

impl std::hash::Hash for Shown {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

/// The track kinds a favourite can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Audio,
    Group,
    Return,
}

impl TrackKind {
    /// What the browser calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio track",
            Self::Group => "Group",
            Self::Return => "Return track",
        }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// What a [`SoundRef`] names in this build — found by name, so a bank that
/// has grown still finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    Instrument(InstrumentType),
    /// The instrument, and the patch's place in its set as
    /// [`crate::factory::index_of`] counts it.
    Factory(InstrumentType, usize),
    /// Whether the preset is still in its bank is the bank file's to say.
    Preset(InstrumentType, String),
    /// Whether the kit is still in the library is the library's to say.
    Kit(String),
    Track(TrackKind),
    /// The effect, and the sound's place among its factory sounds
    /// ([`crate::sound_search::effects::of`]).
    EffectFactory(FxType, usize),
    /// Whether the preset is still in the effect's bank is the bank
    /// file's to say.
    EffectPreset(FxType, String),
    /// A Dream patch, by its id: whether the library still has it is the
    /// library's to say.
    Dream(String),
}

impl Resolved {
    /// The instrument it plays, when it plays one: a kit is the Drum Rack,
    /// a Dream patch the Dream Synth.
    #[must_use]
    pub fn instrument(&self) -> Option<InstrumentType> {
        match self {
            Self::Instrument(i) | Self::Factory(i, _) | Self::Preset(i, _) => Some(*i),
            Self::Kit(_) => Some(InstrumentType::DrumRack),
            Self::Dream(_) => Some(InstrumentType::Dream),
            Self::Track(_) | Self::EffectFactory(..) | Self::EffectPreset(..) => None,
        }
    }

    /// The effect it is a sound of, when it is one.
    #[must_use]
    pub fn effect(&self) -> Option<FxType> {
        match self {
            Self::EffectFactory(fx, _) | Self::EffectPreset(fx, _) => Some(*fx),
            _ => None,
        }
    }
}

/// How an instrument is named in a [`SoundRef`]: its session key, or a
/// plugin's format and id. `None` for a plugin this run cannot name.
#[must_use]
pub fn synth_key(instrument: InstrumentType) -> Option<String> {
    match instrument {
        InstrumentType::Plugin(id) => Some(format!("{PLUGIN_PREFIX}{}", crate::plugins::recent::key_of(id)?)),
        other => Some(crate::session::instrument_key(other).into_owned()),
    }
}

/// The instrument a [`synth_key`] names — found whether or not a plugin is
/// installed today; the caller asks that.
#[must_use]
pub fn synth_of(key: &str) -> Option<InstrumentType> {
    match key.strip_prefix(PLUGIN_PREFIX) {
        Some(plugin) => crate::plugins::recent::from_key(plugin).map(InstrumentType::Plugin),
        None => crate::session::parse_instrument_type(key),
    }
}

/// The places of the bank factory patch `index` is in, and the bank's name:
/// the instrument's own banks where it has them, else its whole set as one
/// unnamed bank.
fn bank_around(instrument: InstrumentType, index: usize) -> (std::ops::Range<usize>, String) {
    if let Some(sizes) = crate::program_bank::banks(instrument) {
        let (bank, _) = crate::program_bank::locate(sizes, index);
        let start: usize = sizes[..bank].iter().sum();
        return (start..start + sizes[bank], crate::program_bank::bank_name(instrument, bank));
    }
    let count = (0..).map_while(|i| crate::factory::name(instrument, i)).count();
    (0..count, String::new())
}

/// A factory patch's name as the identity keeps it: as the panel spells
/// it, without the padding some instruments' displays carry.
fn patch_name(instrument: InstrumentType, index: usize) -> Option<&'static str> {
    crate::factory::name(instrument, index).map(str::trim)
}

impl SoundRef {
    /// A whole instrument.
    #[must_use]
    pub fn instrument(instrument: InstrumentType) -> Option<Self> {
        Some(Self::Instrument { synth: synth_key(instrument)? })
    }

    /// Factory patch `index` of `instrument`, or `None` past the end of its
    /// set.
    #[must_use]
    pub fn factory(instrument: InstrumentType, index: usize) -> Option<Self> {
        let patch = patch_name(instrument, index)?;
        let (bank, bank_name) = bank_around(instrument, index);
        let repeat = (bank.start..index).filter(|&i| patch_name(instrument, i) == Some(patch)).count();
        Some(Self::Factory { synth: synth_key(instrument)?, bank: bank_name, patch: patch.to_string(), repeat })
    }

    /// One of the player's presets for `instrument`.
    #[must_use]
    pub fn preset(instrument: InstrumentType, name: &str) -> Option<Self> {
        Some(Self::Preset { synth: synth_key(instrument)?, name: name.trim().to_string() })
    }

    /// Whether it is a kind of sound Phosphor 0.3.192 and older cannot
    /// read — an effect's sound, a Dream patch: kept where those builds
    /// never look (see `crate::favourites`). Every kind added from now on
    /// answers yes.
    #[must_use]
    pub fn newer_than_0_3_192(&self) -> bool {
        match self {
            Self::Instrument { .. } | Self::Factory { .. } | Self::Preset { .. } | Self::Kit { .. } | Self::Track { .. } => false,
            Self::EffectFactory { .. } | Self::EffectPreset { .. } | Self::Dream { .. } => true,
        }
    }

    /// A Dream patch, by its id, named as it is now.
    #[must_use]
    pub fn dream(patch: &crate::dream::Patch) -> Self {
        Self::Dream { patch: patch.id.clone(), name: Shown(patch.name.clone()) }
    }

    /// The name a favourite keeps `resolved` by — `None` for an instrument
    /// this run cannot name, or a factory sound past its bank's end.
    #[must_use]
    pub fn of(resolved: &Resolved) -> Option<Self> {
        match resolved {
            Resolved::Instrument(i) => Self::instrument(*i),
            Resolved::Factory(i, index) => Self::factory(*i, *index),
            Resolved::Preset(i, name) => Self::preset(*i, name),
            Resolved::Kit(name) => Some(Self::Kit { name: name.clone() }),
            Resolved::Track(track) => Some(Self::Track { track: *track }),
            Resolved::EffectFactory(fx, index) => Self::effect_factory(*fx, *index),
            Resolved::EffectPreset(fx, name) => Some(Self::effect_preset(*fx, name)),
            // Named for the list when it is found: a library entry knows
            // the patch's name (see `sound_search`).
            Resolved::Dream(id) => Some(Self::Dream { patch: id.clone(), name: Shown::default() }),
        }
    }

    /// Factory sound `index` of built-in effect `fx`, or `None` past the
    /// end of its sounds.
    #[must_use]
    pub fn effect_factory(fx: FxType, index: usize) -> Option<Self> {
        let sounds = crate::sound_search::effects::of(fx)?;
        let name = (index < sounds.count).then(|| (sounds.name)(index).0)?;
        Some(Self::EffectFactory { effect: fx.key().into_owned(), name: name.to_string() })
    }

    /// One of the player's presets of built-in effect `fx`.
    #[must_use]
    pub fn effect_preset(fx: FxType, name: &str) -> Self {
        Self::EffectPreset { effect: fx.key().into_owned(), name: name.trim().to_string() }
    }

    /// The instrument's key, where the sound has one.
    #[must_use]
    pub fn synth(&self) -> Option<&str> {
        match self {
            Self::Instrument { synth } | Self::Factory { synth, .. } | Self::Preset { synth, .. } => Some(synth),
            Self::Kit { .. } | Self::Track { .. } | Self::EffectFactory { .. } | Self::EffectPreset { .. } | Self::Dream { .. } => None,
        }
    }

    /// The effect's key, where the sound is an effect's.
    #[must_use]
    pub fn effect(&self) -> Option<&str> {
        match self {
            Self::EffectFactory { effect, .. } | Self::EffectPreset { effect, .. } => Some(effect),
            _ => None,
        }
    }

    /// What it names in this build, or `None` when its instrument is not
    /// one this build knows, or a factory patch is no longer in its bank.
    #[must_use]
    pub fn resolve(&self) -> Option<Resolved> {
        Some(match self {
            Self::Instrument { synth } => Resolved::Instrument(synth_of(synth)?),
            Self::Preset { synth, name } => Resolved::Preset(synth_of(synth)?, name.clone()),
            Self::Kit { name } => Resolved::Kit(name.clone()),
            Self::Track { track } => Resolved::Track(*track),
            Self::Dream { patch, .. } => Resolved::Dream(patch.clone()),
            Self::Factory { synth, bank, patch, repeat } => {
                let instrument = synth_of(synth)?;
                Resolved::Factory(instrument, factory_index(instrument, bank, patch, *repeat)?)
            }
            Self::EffectFactory { effect, name } => {
                let fx = FxType::from_key(effect)?;
                Resolved::EffectFactory(fx, crate::sound_search::effects::of(fx)?.find(name)?)
            }
            Self::EffectPreset { effect, name } => Resolved::EffectPreset(FxType::from_key(effect)?, name.clone()),
        })
    }

    /// The name a list shows for it.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Instrument { synth } => synth_of(synth).map_or_else(|| synth.clone(), |i| i.label().into_owned()),
            Self::Factory { patch, .. } => patch.clone(),
            Self::Preset { name, .. }
            | Self::Kit { name }
            | Self::EffectFactory { name, .. }
            | Self::EffectPreset { name, .. } => name.clone(),
            Self::Track { track } => track.label().to_string(),
            Self::Dream { name, .. } => name.0.clone(),
        }
    }
}

/// Where factory patch `patch` — the `repeat`th of that name in bank
/// `bank` — sits in `instrument`'s set now.
#[must_use]
pub fn factory_index(instrument: InstrumentType, bank: &str, patch: &str, repeat: usize) -> Option<usize> {
    let places = match crate::program_bank::banks(instrument) {
        Some(sizes) => {
            let at = (0..sizes.len()).position(|b| crate::program_bank::bank_name(instrument, b) == bank)?;
            let start: usize = sizes[..at].iter().sum();
            start..start + sizes[at]
        }
        None => bank_around(instrument, 0).0,
    };
    places.filter(|&i| patch_name(instrument, i) == Some(patch)).nth(repeat)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every factory patch of every instrument is named, and the name
    /// finds that patch again — the property everything kept by name rests
    /// on, over every bank, repeated names included.
    #[test]
    fn every_factory_patch_round_trips_by_name() {
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            let mut index = 0;
            while let Some(found) = SoundRef::factory(instrument, index) {
                assert_eq!(
                    found.resolve(),
                    Some(Resolved::Factory(instrument, index)),
                    "{instrument:?} {index}: {found:?}"
                );
                index += 1;
            }
            if instrument != InstrumentType::Sampler {
                assert!(index > 0, "{instrument:?} named no patches");
            }
        }
    }

    /// The case the identity exists for: a patch kept by name is found at
    /// its new place after a bank lands in front of it. Played out on the
    /// numbers: the same name and bank, looked for in a set where it sits
    /// further along, is found there — and a name no bank has finds
    /// nothing rather than something near it.
    #[test]
    fn a_name_not_a_place() {
        let i = InstrumentType::Juno106;
        let Some(SoundRef::Factory { bank, patch, repeat, .. }) = SoundRef::factory(i, 200) else { panic!() };
        assert_eq!(factory_index(i, &bank, &patch, repeat), Some(200));
        assert_eq!(factory_index(i, &bank, "no such patch", 0), None);
        assert_eq!(factory_index(i, "no such bank", &patch, 0), None);
    }

    /// A bank that repeats a name keeps the repeats apart.
    #[test]
    fn repeated_names_are_told_apart() {
        let mut seen = 0;
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            let mut index = 0;
            while let Some(found) = SoundRef::factory(instrument, index) {
                if let SoundRef::Factory { repeat, .. } = found {
                    seen += usize::from(repeat > 0);
                }
                index += 1;
            }
        }
        assert!(seen > 0, "no bank repeats a name, so this test proves nothing");
    }

    /// The file spelling: tagged, readable, the defaults left out.
    #[test]
    fn the_file_spelling() {
        let kit = SoundRef::factory(InstrumentType::DrumRack, 1).unwrap();
        assert_eq!(serde_json::to_string(&kit).unwrap(), r#"{"kind":"factory","synth":"drums","patch":"909"}"#);
        let preset = SoundRef::preset(InstrumentType::Juno60, " warm pad ").unwrap();
        assert_eq!(serde_json::to_string(&preset).unwrap(), r#"{"kind":"preset","synth":"juno60","name":"warm pad"}"#);
        let track = SoundRef::Track { track: TrackKind::Audio };
        assert_eq!(serde_json::to_string(&track).unwrap(), r#"{"kind":"track","track":"audio"}"#);
        for r in [kit, preset, track, SoundRef::instrument(InstrumentType::Cs80).unwrap()] {
            let back: SoundRef = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
            assert_eq!(back, r);
        }
    }

    /// Every effect's factory sound is named and found again by its name,
    /// and the player's effect preset keeps its effect and name.
    #[test]
    fn effect_sounds_round_trip_by_name() {
        let mut seen = 0;
        for effect in crate::sound_search::effects::all() {
            for index in 0..effect.count {
                let found = SoundRef::effect_factory(effect.fx, index).unwrap();
                assert_eq!(found.resolve(), Some(Resolved::EffectFactory(effect.fx, index)), "{found:?}");
                seen += 1;
            }
            assert_eq!(SoundRef::effect_factory(effect.fx, effect.count), None);
        }
        assert!(seen > 60, "{seen} effect sounds: a table went missing");
        let own = SoundRef::effect_preset(FxType::Reverb, " my hall ");
        assert_eq!(serde_json::to_string(&own).unwrap(), r#"{"kind":"effect_preset","effect":"reverb","name":"my hall"}"#);
        assert_eq!(own.resolve(), Some(Resolved::EffectPreset(FxType::Reverb, "my hall".into())));
        assert_eq!(SoundRef::of(&Resolved::EffectPreset(FxType::Reverb, "my hall".into())), Some(own));
        let gone = SoundRef::EffectFactory { effect: "reverb".into(), name: "no such room".into() };
        assert_eq!(gone.resolve(), None);
    }

    /// An instrument this build does not know resolves to nothing.
    #[test]
    fn an_unknown_instrument_resolves_to_nothing() {
        let r = SoundRef::Factory { synth: "theremin".into(), bank: String::new(), patch: "x".into(), repeat: 0 };
        assert_eq!(r.resolve(), None);
    }
}
