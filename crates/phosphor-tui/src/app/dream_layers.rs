//! App methods: a sound for a Dream layer, chosen in the add browser.
//!
//! The browser is the one every sound is found in — its favourites, every
//! synth's patches and kits, its search — asking a different question
//! (`InstrumentPick::DreamLayer`). What comes back is copied whole into
//! the layer: a factory patch's panel, or a preset's as it is on the disk
//! today. A hardware synth is the track kinds' External synth.

use super::*;
use phosphor_app::dream::{Layer, Sound, Source};
use phosphor_app::sound_ref::SoundRef;
use phosphor_app::state::add_browser::{Item, Pick};
use phosphor_app::state::InstrumentPick;

impl App {
    /// The browser, asking for a sound for a new layer (`slot` `None`) or
    /// for layer `slot` in place.
    pub(crate) fn open_layer_picker(&mut self, idx: usize, slot: Option<usize>) {
        let Some(patch) = self.dream_patch(idx) else { return self.flash("no patch here \u{b7} a on the patch row makes one") };
        if slot.is_none() && !patch.has_room() {
            return self.flash("4 layers is the most \u{b7} d one first");
        }
        self.nav.instrument_modal.open_for_dream_layer(idx, slot);
    }

    /// Enter in the browser while it asks for a layer's sound: `item` is
    /// what the cursor was on.
    pub(crate) fn dream_layer_chosen(&mut self, target: InstrumentPick, item: Option<Item>) {
        let InstrumentPick::DreamLayer { track_idx, slot } = target else { return };
        let source = match item {
            Some(Item::Favourite(at)) => match self.nav.instrument_modal.favourite_row(at) {
                Some((_, Some(instrument), Some(name))) => self.preset_sound(instrument, &name),
                // A Dream patch inside a Dream patch would be a loop.
                _ if matches!(self.nav.favourites().list().get(at), Some(phosphor_app::sound_ref::SoundRef::Dream { .. })) => {
                    return self.flash("a Dream patch can't be a layer \u{b7} pick a synth's sound");
                }
                _ => return self.flash("that sound is gone \u{b7} * takes the star off"),
            },
            Some(Item::Pick(Pick::Sound { instrument: InstrumentType::External, .. })) => {
                Some(Source::External(phosphor_app::midi_out::External::default()))
            }
            Some(Item::Pick(Pick::Sound { instrument, patch })) => factory_sound(instrument, patch),
            _ => None,
        };
        let Some(source) = source else { return self.flash("that sound can't be a layer") };
        self.nav.instrument_modal.close();
        let hardware = matches!(source, Source::External(_));
        let mut number = 0;
        let placed = self.edit_dream(track_idx, "dream layer sound", None, super::dream_ops::Tell::Build, |patch| match slot {
            Some(at) => {
                let Some(layer) = patch.layers.get_mut(at) else { return false };
                layer.source = source;
                number = at + 1;
                true
            }
            None if patch.has_room() => {
                patch.layers.push(Layer::new(source));
                number = patch.layers.len();
                true
            }
            None => false,
        });
        if !placed {
            return self.flash("4 layers is the most \u{b7} d one first");
        }
        self.nav.dream.row = phosphor_app::state::dream_panel::Row::Layer(number - 1);
        self.nav.dream.column = phosphor_app::dream::column::Column::Sound;
        let label = self.dream_layer(track_idx, number - 1).map(Layer::label).unwrap_or_default();
        let next = if hardware { "Enter on it picks the port" } else { "r learns its keys" };
        self.flash(phosphor_app::state::elide_right(&format!("layer {number}: {label} \u{b7} {next}"), 60));
    }

    /// One of the player's presets of `instrument`, as it is on the disk.
    fn preset_sound(&self, instrument: InstrumentType, name: &str) -> Option<Source> {
        let dir = self.preset_dir.as_deref()?;
        let bank = phosphor_app::preset::load_bank(dir, instrument).ok()?;
        let loaded = bank.params_named(name, instrument, phosphor_app::preset::param_count(instrument))?.ok()?;
        Sound::new(instrument, loaded.params, SoundRef::preset(instrument, name)).map(Source::Sound)
    }
}

/// Factory sound `patch` of `instrument` — its first, the one its card
/// names, when no patch was chosen.
fn factory_sound(instrument: InstrumentType, patch: Option<usize>) -> Option<Source> {
    let index = patch.or_else(|| phosphor_app::state::add_browser::catalog::first_patch(instrument)).unwrap_or(0);
    let sound = phosphor_app::factory::sound(instrument, index)?;
    let from = SoundRef::factory(instrument, index);
    Sound::new(instrument, sound.params, from).map(Source::Sound)
}
