//! A plugin slot as a session file stores it, and back.
//!
//! ```json
//! "instrument_type": "plugin",
//! "plugin": { "format": "clap", "id": "com.u-he.diva", "name": "Diva",
//!             "vendor": "u-he", "version": "1.4.4",
//!             "path": "/Library/Audio/Plug-Ins/CLAP/Diva.clap",
//!             "state": "<base64>" }
//! ```
//!
//! The same block hangs off an insert slot whose `kind` is `"plugin"`. It is
//! absent everywhere else, so a session with no plugin in it is the file it
//! always was.
//!
//! The saved state is the truth. `synth_params` is still written beside it
//! — it is what the panel draws before the plugin has been asked — but on
//! load the plugin is handed its state and the panel is read back from it.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{base64, intern, origin, Format, Origin, PluginId, PluginRef, PluginSlot};
use crate::state::{FxType, InstrumentType};

/// The word an instrument or insert slot holding a plugin is stored under.
pub const PLUGIN_KEY: &str = "plugin";

/// One plugin, and the state it saved.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionPlugin {
    pub format: Format,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// Where it was last found. A hint: on load the plugin is looked for by
    /// format and id first, because plugins move when they are updated.
    #[serde(default)]
    pub path: PathBuf,
    /// The plugin's own state, base64.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// A VST3 edit controller's own state, base64. Absent for CLAP.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub controller_state: String,
}

impl SessionPlugin {
    /// The block for the plugin `id` with `slot`'s state, or `None` when `id`
    /// is an unknown name rather than a plugin — that is stored as the name.
    #[must_use]
    pub fn from_slot(id: PluginId, slot: Option<&PluginSlot>) -> Option<Self> {
        let Some(Origin::Plugin(plugin)) = origin(id) else { return None };
        let (state, controller) = slot.map_or((Default::default(), Default::default()), |s| {
            (base64::encode(&s.state), base64::encode(&s.controller))
        });
        Some(Self {
            format: plugin.format,
            id: plugin.id,
            name: plugin.name,
            vendor: plugin.vendor,
            version: plugin.version,
            path: plugin.path,
            state,
            controller_state: controller,
        })
    }

    /// The registry's id for this plugin and the slot holding its state.
    ///
    /// State that is not base64 is reported and dropped rather than refusing
    /// the session: the plugin still loads, at its own defaults.
    #[must_use]
    pub fn restore(&self, instrument: bool) -> (PluginId, PluginSlot) {
        let id = intern(Origin::Plugin(PluginRef {
            format: self.format,
            id: self.id.clone(),
            name: self.name.clone(),
            vendor: self.vendor.clone(),
            version: self.version.clone(),
            path: self.path.clone(),
            instrument,
        }));
        (id, self.slot())
    }

    /// The saved state alone, as a slot — for a preset, whose plugin is the
    /// one the track already plays: the block's path is a hint written when
    /// the preset was, and the plugin is never registered again from it.
    #[must_use]
    pub fn slot(&self) -> PluginSlot {
        let decode = |text: &str| -> Arc<[u8]> {
            base64::decode(text).map_or_else(
                || {
                    tracing::warn!("{}: its saved state is unreadable \u{2014} it opens at its defaults", self.name);
                    Arc::from([])
                },
                Arc::from,
            )
        };
        PluginSlot { state: decode(&self.state), controller: decode(&self.controller_state), live: None }
    }
}

/// The key a track's instrument is stored under: the built-in's own word,
/// `"plugin"` for a plugin, or the unknown name exactly as it was read.
#[must_use]
pub fn foreign_key(id: PluginId) -> String {
    match origin(id) {
        Some(Origin::Plugin(_)) | None => PLUGIN_KEY.to_string(),
        Some(Origin::Unknown(key)) => key,
    }
}

/// The instrument a saved track names, and its plugin slot when it has one.
///
/// A name this build does not know is not dropped: it becomes an unknown
/// entry that keeps the track's place, silent, and is written back as it was
/// read.
#[must_use]
pub fn instrument_from(key: &str, plugin: Option<&SessionPlugin>) -> (InstrumentType, Option<PluginSlot>) {
    if let Some(builtin) = crate::session::parse_instrument_type(key) {
        return (builtin, None);
    }
    match plugin.filter(|_| key == PLUGIN_KEY) {
        Some(stored) => {
            let (id, slot) = stored.restore(true);
            (InstrumentType::Plugin(id), Some(slot))
        }
        None => (InstrumentType::Plugin(intern(Origin::Unknown(key.to_string()))), None),
    }
}

/// The effect a saved insert slot names, by the same rule.
#[must_use]
pub fn effect_from(kind: &str, plugin: Option<&SessionPlugin>) -> (FxType, Option<PluginSlot>) {
    if let Some(builtin) = FxType::from_key(kind) {
        return (builtin, None);
    }
    match plugin.filter(|_| kind == PLUGIN_KEY) {
        Some(stored) => {
            let (id, slot) = stored.restore(false);
            (FxType::Plugin(id), Some(slot))
        }
        None => (FxType::Plugin(intern(Origin::Unknown(kind.to_string()))), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored() -> SessionPlugin {
        SessionPlugin {
            format: Format::Clap,
            id: "test.session.block".into(),
            name: "Block".into(),
            vendor: "Tests".into(),
            version: "1.0".into(),
            path: PathBuf::from("/nowhere/block.clap"),
            state: base64::encode(b"\x00\x01saved\xff"),
            controller_state: String::new(),
        }
    }

    #[test]
    fn a_plugin_block_round_trips_with_its_state() {
        let (instrument, slot) = instrument_from(PLUGIN_KEY, Some(&stored()));
        let InstrumentType::Plugin(id) = instrument else { panic!("not a plugin: {instrument:?}") };
        assert_eq!(&*slot.as_ref().expect("a slot").state, b"\x00\x01saved\xff");
        assert_eq!(SessionPlugin::from_slot(id, slot.as_ref()), Some(stored()));
        assert_eq!(foreign_key(id), PLUGIN_KEY);
    }

    #[test]
    fn an_unknown_instrument_keeps_its_name() {
        let (instrument, slot) = instrument_from("theremin", None);
        let InstrumentType::Plugin(id) = instrument else { panic!("dropped") };
        assert!(slot.is_none());
        assert_eq!(foreign_key(id), "theremin");
        assert_eq!(SessionPlugin::from_slot(id, None), None, "written back as a name, not a block");
    }

    #[test]
    fn an_unknown_effect_keeps_its_name() {
        let (fx, _) = effect_from("chorus", None);
        assert_eq!(fx.key(), "chorus");
        let (builtin, _) = effect_from("reverb", None);
        assert_eq!(builtin, FxType::Reverb);
    }

    #[test]
    fn unreadable_state_opens_the_plugin_at_its_defaults() {
        let mut bad = stored();
        bad.state = "not base64!".into();
        let (_, slot) = bad.restore(true);
        assert!(slot.state.is_empty());
    }
}
