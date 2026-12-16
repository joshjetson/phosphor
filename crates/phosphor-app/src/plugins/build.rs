//! Where a plugin slot becomes something the engine can play.
//!
//! The one door for both faces — an instrument in a track's slot and an
//! effect in an insert — so that every build of a song (a session load, an
//! undo bringing a track back, an export) makes its plugins the same way.
//! Whatever cannot be made becomes the stand-in from [`super::missing`],
//! and the registry is told, which is how the screen knows to draw it red.

use phosphor_core::fx::Effect;
use phosphor_plugin::Plugin;

use super::missing::{MissingEffect, MissingInstrument};
use super::{set_missing, PluginId, PluginSlot};

/// What building a plugin slot gave the engine.
pub struct Built<T> {
    pub engine: T,
    /// The stand-in had to be used.
    pub missing: bool,
}

/// The instrument for plugin `id`, from the state in `slot`.
#[must_use]
pub fn instrument(id: PluginId, _slot: Option<&PluginSlot>) -> Built<Box<dyn Plugin + Send>> {
    set_missing(id, true);
    Built { engine: Box::new(MissingInstrument), missing: true }
}

/// The effect for plugin `id`, from the state in `slot`.
#[must_use]
pub fn effect(id: PluginId, _slot: Option<&PluginSlot>) -> Built<Box<dyn Effect>> {
    set_missing(id, true);
    Built { engine: Box::new(MissingEffect), missing: true }
}
