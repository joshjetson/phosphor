//! Every sound an instrument ships with, as the panel that loads it.
//!
//! The factory sets are spread over the instruments in four shapes: a patch
//! knob that carries the whole panel (the phosphor synth, Jupiter, the two
//! Junos, Odyssey, Rhodes, Phatty), a bank and a program that carry it together
//! (Prophet-6, TEO-5), a bank and a patch that pick a voice inside the plugin
//! and leave the panel alone (DX7), and a kit knob (the drum rack). This
//! walks all four the way a player does — through [`crate::discrete`]'s own
//! positions and [`crate::discrete::reload_panel_for_selector`] — so the list
//! is exactly what the panel can reach, and a bank that grows grows it.
//!
//! It exists for the tools that have to hear every one of them: the sound
//! fingerprint (`examples/fingerprint.rs`), which proves that a change made
//! for speed changed no sound, and the fade measurement
//! (`examples/tail_cost.rs`).

use crate::discrete;
use crate::state::InstrumentType;

/// One factory sound: where it lives on the selectors, and the whole panel.
#[derive(Debug, Clone, PartialEq)]
pub struct FactorySound {
    /// The selector positions that name it, counting from zero — `[bank,
    /// program]` for the two-knob banks, `[patch]` for the rest, and empty
    /// for an instrument with no factory set.
    pub position: Vec<usize>,
    /// Every control, as the instrument's panel holds them.
    pub params: Vec<f32>,
}

impl FactorySound {
    /// A name for reports: the instrument and the selector positions.
    #[must_use]
    pub fn name(&self, instrument: InstrumentType) -> String {
        let at: Vec<String> = self.position.iter().map(|p| format!("{p:03}")).collect();
        if at.is_empty() {
            instrument.label().to_string()
        } else {
            format!("{} {}", instrument.label(), at.join("/"))
        }
    }
}

/// The selectors that together name a factory sound, outermost first.
///
/// The bank comes first on the two-knob instruments so that the list reads
/// in the order the instrument's own manual numbers them.
///
/// A table rather than a list built per call: a track header asks it every
/// frame for the patch name it shows.
pub(crate) fn selectors(instrument: InstrumentType) -> &'static [usize] {
    use phosphor_dsp::{drum_rack, dx7, juno, jupiter, odyssey, phatty, prophet6, rhodes, synth, teo5};
    match instrument {
        InstrumentType::Synth => &[synth::P_PATCH],
        InstrumentType::Jupiter8 => &[jupiter::P_PATCH],
        InstrumentType::Juno60 => &[juno::P_PATCH],
        InstrumentType::Juno106 => &[juno::j106::P_PATCH],
        InstrumentType::Odyssey => &[odyssey::P_PATCH],
        InstrumentType::Rhodes => &[rhodes::P_PATCH],
        InstrumentType::LittlePhatty => &[phatty::P_PATCH],
        InstrumentType::B3 => &[phosphor_dsp::organ::P_PATCH],
        InstrumentType::Cs80 => &[phosphor_dsp::cs80::P_PATCH],
        InstrumentType::Wavetable => &[phosphor_dsp::wavetable::panel::P_PATCH],
        InstrumentType::Prophet6 => &[prophet6::P_BANK, prophet6::P_PROGRAM],
        InstrumentType::Teo5 => &[teo5::P_BANK, teo5::P_PROGRAM],
        InstrumentType::DX7 => &[dx7::P_BANK, dx7::P_PATCH],
        InstrumentType::DrumRack => &[drum_rack::P_KIT],
        // No factory set: the sampler plays what it is given, the sequencer
        // has no panel of its own, and a plugin's presets are its own.
        // An external synth's programs are the synth's own.
        InstrumentType::Sampler
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => &[],
    }
}

/// The control whose word names the sound a panel is on — the patch, the
/// program, the kit — for a line that says what a track is playing without
/// opening it. `None` for an instrument with no factory set.
#[must_use]
pub fn patch_selector(instrument: InstrumentType) -> Option<usize> {
    selectors(instrument).last().copied()
}

/// Every factory sound `instrument` has, in bank order. An instrument with
/// no factory set answers its default panel, once, so that every instrument
/// has at least one sound to play. The drum rack's retired kits are not
/// among them: their slots are kept, but nothing is left in them to hear.
#[must_use]
pub fn sounds(instrument: InstrumentType) -> Vec<FactorySound> {
    let defaults = crate::preset::defaults(instrument);
    let axes: Vec<(usize, Vec<f32>)> = selectors(instrument)
        .iter()
        .copied()
        .filter_map(|param| discrete::positions(instrument, param).map(|at| (param, at)))
        .collect();

    // Every combination of positions, the last selector turning fastest.
    let mut combos: Vec<Vec<usize>> = vec![Vec::new()];
    for (_, at) in &axes {
        combos = combos
            .into_iter()
            .flat_map(|prefix| {
                (0..at.len()).map(move |i| {
                    let mut next = prefix.clone();
                    next.push(i);
                    next
                })
            })
            .collect();
    }

    combos
        .into_iter()
        .map(|position| {
            let mut params = defaults.clone();
            for ((param, at), &i) in axes.iter().zip(&position) {
                params[*param] = at[i];
            }
            // The last selector stands for all of them: on the two-knob banks
            // the reload reads both from the panel either way.
            if let Some((param, _)) = axes.last() {
                discrete::reload_panel_for_selector(instrument, &mut params, *param);
            }
            FactorySound { position, params }
        })
        .filter(|sound| discrete::retired(instrument, &sound.params).is_none())
        .collect()
}

/// The one factory sound at `index` — its place in the bank, as [`index_of`]
/// reads it — without walking the rest of the bank: what the add browser
/// loads when a track is added on a chosen patch. `None` past the end, in
/// a retired kit's slot, and for an instrument with no factory set.
#[must_use]
pub fn sound(instrument: InstrumentType, index: usize) -> Option<FactorySound> {
    let mut params = crate::preset::defaults(instrument);
    let axes: Vec<(usize, Vec<f32>)> = selectors(instrument)
        .iter()
        .copied()
        .filter_map(|param| discrete::positions(instrument, param).map(|at| (param, at)))
        .collect();
    if axes.is_empty() {
        return None;
    }
    // The last selector turns fastest, as in the walk.
    let mut rest = index;
    let mut position = vec![0; axes.len()];
    for (slot, (_, at)) in axes.iter().enumerate().rev() {
        position[slot] = rest % at.len();
        rest /= at.len();
    }
    if rest > 0 {
        return None;
    }
    for ((param, at), &i) in axes.iter().zip(&position) {
        params[*param] = at[i];
    }
    if let Some((param, _)) = axes.last() {
        discrete::reload_panel_for_selector(instrument, &mut params, *param);
    }
    discrete::retired(instrument, &params).is_none().then_some(FactorySound { position, params })
}

/// The name the factory sound at `index` — its place in the bank, counting
/// every position of its selectors, as [`index_of`] reads it — goes by on
/// the instrument's own panel: `PIANO   1`, `FAT BASS`, `808`. `None` past
/// the end of the set, and for an instrument with none. A retired drum
/// kit's place keeps its name, and [`find`] finds no sound there.
///
/// The one lookup from a place in a bank to its name, so that anything
/// choosing a sound by name (the General MIDI table a MIDI file is read
/// through) asks the same banks the panel draws.
#[must_use]
pub fn name(instrument: InstrumentType, index: usize) -> Option<&'static str> {
    use phosphor_dsp::{drum_rack, dx7, juno, jupiter, odyssey, phatty, prophet6, rhodes, synth, teo5};
    match instrument {
        InstrumentType::Synth => synth::PATCH_NAMES.get(index).copied(),
        InstrumentType::Jupiter8 => jupiter::PATCH_NAMES.get(index).copied(),
        InstrumentType::Juno60 => juno::PATCH_NAMES.get(index).copied(),
        InstrumentType::Juno106 => juno::j106::PATCH_NAMES.get(index).copied(),
        InstrumentType::Odyssey => odyssey::PATCH_NAMES.get(index).copied(),
        InstrumentType::Rhodes => rhodes::PATCH_NAMES.get(index).copied(),
        InstrumentType::LittlePhatty => phatty::PATCH_NAMES.get(index).copied(),
        InstrumentType::B3 => phosphor_dsp::organ::PATCH_NAMES.get(index).copied(),
        InstrumentType::Cs80 => phosphor_dsp::cs80::PATCH_NAMES.get(index).copied(),
        InstrumentType::Wavetable => phosphor_dsp::wavetable::bank::PATCH_NAMES.get(index).copied(),
        InstrumentType::DrumRack => drum_rack::KIT_LABELS.get(index).copied(),
        InstrumentType::DX7 => (index < dx7::VOICE_COUNT).then(|| dx7::voice_name(index)),
        InstrumentType::Prophet6 => (index < prophet6::PROGRAM_COUNT).then(|| prophet6::program_name(index)),
        InstrumentType::Teo5 => (index < teo5::PROGRAM_COUNT).then(|| teo5::program_name(index)),
        InstrumentType::Sampler
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => None,
    }
}

/// The factory sound called `wanted`, exactly as the panel spells it —
/// the first of that name, where a bank repeats one.
#[must_use]
pub fn find(instrument: InstrumentType, wanted: &str) -> Option<FactorySound> {
    let index = (0..).map_while(|i| name(instrument, i)).position(|n| n == wanted)?;
    sounds(instrument).into_iter().find(|sound| index_of(instrument, &sound.params) == Some(index))
}

/// Which factory sound a panel's selectors point at, as its place in the
/// bank — the inverse of the walk, read off the panel the way the
/// instrument reads its own knobs. `None` for an instrument with no set.
#[must_use]
pub fn index_of(instrument: InstrumentType, params: &[f32]) -> Option<usize> {
    let mut index = None;
    for &param in selectors(instrument) {
        let at = discrete::positions(instrument, param)?;
        let here = discrete::index_of(instrument, param, params.get(param).copied().unwrap_or(0.0))?;
        index = Some(index.unwrap_or(0) * at.len() + here);
    }
    index
}

/// [`index_of`] in constant time, off each instrument's own selector
/// arithmetic rather than a walk of its positions: what a star drawn beside
/// the patch control asks every frame.
#[must_use]
pub fn place(instrument: InstrumentType, params: &[f32]) -> Option<usize> {
    match instrument {
        InstrumentType::DrumRack => {
            let knob = params.get(phosphor_dsp::drum_rack::P_KIT).copied().unwrap_or(0.0);
            Some(phosphor_dsp::drum_rack::kit_index(knob))
        }
        other => crate::program_bank::selected(other, params),
    }
}

/// A fresh instrument at `sample_rate`, with `params` on its panel and
/// nothing sounding: what a track holds the moment a patch is loaded, and
/// what an offline render starts from.
#[must_use]
pub fn load(
    instrument: InstrumentType,
    params: &[f32],
    sample_rate: f64,
    max_block: usize,
) -> Box<dyn phosphor_plugin::Plugin + Send> {
    let mut plugin = crate::instrument::build_plugin(instrument);
    plugin.init(sample_rate, max_block);
    for (index, &value) in params.iter().enumerate() {
        plugin.set_parameter(index, value);
    }
    if instrument == InstrumentType::Wavetable {
        crate::wavetable::equip(plugin.as_mut(), params);
    }
    plugin.reset();
    plugin
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::{drum_rack, dx7, juno, jupiter, odyssey, phatty, prophet6, rhodes, synth, teo5};

    /// The walk reaches every factory sound each instrument publishes, and
    /// no more.
    #[test]
    fn every_factory_set_is_counted_in_full() {
        use InstrumentType as I;
        let count = |i| sounds(i).len();
        assert_eq!(count(I::DX7), dx7::VOICE_COUNT);
        assert_eq!(count(I::Prophet6), prophet6::PROGRAM_COUNT);
        assert_eq!(count(I::Teo5), teo5::PROGRAM_COUNT);
        assert_eq!(count(I::Jupiter8), jupiter::PATCH_COUNT);
        assert_eq!(count(I::Juno60), juno::PATCH_COUNT);
        assert_eq!(count(I::Odyssey), odyssey::PATCH_COUNT);
        assert_eq!(count(I::Rhodes), rhodes::PATCH_COUNT);
        assert_eq!(count(I::LittlePhatty), phatty::PATCH_COUNT);
        assert_eq!(count(I::Synth), synth::PATCH_COUNT);
        assert_eq!(count(I::DrumRack), drum_rack::knob_kits().count(), "the retired kits are not factory sounds");
        assert_eq!(count(I::Sampler), 1);
    }

    /// One sound picked by its place is the sound the walk puts there, for
    /// every instrument; past the end, and in a retired kit's slot, none.
    #[test]
    fn one_sound_by_its_place_is_the_walks() {
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            for walked in sounds(instrument).iter().step_by(37) {
                let Some(index) = index_of(instrument, &walked.params) else { continue };
                assert_eq!(sound(instrument, index).as_ref(), Some(walked), "{}", walked.name(instrument));
            }
        }
        assert!(sound(InstrumentType::Juno60, juno::PATCH_COUNT).is_none());
        assert!(sound(InstrumentType::DrumRack, 15).is_none(), "a retired kit loaded");
        assert!(sound(InstrumentType::Sampler, 0).is_none());
    }

    /// The constant-time reading agrees with the walk on every factory
    /// sound of every instrument.
    #[test]
    fn place_is_index_of_without_the_walk() {
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            for sound in sounds(instrument) {
                assert_eq!(place(instrument, &sound.params), index_of(instrument, &sound.params), "{}", sound.name(instrument));
            }
        }
    }

    /// Each one is a different panel — a walk that set the selector and then
    /// lost it would hand back the same sound five hundred times.
    #[test]
    fn every_factory_sound_is_its_own_panel() {
        for &instrument in InstrumentType::ALL {
            if instrument.is_sequencer() {
                continue;
            }
            let all = sounds(instrument);
            for (i, a) in all.iter().enumerate() {
                assert_eq!(a.params.len(), crate::preset::param_count(instrument));
                for b in &all[i + 1..] {
                    assert_ne!(a.params, b.params, "{} and {}", a.name(instrument), b.name(instrument));
                }
            }
        }
    }

    /// Every sound's name is found again by [`find`], at its own place —
    /// or, where a bank repeats a name, at the first of them — and
    /// [`index_of`] reads the panel `find` loads back to that place.
    #[test]
    fn names_find_their_sounds_and_panels_their_places() {
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            let all = sounds(instrument);
            let mut last = None;
            for (place, sound) in all.iter().enumerate() {
                let Some(index) = index_of(instrument, &sound.params) else {
                    assert_eq!(instrument, InstrumentType::Sampler);
                    continue;
                };
                let called = name(instrument, index).unwrap();
                // Every few, not every one: each `find` walks the whole bank.
                if place % 17 == 0 || place + 1 == all.len() {
                    let first = (0..).map_while(|i| name(instrument, i)).position(|n| n == called).unwrap();
                    let found = find(instrument, called).unwrap();
                    assert_eq!(index_of(instrument, &found.params), Some(first), "{called}");
                }
                last = Some(index);
            }
            assert_eq!(name(instrument, last.map_or(0, |i| i + 1)), None);
        }
        // A retired kit keeps its name and its place, with no sound in it.
        assert_eq!(name(InstrumentType::DrumRack, 15), Some("jazz"));
        assert!(find(InstrumentType::DrumRack, "jazz").is_none());
        assert!(find(InstrumentType::DrumRack, "basement").is_some());
    }
}
