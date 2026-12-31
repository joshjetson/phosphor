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
        InstrumentType::Juno106 => &phosphor_dsp::juno::j106::PARAM_NAMES,
        InstrumentType::Rhodes => &phosphor_dsp::rhodes::PARAM_NAMES,
        InstrumentType::LittlePhatty => &phosphor_dsp::phatty::PARAM_NAMES,
        InstrumentType::Prophet6 => &phosphor_dsp::prophet6::PARAM_NAMES,
        InstrumentType::Teo5 => &phosphor_dsp::teo5::PARAM_NAMES,
        InstrumentType::B3 => &phosphor_dsp::organ::PARAM_NAMES,
        InstrumentType::Cs80 => &phosphor_dsp::cs80::PARAM_NAMES,
        InstrumentType::Wavetable => &phosphor_dsp::wavetable::PARAM_NAMES,
        // Nothing to save: a sequencer track's presets are its child's, and
        // its own settings are pattern data in the session.
        InstrumentType::Sequencer | InstrumentType::External => &[],
        // Each layer's zone and mix: the host's own controls.
        InstrumentType::Dream => &phosphor_core::dream::NAMES,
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

/// What control `index` of `instrument`, set to `values`, is called where a
/// player reads it — the panel, the deck's knobs, an LFO, the bottom bar's
/// word on a turned knob. The instrument's own name, except on a drum kit
/// laid out by family, where a strip is named for the family it mixes:
/// `kick lvl`, not the `bd level` of a machine the kit is not. Eight cells
/// at most, as every panel name is. `None` past the end of the names.
#[must_use]
pub fn control_name(instrument: InstrumentType, values: &[f32], index: usize) -> Option<String> {
    use phosphor_dsp::drum_rack::{DrumKit, P_KIT};
    let names = param_names(instrument);
    let name = names.get(index)?;
    // A program control says where in its bank the program is.
    if let Some(program) = crate::program_bank::name(instrument, values, index) {
        return Some(program);
    }
    if instrument != InstrumentType::DrumRack {
        return Some(name.to_string());
    }
    let kit = DrumKit::from_param(values.get(P_KIT).copied().unwrap_or(0.0));
    let Some(family) = kit.strip_family(index) else { return Some(name.to_string()) };
    let control = match name.split_once(' ').map_or(name, |(_, control)| control) {
        "level" => "lvl",
        "tune" => "tun",
        "tone" => "ton",
        "attk" => "atk",
        "decay" => "dcy",
        "snap" => "snp",
        other => other,
    };
    let family: String = family.chars().take(4).collect();
    Some(format!("{family} {control}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kit laid out by family names its strips by family; a machine and
    /// every other instrument keep the names they always had.
    #[test]
    fn a_family_kit_names_its_strips_by_family() {
        use phosphor_dsp::drum_rack::{DrumKit, PARAM_COUNT, PARAM_DEFAULTS, P_BD_LEVEL, P_KIT, P_LT_LEVEL, P_OH_DECAY};
        let mut values = PARAM_DEFAULTS.to_vec();
        values[P_KIT] = phosphor_dsp::drum_rack::kit_knob(DrumKit::KitPlatinum.index());
        let name = |values: &[f32], i| control_name(InstrumentType::DrumRack, values, i);
        assert_eq!(name(&values, P_BD_LEVEL).as_deref(), Some("kick lvl"));
        assert_eq!(name(&values, P_OH_DECAY).as_deref(), Some("open dcy"));
        assert_eq!(name(&values, P_LT_LEVEL).as_deref(), Some("lt level"), "no toms: the machine's name");
        assert_eq!(name(&PARAM_DEFAULTS, P_BD_LEVEL).as_deref(), Some("bd level"), "the 808 keeps its own");
        assert_eq!(name(&values, PARAM_COUNT), None);
        for i in 0..PARAM_COUNT {
            assert!(name(&values, i).unwrap().chars().count() <= 8);
        }
    }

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
