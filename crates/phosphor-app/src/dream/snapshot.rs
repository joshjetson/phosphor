//! What a song keeps of the Dream patch a track plays: a copy of the whole
//! patch, and the bank it came from.
//!
//! The song plays its copy, always — an old song never changes sound, and
//! a song carried to another computer plays there. Whether the copy is
//! still the library's patch is worked out by comparing the two
//! ([`Link`]), never by a counter that a hand-edited file or a second
//! Phosphor could leave behind: the same content is in step, whatever
//! happened between.

use serde::{Deserialize, Serialize};

use phosphor_core::dream::{self as engine, Field};
use phosphor_core::fx::ReturnSlot;

use super::library::Library;
use super::{Layer, Patch, MAX_LAYERS};

/// A Dream track's sound, as the song keeps it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DreamTrack {
    /// The bank's name when the patch was chosen: where `W` puts a patch
    /// back on a computer that does not have it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bank: String,
    /// The patch, whole; `None` before the player has made one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<Patch>,
}

/// How a song's patch stands against this computer's library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// No patch yet.
    Empty,
    /// The library has the same patch: edits go to both.
    InStep,
    /// The library's patch has been changed since — in another song, or
    /// another Phosphor. Edits go to the song's copy only until `U` takes
    /// the library's or `W` saves over it.
    Newer,
    /// The library has no such patch: deleted, or another computer's.
    Gone,
}

impl DreamTrack {
    /// A track on `patch` from bank `bank`.
    #[must_use]
    pub fn on(bank: &str, patch: Patch) -> Self {
        Self { bank: bank.to_string(), patch: Some(patch) }
    }

    /// How it stands against `library`.
    #[must_use]
    pub fn link(&self, library: &Library) -> Link {
        let Some(patch) = &self.patch else { return Link::Empty };
        match library.patch(&patch.id) {
            Some(theirs) if theirs == patch => Link::InStep,
            Some(_) => Link::Newer,
            None => Link::Gone,
        }
    }

    /// The host's parameter block for the patch in a song whose returns
    /// are `returns`, by place — see [`params`].
    #[must_use]
    pub fn params(&self, returns: &[ReturnSlot]) -> Vec<f32> {
        params(self.patch.as_ref(), returns)
    }

    /// Whether any layer sends to a return: what a freeze, or a bounce in
    /// the track's place, cannot carry.
    #[must_use]
    pub fn sends(&self) -> bool {
        self.patch.iter().flat_map(|p| &p.layers).any(|l| l.sends.iter().any(|&g| g > 0.0))
    }
}

/// The Dream host's whole parameter block for `patch`: each layer's zone
/// and mix, its hold, and its sends into the return slots the song's
/// returns stand in — `returns[0]` is the one lettered A — and the
/// defaults for what it does not fill. A send to a letter the song has no
/// return for sends nowhere. Worked out from the patch whenever it changes
/// — the patch is the truth, the block what the engine is told.
#[must_use]
pub fn params(patch: Option<&Patch>, returns: &[ReturnSlot]) -> Vec<f32> {
    let mut block = engine::defaults().to_vec();
    for (layer, l) in patch.iter().flat_map(|p| p.layers.iter()).take(MAX_LAYERS).enumerate() {
        for field in Field::ALL {
            block[engine::index(layer, field)] = field.encode(value(l, field));
        }
        block[engine::hold(layer)] = if l.mix.hold { 1.0 } else { 0.0 };
        for (place, slot) in returns.iter().enumerate() {
            block[engine::send(layer, slot.index())] = super::fx::send(l, place);
        }
    }
    block
}

/// Every Dream track of `tracks` told its controls again, its sends by the
/// returns as they stand among `tracks` now: after a song opens, and after
/// a return comes or goes and every letter after it moves.
pub fn retell(tracks: &mut [crate::state::TrackState]) {
    let returns = crate::state::returns::slots_of(tracks);
    for track in tracks.iter_mut() {
        if let Some(params) = track.dream_track().map(|d| d.params(&returns)) {
            track.synth_params = params;
        }
    }
}

/// Layer `l`'s `field`, as a whole number.
#[must_use]
pub fn value(l: &Layer, field: Field) -> i32 {
    let (z, m) = (&l.zone, &l.mix);
    match field {
        Field::Low => i32::from(z.low),
        Field::High => i32::from(z.high),
        Field::Shift => i32::from(z.shift),
        Field::VelLow => i32::from(z.vel_low),
        Field::VelHigh => i32::from(z.vel_high),
        Field::Db => i32::from(m.db),
        Field::Pan => i32::from(m.pan),
        Field::Pedal => i32::from(m.pedal),
        Field::Mute => i32::from(m.muted),
    }
}

/// Set layer `l`'s `field` to `v`, held to the field's range. A zone's
/// edges never cross: moving one past the other takes the other along.
pub fn set_value(l: &mut Layer, field: Field, v: i32) {
    let (lo, hi) = field.range();
    let v = v.clamp(lo, hi);
    let byte = u8::try_from(v).unwrap_or(0);
    let small = i8::try_from(v).unwrap_or(0);
    let (z, m) = (&mut l.zone, &mut l.mix);
    match field {
        Field::Low => {
            z.low = byte;
            z.high = z.high.max(byte);
        }
        Field::High => {
            z.high = byte;
            z.low = z.low.min(byte);
        }
        Field::Shift => z.shift = small,
        Field::VelLow => {
            z.vel_low = byte;
            z.vel_high = z.vel_high.max(byte);
        }
        Field::VelHigh => {
            z.vel_high = byte;
            z.vel_low = z.vel_low.min(byte);
        }
        Field::Db => m.db = small,
        Field::Pan => m.pan = small,
        Field::Pedal => m.pedal = v != 0,
        Field::Mute => m.muted = v != 0,
    }
}
