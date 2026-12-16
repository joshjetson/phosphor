//! Where a plugin slot becomes something the engine can play.
//!
//! The one door for both faces — an instrument in a track's slot and an
//! effect in an insert — so that every build of a song (a session load, an
//! undo bringing a track back, an export) makes its plugins the same way:
//! from the saved state, on the calling thread, which becomes the plugin's
//! home (see [`super::host::live`]). Whatever cannot be made becomes the
//! stand-in from [`super::missing`], and the registry is told, which is how
//! the screen knows to draw it red and say why.

use phosphor_core::fx::Effect;
use phosphor_plugin::Plugin;

use super::host::{self, Loaded, ParamDesc};
use super::missing::{MissingEffect, MissingInstrument};
use super::{crash, plugin_ref, set_layout, set_missing, Layout, PluginId, PluginSlot};

/// What building a plugin slot gave the engine.
pub struct Built<T> {
    pub engine: T,
    /// The key of the live plugin's home half — `None` for a stand-in.
    pub key: Option<u64>,
}

/// The instrument for plugin `id`, from the state in `slot`.
#[must_use]
pub fn instrument(id: PluginId, slot: Option<&PluginSlot>) -> Built<Box<dyn Plugin + Send>> {
    match load(id, slot, host::load_instrument) {
        Some(loaded) => Built { key: Some(loaded.key), engine: Box::new(loaded.engine) },
        None => Built { engine: Box::new(MissingInstrument), key: None },
    }
}

/// The effect for plugin `id`, from the state in `slot`.
#[must_use]
pub fn effect(id: PluginId, slot: Option<&PluginSlot>) -> Built<Box<dyn Effect>> {
    match load(id, slot, host::load_effect) {
        Some(loaded) => Built { key: Some(loaded.key), engine: Box::new(loaded.engine) },
        None => Built { engine: Box::new(MissingEffect), key: None },
    }
}

type Loader<T> = fn(host::Format, &std::path::Path, &str, host::Saved<'_>) -> Result<Loaded<T>, String>;

fn load<T>(id: PluginId, slot: Option<&PluginSlot>, loader: Loader<T>) -> Option<Loaded<T>> {
    // An unknown name has nothing to load, and its registry entry already
    // says why.
    let plugin = plugin_ref(id)?;
    if crash::is_held_back(id) {
        set_missing(id, Some("crashed Phosphor last time".into()));
        return None;
    }
    let saved = slot.map_or_else(host::Saved::default, |s| host::Saved { state: &s.state, controller: &s.controller });
    crash::begin(&plugin);
    let loaded = loader(plugin.format, &plugin.path, &plugin.id, saved);
    crash::end(&plugin, loaded.is_ok());
    match loaded {
        Ok(loaded) => {
            set_layout(id, layout_of(&loaded.params));
            set_missing(id, None);
            Some(loaded)
        }
        Err(reason) => {
            tracing::warn!("{} {reason}", plugin.name);
            set_missing(id, Some(reason));
            None
        }
    }
}

fn layout_of(params: &[ParamDesc]) -> Layout {
    Layout::new(params.to_vec())
}

/// The panel as the live plugin `key` has it now, as knob positions — what
/// an instrument's panel draws. `None` when it is not loaded on this thread.
#[must_use]
pub fn knobs(id: PluginId, key: u64) -> Option<Vec<f32>> {
    let layout = super::layout(id)?;
    let values = host::live::values(key)?;
    Some(layout.params.iter().zip(values).map(|(p, v)| p.normalise(v)).collect())
}

/// The same, in the plugin's own units — what an effect's panel holds.
#[must_use]
pub fn plain(key: u64) -> Option<Vec<f32>> {
    host::live::values(key).map(|values| values.into_iter().map(|v| v as f32).collect())
}

/// Point an effect slot's mirror at the live plugin `key` just built for
/// it, and read the plugin's controls back, so the panel draws what the
/// plugin holds: what its saved state gave it, or, new, what it starts
/// with — which need not be its controls' stated defaults (a synth may
/// open on its first factory patch). Only a slot with no saved state that
/// was `told` its panel keeps it: that is what the plugin now holds.
pub fn attach_effect(slot: &mut crate::state::FxInstance, key: Option<u64>, told: bool) {
    // A slot built as a stand-in points at no plugin — not at the one a
    // copy of it was made from.
    let Some(key) = key else {
        if let Some(state) = slot.plugin.as_mut() {
            state.live = None;
        }
        return;
    };
    let slot_state = slot.plugin.get_or_insert_with(PluginSlot::default);
    slot_state.live = Some(key);
    let keep = told && slot_state.state.is_empty();
    if let Some(values) = plain(key).filter(|v| !keep || slot.params.len() != v.len()) {
        slot.params = values;
    }
}

/// The same for a track's instrument.
pub fn attach_instrument(track: &mut crate::state::TrackState, key: Option<u64>, told: bool) {
    let (Some(key), Some(id)) = (key, track.instrument_type.and_then(crate::state::InstrumentType::plugin)) else {
        if let Some(state) = track.plugin.as_mut() {
            state.live = None;
        }
        return;
    };
    let slot = track.plugin.get_or_insert_with(PluginSlot::default);
    slot.live = Some(key);
    let keep = told && slot.state.is_empty();
    if let Some(values) = knobs(id, key).filter(|v| !keep || track.synth_params.len() != v.len()) {
        track.synth_params = values;
    }
}

/// Read the plugin's state back into `slot`, from the live plugin it was
/// built as. Done before anything that could rebuild the slot from what it
/// holds — a save, an undo step that captures it, a copy, an export — so
/// what is rebuilt is what was heard.
pub fn refresh(slot: &mut PluginSlot) {
    let Some((state, controller)) = slot.live.and_then(host::live::save_state) else { return };
    slot.state = state.into();
    slot.controller = controller.into();
}
