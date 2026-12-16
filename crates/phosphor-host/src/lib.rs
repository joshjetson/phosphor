//! Hosting other people's plugins: CLAP and VST3.
//!
//! Everything here touches a dynamic library someone else wrote, so it is
//! kept apart from the rest of Phosphor — the only crate with `unsafe` FFI
//! into third-party code, and nothing in it knows about tracks, sessions or
//! the screen. What it offers is mechanics: where plugins live on this
//! computer ([`discover`]), what is in each one, found without trusting it
//! ([`scan`]).

mod clap;
mod core;
pub mod discover;
pub mod faces;
pub mod live;
pub mod scan;
#[cfg(test)]
mod sdk_tests;
#[cfg(test)]
mod tests;
mod vst;

pub use faces::{PluginEffect, PluginInstrument};
pub use live::{AudioConfig, ParamDesc};

/// A plugin loaded and ready for the engine.
pub struct Loaded<T> {
    /// The box the audio thread runs.
    pub engine: T,
    /// Its controls, in panel order.
    pub params: Vec<ParamDesc>,
    /// Samples of delay it adds.
    pub latency: u32,
    /// The key of its home half, for [`live::save_state`] and the rest.
    pub key: u64,
}

/// What a plugin saved: its own state, and — for a VST3 whose controller is
/// an object of its own — the controller's. Both empty for its defaults.
#[derive(Debug, Clone, Copy, Default)]
pub struct Saved<'a> {
    pub state: &'a [u8],
    pub controller: &'a [u8],
}

/// Load plugin `id` of `format` from `path` as an instrument, from what it
/// `saved`, activated for this thread's [`AudioConfig`].
///
/// # Errors
///
/// Why it could not be: a sentence for the player.
pub fn load_instrument(format: Format, path: &std::path::Path, id: &str, saved: Saved<'_>) -> Result<Loaded<PluginInstrument>, String> {
    load(format, path, id, saved, false, PluginInstrument::new)
}

/// [`load_instrument`], as an insert effect.
///
/// # Errors
///
/// Why it could not be: a sentence for the player.
pub fn load_effect(format: Format, path: &std::path::Path, id: &str, saved: Saved<'_>) -> Result<Loaded<PluginEffect>, String> {
    load(format, path, id, saved, true, PluginEffect::new)
}

fn load<T>(
    format: Format,
    path: &std::path::Path,
    id: &str,
    saved: Saved<'_>,
    effect: bool,
    face: fn(core::Core, Vec<ParamDesc>, u32, AudioConfig) -> T,
) -> Result<Loaded<T>, String> {
    let config = live::audio_config();
    let (core, params, latency, key) = match format {
        Format::Clap => {
            let loaded = clap::load(path, id, saved.state, effect)?;
            (core::Core::Clap(loaded.core), loaded.params, loaded.latency, loaded.key)
        }
        Format::Vst3 => {
            let loaded = vst::load(path, id, saved.state, saved.controller, effect)?;
            (core::Core::Vst3(loaded.core), loaded.params, loaded.latency, loaded.key)
        }
    };
    Ok(Loaded { engine: face(core, params.clone(), latency, config), params, latency, key })
}

use serde::{Deserialize, Serialize};

/// Which plugin standard a plugin is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Clap,
    Vst3,
}

impl Format {
    pub const ALL: [Self; 2] = [Self::Clap, Self::Vst3];

    /// What the menus call it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Clap => "CLAP",
            Self::Vst3 => "VST3",
        }
    }

    /// The word it is stored under, and the one `--scan-plugin --format`
    /// takes: `clap`, `vst3`.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Clap => "clap",
            Self::Vst3 => "vst3",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The file extension a plugin of this format carries.
    #[must_use]
    pub fn extension(self) -> &'static str {
        self.key()
    }
}
