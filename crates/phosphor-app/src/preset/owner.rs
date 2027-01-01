//! Whose bank a preset is in: an instrument's, or a built-in effect's.
//!
//! One bank format for both, because a preset is the same thing on either —
//! a named block of controls, refused when the block no longer fits — and
//! two formats would be two sets of rules that drift apart. What differs is
//! said here and nowhere else: the file a bank is kept in, the names its
//! layout fingerprint is made from, and whether its selectors need storing
//! by position.
//!
//! An effect's controls are stored in their own units, so a selector on one
//! — a reverb's mode, a delay's sync — is already its position, and nothing
//! moves when a list grows. An instrument's are normalised fractions, which
//! is why its presets carry [`super::Preset::discrete`] beside them.

use std::borrow::Cow;

use crate::session::{instrument_key, SessionSelector};
use crate::state::{FxType, InstrumentType};

/// What a bank of presets belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Instrument(InstrumentType),
    /// A built-in effect. A plugin effect keeps its sounds in its own
    /// preset system, and is never given a bank here.
    Effect(FxType),
}

impl From<InstrumentType> for Owner {
    fn from(instrument: InstrumentType) -> Self {
        Self::Instrument(instrument)
    }
}

impl From<FxType> for Owner {
    fn from(fx: FxType) -> Self {
        Self::Effect(fx)
    }
}

/// What an effect's bank is filed under: `fx-` and the effect's session
/// key, so it can never take an instrument's file name.
const EFFECT_PREFIX: &str = "fx-";

impl Owner {
    /// What the bank and its presets are filed under.
    pub(super) fn key(self) -> Cow<'static, str> {
        match self {
            Self::Instrument(instrument) => bank_key(instrument),
            Self::Effect(fx) => format!("{EFFECT_PREFIX}{}", fx.key()).into(),
        }
    }

    /// A fingerprint of the layout a preset's block was saved against —
    /// see [`super::layout_fingerprint`], whose reasoning holds for an
    /// effect's controls as it does for an instrument's.
    pub(super) fn layout(self) -> String {
        match self {
            Self::Instrument(instrument) => super::layout_fingerprint(instrument),
            Self::Effect(fx) => {
                let names = (0..).map_while(|i| crate::fx::param_info(fx, i)).map(|p| p.name);
                fingerprint(names)
            }
        }
    }

    /// Where the block's selectors point, by position, for the file.
    pub(super) fn selectors_of(self, params: &[f32]) -> Vec<SessionSelector> {
        match self {
            Self::Instrument(instrument) => crate::session::selectors_of(instrument, params),
            // Already positions: see the module's note.
            Self::Effect(_) => Vec::new(),
        }
    }

    /// The block with its selectors put back, and any that could not be;
    /// then a retired drum kit swapped for its stand-in.
    pub(super) fn restore(
        self,
        params: &mut [f32],
        stored: &[SessionSelector],
    ) -> (Vec<(usize, usize, usize)>, Option<&'static str>) {
        match self {
            Self::Instrument(instrument) => {
                let clamped = crate::session::apply_selectors(instrument, params, stored);
                (clamped, crate::discrete::retire(instrument, params))
            }
            Self::Effect(_) => (Vec::new(), None),
        }
    }
}

/// FNV-1a over the names, each closed by a byte no name holds, so
/// `["ab", "c"]` does not hash as `["a", "bc"]`.
pub(super) fn fingerprint<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut hash = phosphor_plugin::fnv::Fnv1a::new();
    for name in names {
        hash.eat(name.as_bytes());
        hash.eat(&[0xff]);
    }
    format!("{:016x}", hash.finish())
}

/// What an instrument's bank is filed under: its session key, except that
/// every plugin has a bank of its own — they all share the key `plugin` in
/// a session, where their own block names them, and one plugin's panel
/// loaded into another's is a wrong sound with nothing to say so. Named by
/// standard and id, made safe for a file name.
fn bank_key(instrument: InstrumentType) -> Cow<'static, str> {
    match instrument.plugin().and_then(crate::plugins::plugin_ref) {
        Some(plugin) => {
            let id: String = plugin
                .id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
                .collect();
            format!("plugin-{}-{id}", plugin.format.key()).into()
        }
        None => instrument_key(instrument),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in effect has a file of its own, apart from every
    /// instrument's, and a layout made from its own controls.
    #[test]
    fn effects_are_filed_apart() {
        let instruments: Vec<_> = InstrumentType::ALL.iter().map(|&i| Owner::from(i).key()).collect();
        let mut seen = Vec::new();
        for &fx in FxType::ALL {
            let key = Owner::from(fx).key();
            assert!(!instruments.contains(&key), "{fx:?} shares a file with an instrument");
            assert!(!seen.contains(&key), "{fx:?} shares a file with another effect");
            seen.push(key);
        }
        assert_eq!(Owner::from(FxType::Reverb).key(), "fx-reverb");
        assert_ne!(Owner::from(FxType::Reverb).layout(), Owner::from(FxType::Delay).layout());
    }

    /// An effect's preset round-trips through its own file bit for bit,
    /// with no selectors stored, and is refused by another effect and by a
    /// block of another length.
    #[test]
    fn an_effect_preset_round_trips_and_is_refused_elsewhere() {
        use super::super::{load_bank, save_bank, PresetError, PresetFile};
        let dir = crate::paths::ScratchDir::new("phosphor-preset-effect");
        let mut params = crate::fx::default_params(FxType::Reverb);
        params[phosphor_dsp::fx::reverb::PARAM_DECAY_S] = 3.217;
        let mut bank = PresetFile::new(FxType::Reverb);
        bank.store("hall", FxType::Reverb, &params).unwrap();
        assert!(bank.presets[0].discrete.is_empty());
        save_bank(&dir, FxType::Reverb, &bank).unwrap();
        assert!(dir.join("fx-reverb.json").exists());
        let back = load_bank(&dir, FxType::Reverb).unwrap();
        let loaded = back.params_named("hall", FxType::Reverb, params.len()).unwrap().unwrap();
        assert_eq!(loaded.params, params);
        assert!(!loaded.legacy_selectors && loaded.clamped.is_empty());
        let wrong = back.params_named("hall", FxType::Delay, params.len()).unwrap();
        assert!(matches!(wrong, Err(PresetError::WrongInstrument { .. })), "{wrong:?}");
        let short = back.params_named("hall", FxType::Reverb, params.len() - 1).unwrap();
        assert!(matches!(short, Err(PresetError::ParamCountMismatch { .. })), "{short:?}");
    }
}
