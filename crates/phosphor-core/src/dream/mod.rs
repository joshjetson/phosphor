//! The Dream Synth's engine: several instruments on one track, split and
//! layered across the keys.
//!
//! Two pieces, both [`phosphor_plugin::Plugin`]s so the mixer needs nothing
//! new to hold them:
//!
//! - [`DreamHost`] is the track's instrument. It owns the zones — which
//!   keys and velocities reach which layer, and where they land — and
//!   routes every note in constant time through a 128-entry table worked
//!   out when a zone changes.
//! - [`LayerSet`] is one patch: up to [`MAX_LAYERS`] instruments, each
//!   with its own buffers, level and pan, and the routes of any hardware
//!   synths among its layers. The host talks to it on one MIDI channel per
//!   layer.
//!
//! A new patch reaches the host whole, built and started off the audio
//! thread, by the child-instrument road the sampler's phrase child takes
//! (`SetSamplerChild` → `InstallSamplerChild`). The host keeps the patch
//! before it sounding for the notes held across the switch — as MainStage
//! and a Nord do — and hands back the one before that to be freed off the
//! audio thread. Two patches at most ever sound.

mod fields;
mod hold;
mod host;
mod layers;
mod routing;
mod set;

pub use fields::{defaults, extra_of, hold, index, of_index, send, Extra, Field, BLOCK, FIELDS, NAMES, PARAMS};
pub use host::DreamHost;
pub use layers::LayerSpec;
pub use set::LayerSet;

// A layer's sends reach the returns through the plugin crate's feeds,
// which must have a slot for every return.
const _: () = assert!(phosphor_plugin::sends::SEND_SLOTS == crate::fx::MAX_RETURNS);

/// Most layers in one patch: four fits a small screen and a Raspberry Pi,
/// and covers a split with a layer on each side and two stacked.
pub const MAX_LAYERS: usize = 4;

/// Most events one layer is handed in a block. A bound for storage sized
/// off the audio thread, far past what a keyboard can send in a few
/// milliseconds; an event past it is dropped, never allocated for.
pub(crate) const EVENT_ROOM: usize = 512;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hold;
