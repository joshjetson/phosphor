//! What an instrument's controls are called, in panel order — one answer
//! for every reader.
//!
//! The panel draws these, MIDI learn labels its targets with them, the deck
//! names its knobs from them and a preset's layout fingerprint is hashed
//! from them. They used to be written out twice, once here and once in the
//! terminal front end, and two lists of names is one list that eventually
//! forgets an instrument.
//!
//! A built-in's names are constants compiled into its DSP module. A plugin's
//! are whatever it reported when it was built, held by the registry in
//! [`crate::plugins`]; [`Names`] lends either without copying a string, so
//! the panel can ask every frame.

use std::sync::Arc;

use crate::state::InstrumentType;

/// An instrument's control names, borrowed from wherever they live.
#[derive(Debug, Clone)]
pub enum Names {
    Builtin(&'static [&'static str]),
    Plugin(Arc<[String]>),
}

impl Names {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Builtin(names) => names.len(),
            Self::Plugin(names) => names.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The name of control `index`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&str> {
        match self {
            Self::Builtin(names) => names.get(index).copied(),
            Self::Plugin(names) => names.get(index).map(String::as_str),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.len()).filter_map(|i| self.get(i))
    }
}

/// The parameter names for an instrument, in panel order.
///
/// The sampler's flat panel is only its globals — level and velocity
/// depth. Everything per-pad travels outside the parameter system, the
/// way the sequencer's patterns do. A plugin that has not been built yet
/// this run has no names to give, and nor has a missing one.
#[must_use]
pub fn param_names(instrument: InstrumentType) -> Names {
    Names::Builtin(match instrument {
        InstrumentType::Synth => &phosphor_dsp::synth::PARAM_NAMES,
        InstrumentType::Sampler => &phosphor_dsp::sampler::PARAM_NAMES,
        InstrumentType::DrumRack => &phosphor_dsp::drum_rack::PARAM_NAMES,
        InstrumentType::DX7 => &phosphor_dsp::dx7::PARAM_NAMES,
        InstrumentType::Jupiter8 => &phosphor_dsp::jupiter::PARAM_NAMES,
        InstrumentType::Odyssey => &phosphor_dsp::odyssey::PARAM_NAMES,
        InstrumentType::Juno60 => &phosphor_dsp::juno::PARAM_NAMES,
        InstrumentType::Rhodes => &phosphor_dsp::rhodes::PARAM_NAMES,
        InstrumentType::LittlePhatty => &phosphor_dsp::phatty::PARAM_NAMES,
        InstrumentType::Prophet6 => &phosphor_dsp::prophet6::PARAM_NAMES,
        InstrumentType::Teo5 => &phosphor_dsp::teo5::PARAM_NAMES,
        // Nothing to save: a sequencer track's presets are its child's, and
        // its own settings are pattern data in the session.
        InstrumentType::Sequencer => &[],
        InstrumentType::Plugin(id) => {
            return crate::plugins::layout(id)
                .map_or(Names::Builtin(&[]), |layout| Names::Plugin(Arc::clone(&layout.names)));
        }
    })
}

/// The names a panel draws for `instrument`: [`param_names`], except that a
/// panel with no instrument behind it — or a sequencer, whose panel is its
/// child's — reads as the phosphor synth's, since it also has no values of
/// its own to draw under them.
#[must_use]
pub fn panel_names(instrument: Option<InstrumentType>) -> Names {
    match instrument {
        Some(instrument) if !instrument.is_sequencer() => param_names(instrument),
        _ => Names::Builtin(&phosphor_dsp::synth::PARAM_NAMES),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel's names and the saved layout's are one list: the panel used
    /// to keep a copy of its own.
    #[test]
    fn the_panel_and_the_presets_read_the_same_names() {
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            assert_eq!(
                panel_names(Some(instrument)).iter().collect::<Vec<_>>(),
                param_names(instrument).iter().collect::<Vec<_>>(),
                "{}",
                instrument.label(),
            );
        }
        assert_eq!(panel_names(None).len(), phosphor_dsp::synth::PARAM_NAMES.len());
    }

    #[test]
    fn a_plugin_reads_the_names_it_reported() {
        use crate::plugins::{intern, set_layout, Layout, Origin, Param};
        let id = intern(Origin::Unknown("test-names-plugin".into()));
        assert!(param_names(InstrumentType::Plugin(id)).is_empty(), "nothing reported yet");
        let param = |name: &str| Param { id: 0, name: name.into(), min: 0.0, max: 1.0, default: 0.0, steps: 0, modulatable: false };
        set_layout(id, Layout::new(vec![param("cutoff"), param("res")]));
        let names = param_names(InstrumentType::Plugin(id));
        assert_eq!(names.iter().collect::<Vec<_>>(), ["cutoff", "res"]);
    }
}
