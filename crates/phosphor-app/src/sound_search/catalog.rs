//! What the library lists, and where it is read from.
//!
//! The built-in sounds are read from the same tables the add browser and
//! the patch controls read — [`crate::state::add_browser::catalog`] for
//! the instruments, their patches and the kits, [`crate::program_bank`] for
//! the banks, [`super::effects`] for the effects' settings — once, into a
//! list kept for the rest of the run. The player's are read each time the
//! library opens, by the caller, which knows where they live.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::{effects, Entry, Kind};
use crate::plugins::PluginId;
use crate::sound_ref::Resolved;
use crate::state::add_browser::catalog::{kit_name, patch_name, patches, synth_group, synths, tidy};
use crate::state::{FxType, InstrumentType};

/// The words some banks are filed under, spelled out where the bank's own
/// name is cut short or is not the word a player would type: the DX7's
/// cartridges are eight letters at most.
const SPELLED_OUT: &[(&str, &str)] = &[
    ("percuss", "percussion"),
    ("percuss2", "percussion"),
    ("perc", "percussion"),
    ("orchestr", "orchestra orchestral"),
    ("epiano", "electric piano keys"),
    ("organs", "organ keys"),
    ("mallets", "mallet bells"),
    ("textures", "texture"),
    ("fx", "effects"),
];

/// The built-in sounds, in the add browser's order: each synth and its
/// patches, the drum kits, the sampler, then each effect's settings.
#[derive(Debug)]
pub struct Factory {
    pub entries: Vec<Entry>,
    /// Where each factory patch is in `entries`, by its instrument and its
    /// place in the bank: a favourite found in constant time.
    places: HashMap<(InstrumentType, usize), usize>,
}

impl Factory {
    /// Where factory patch `index` of `instrument` is listed.
    #[must_use]
    pub fn place(&self, instrument: InstrumentType, index: usize) -> Option<usize> {
        self.places.get(&(instrument, index)).copied()
    }
}

/// The built-in sounds, read the first time they are asked for.
pub fn factory() -> &'static Factory {
    static FACTORY: OnceLock<Factory> = OnceLock::new();
    FACTORY.get_or_init(build_factory)
}

/// The tags a bank's name adds: its words spelled out.
fn bank_tags(bank: &str) -> String {
    super::words::split(bank)
        .filter_map(|word| SPELLED_OUT.iter().find(|(short, _)| *short == word).map(|(_, long)| *long))
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_factory() -> Factory {
    let mut entries = Vec::new();
    let mut places = HashMap::new();
    let instrument_entry = |instrument: InstrumentType, tags: &str| {
        Entry::new(
            Resolved::Instrument(instrument),
            Kind::Instrument,
            instrument.label().into_owned(),
            String::new(),
            String::new(),
            tags,
        )
    };
    for instrument in synths() {
        let group = synth_group(instrument).unwrap_or_default();
        entries.push(instrument_entry(instrument, &format!("instrument synth {group}")));
        let owner = instrument.label().into_owned();
        let tags = format!("synth {group}");
        // One bank's worth at a time, so its name is worked out once.
        let sizes = crate::program_bank::banks(instrument).unwrap_or(&[]);
        let mut first = 0;
        for (bank, &size) in sizes.iter().enumerate() {
            let name = if sizes.len() > 1 { crate::program_bank::bank_name(instrument, bank) } else { String::new() };
            let tags = format!("{tags} {}", bank_tags(&name));
            for index in first..first + size {
                let Some(patch) = patch_name(instrument, index) else { continue };
                places.insert((instrument, index), entries.len());
                entries.push(Entry::new(
                    Resolved::Factory(instrument, index),
                    Kind::Patch,
                    tidy(patch),
                    owner.clone(),
                    name.clone(),
                    &tags,
                ));
            }
            first += size;
        }
    }
    let rack = InstrumentType::DrumRack;
    for slot in patches(rack) {
        places.insert((rack, slot), entries.len());
        entries.push(Entry::new(
            Resolved::Factory(rack, slot),
            Kind::Kit,
            kit_name(slot).to_string(),
            rack.label().into_owned(),
            String::new(),
            "drums drum machine kit beats",
        ));
    }
    entries.push(instrument_entry(InstrumentType::Sampler, "instrument samples pads chop"));
    for effect in effects::all() {
        let owner = effect.fx.label().into_owned();
        for index in 0..effect.count {
            let (name, note) = (effect.name)(index);
            entries.push(Entry::new(
                Resolved::EffectFactory(effect.fx, index),
                Kind::Effect,
                name.to_string(),
                owner.clone(),
                String::new(),
                &format!("effect fx {} {note}", effect.word),
            ));
        }
    }
    Factory { entries, places }
}

/// The player's own sounds, as the caller read them.
pub struct Own<'a> {
    /// Each instrument's preset names.
    pub presets: &'a [(InstrumentType, Vec<String>)],
    /// The kit library.
    pub kits: &'a [Arc<crate::kits::UserKit>],
    /// The instrument plugins installed.
    pub plugins: &'a [PluginId],
    /// The Dream library's banks.
    pub dream: &'a [crate::dream::library::Bank],
}

/// The player's sounds as entries: presets, kits, Dream patches, then the
/// plugins.
#[must_use]
pub fn own(own: &Own) -> Vec<Entry> {
    let mut entries = Vec::new();
    let dream = InstrumentType::Dream.label().into_owned();
    for bank in own.dream {
        for patch in &bank.patches {
            entries.push(Entry::new(
                Resolved::Dream(patch.id.clone()),
                Kind::Dream,
                patch.name.clone(),
                dream.clone(),
                bank.name.clone(),
                "dream synth patch mine user layers split",
            ));
        }
    }
    for (instrument, names) in own.presets {
        let owner = instrument.label().into_owned();
        let drums = if *instrument == InstrumentType::DrumRack { "drums kit" } else { "synth" };
        for name in names {
            entries.push(Entry::new(
                Resolved::Preset(*instrument, name.clone()),
                Kind::Preset,
                name.clone(),
                owner.clone(),
                "yours".to_string(),
                &format!("preset mine user {drums}"),
            ));
        }
    }
    let rack = InstrumentType::DrumRack.label().into_owned();
    for kit in own.kits {
        entries.push(Entry::new(
            Resolved::Kit(kit.name.clone()),
            Kind::UserKit,
            kit.name.clone(),
            rack.clone(),
            "yours".to_string(),
            "drums kit mine user samples",
        ));
    }
    for &id in own.plugins {
        let instrument = InstrumentType::Plugin(id);
        entries.push(Entry::new(
            Resolved::Instrument(instrument),
            Kind::Instrument,
            instrument.label().into_owned(),
            "plugin".to_string(),
            String::new(),
            "instrument plugin",
        ));
    }
    entries
}

/// The player's presets of the built-in effects as entries, each effect's
/// names as the caller read them.
#[must_use]
pub fn own_effects(presets: &[(FxType, Vec<String>)]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (fx, names) in presets {
        let owner = fx.label().into_owned();
        for name in names {
            entries.push(Entry::new(
                Resolved::EffectPreset(*fx, name.clone()),
                Kind::EffectPreset,
                name.clone(),
                owner.clone(),
                "yours".to_string(),
                "preset mine user effect fx",
            ));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::add_browser::catalog::patch_count;

    /// Every factory patch of every synth, every kit the knob plays, the
    /// sampler and every effect setting is listed once, and each patch's
    /// place finds it.
    #[test]
    fn every_built_in_sound_is_listed() {
        let factory = factory();
        for instrument in synths() {
            for index in 0..patch_count(instrument) {
                let at = factory.place(instrument, index).unwrap_or_else(|| panic!("{instrument:?} {index}"));
                assert_eq!(factory.entries[at].target, Resolved::Factory(instrument, index));
            }
        }
        let kits = factory.entries.iter().filter(|e| e.kind == Kind::Kit).count();
        assert_eq!(kits, patches(InstrumentType::DrumRack).count());
        let settings: usize = effects::all().map(|e| e.count).sum();
        assert_eq!(factory.entries.iter().filter(|e| e.kind == Kind::Effect).count(), settings);
        let patches_total: usize = synths().map(patch_count).sum();
        assert!(patches_total > 4000,"{patches_total} patches: a bank went missing");
        assert_eq!(factory.entries.iter().filter(|e| e.kind == Kind::Patch).count(), patches_total);
    }

    /// The banks' names are on the entries, and a short one is spelled
    /// out.
    #[test]
    fn banks_are_named() {
        let factory = factory();
        let dx7 = factory.entries.iter().find(|e| e.instrument() == Some(InstrumentType::DX7) && e.bank == "PERCUSS");
        assert!(dx7.is_some(), "the DX7's percussion cartridge is not named");
        assert!(dx7.unwrap().words.best(&super::super::words::Typed::new("percussion"), false).is_some());
    }
}
