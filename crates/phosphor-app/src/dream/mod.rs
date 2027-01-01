//! The Dream Synth: an instrument whose sounds are the player's own.
//!
//! Banks the player names, patches in a running order, and each patch up to
//! [`MAX_LAYERS`] layers: a sound from another synth, copied whole, or a
//! hardware synth on a MIDI port — each with the keys it answers, where on
//! its synth those keys land, the velocities it takes, its level, pan and
//! whether the sustain pedal holds it. A left hand on one synth and a right
//! hand on another, or two synths stacked, from one keyboard.
//!
//! The banks are kept on this computer ([`library`]), the same in every
//! song; a song keeps the patch it plays as a copy of its own
//! ([`snapshot`]), so it sounds the same whatever happens to the library
//! later and on a computer that has never seen it.
//!
//! A layer copies its sound rather than pointing at it, as MainStage and an
//! Ableton rack do: a preset edited later, a plugin uninstalled, a factory
//! bank renamed in a new version — none of it changes a patch the player
//! built. The [`SoundRef`] it came from is kept only to name it.

pub mod build;
pub mod column;
pub mod fx;
pub mod hardware;
pub mod library;
pub mod rack;
pub mod snapshot;
pub mod undo;

use serde::{Deserialize, Serialize};

use crate::session::SessionSelector;
use crate::sound_ref::SoundRef;
use crate::state::InstrumentType;

pub use phosphor_core::dream::MAX_LAYERS;

/// One patch: what a program change calls up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    /// Never changes, whatever the patch is renamed: what a song names it
    /// by.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// What a newer Phosphor wrote that this build does not know, kept and
    /// written back as it was read: an edit here never strips it.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// One layer of a patch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub source: Source,
    #[serde(default)]
    pub zone: Zone,
    #[serde(default)]
    pub mix: Mix,
    /// Its own insert effects, in order: at most [`fx::LAYER_FX_SLOTS`].
    /// Absent from a patch made before layers had them, which plays dry as
    /// it always did.
    #[serde(default, skip_serializing_if = "Vec::is_empty", serialize_with = "fx::save", deserialize_with = "fx::load")]
    pub fx: Vec<crate::state::FxInstance>,
    /// Its sends into the song's returns as linear gains, by the return's
    /// letter: the first is A's. Absent for a layer that sends nowhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<f32>,
    /// What a newer Phosphor wrote that this build does not know, kept and
    /// written back as it was read (Phosphor 0.3.192 and older did not, and
    /// drop a layer's effects, sends and hold when they edit the library).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// What a layer plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A sound of one of Phosphor's own instruments, its whole panel copied.
    Sound(Sound),
    /// A hardware synth on a MIDI port: where its notes go, and the program
    /// to call up on it when the patch is chosen.
    External(crate::midi_out::External),
}

/// A built-in instrument's sound, as a session track keeps one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    /// The instrument, by its session key.
    pub instrument: String,
    /// What it was copied from, to name it; absent for a sound made on the
    /// spot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SoundRef>,
    /// The whole panel.
    pub params: Vec<f32>,
    /// Its selectors by position — see [`crate::discrete`] — so a bank that
    /// grows never moves a patch the layer was on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discrete: Vec<SessionSelector>,
}

/// Which notes a layer answers, and where they land on its synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zone {
    /// The lowest and highest key, as MIDI notes; both answer.
    pub low: u8,
    pub high: u8,
    /// Semitones added to every key the layer plays: what the panel shows
    /// as the range of the source synth the zone "plays".
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub shift: i8,
    /// The softest and hardest velocity it answers, 1..=127.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub vel_low: u8,
    #[serde(default = "top", skip_serializing_if = "is_top")]
    pub vel_high: u8,
}

/// A layer's place in the mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mix {
    /// Level in whole dB, in the range `phosphor_core::dream::Field::Db`
    /// gives — every field's range is written once, there.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub db: i8,
    /// −50 (left) ..= 50 (right), as the panel steps it.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub pan: i8,
    /// Whether the sustain pedal holds this layer.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub pedal: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
    /// Whether it holds its notes after the keys let go, until the next
    /// chord: a pad under one hand while the other plays.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hold: bool,
}

impl Default for Zone {
    /// Every key and every velocity, where it was played.
    fn default() -> Self {
        Self { low: 0, high: 127, shift: 0, vel_low: 1, vel_high: 127 }
    }
}

impl Default for Mix {
    fn default() -> Self {
        Self { db: 0, pan: 0, pedal: true, muted: false, hold: false }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_i8(v: &i8) -> bool {
    *v == 0
}
const fn one() -> u8 {
    1
}
const fn top() -> u8 {
    127
}
const fn yes() -> bool {
    true
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_one(v: &u8) -> bool {
    *v == 1
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_top(v: &u8) -> bool {
    *v == 127
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_true(v: &bool) -> bool {
    *v
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(v: &bool) -> bool {
    !*v
}

impl Patch {
    /// A new, empty patch under `name`, with an id of its own.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self { id: new_id(), name: name.trim().to_string(), layers: Vec::new(), extra: serde_json::Map::new() }
    }

    /// Whether a layer plays a hardware synth.
    #[must_use]
    pub fn has_hardware(&self) -> bool {
        self.layers.iter().any(|l| matches!(l.source, Source::External(_)))
    }

    /// Whether another layer fits.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.layers.len() < MAX_LAYERS
    }

    /// The same sound under another id: what pasting or saving a copy
    /// makes, so the two are never taken for one patch.
    #[must_use]
    pub fn copied(&self, name: &str) -> Self {
        Self { id: new_id(), name: name.to_string(), layers: self.layers.clone(), extra: self.extra.clone() }
    }
}

impl Layer {
    /// A layer playing `sound` everywhere, at its own level.
    #[must_use]
    pub fn new(source: Source) -> Self {
        Self { source, zone: Zone::default(), mix: Mix::default(), fx: Vec::new(), sends: Vec::new(), extra: serde_json::Map::new() }
    }

    /// The instrument it plays, when it is one of Phosphor's own and this
    /// build knows it.
    #[must_use]
    pub fn instrument(&self) -> Option<InstrumentType> {
        match &self.source {
            Source::Sound(sound) => crate::sound_ref::synth_of(&sound.instrument),
            Source::External(_) => None,
        }
    }

    /// What the layer table calls it: the synth and the sound's own name,
    /// or the port and channel of a hardware synth.
    #[must_use]
    pub fn label(&self) -> String {
        match &self.source {
            Source::Sound(sound) => {
                let synth = self.instrument().map_or_else(|| sound.instrument.clone(), |i| i.label().into_owned());
                match &sound.from {
                    Some(from) if !matches!(from, SoundRef::Instrument { .. }) => format!("{synth} \u{b7} {}", from.name()),
                    _ => synth,
                }
            }
            Source::External(ext) => format!("ext \u{b7} {} ch {}", ext.port_label(), ext.channel + 1),
        }
    }
}

impl Sound {
    /// `instrument`'s panel `params`, copied from `from`; `None` for an
    /// instrument a layer cannot hold.
    #[must_use]
    pub fn new(instrument: InstrumentType, params: Vec<f32>, from: Option<SoundRef>) -> Option<Self> {
        if !can_layer(instrument) {
            return None;
        }
        let discrete = crate::session::selectors_of(instrument, &params);
        Some(Self { instrument: crate::session::instrument_key(instrument).into_owned(), from, params, discrete })
    }

    /// The panel as it is to be played: the right length for the
    /// instrument, with the selectors put back where they were chosen —
    /// the same repair a session's track gets on loading.
    #[must_use]
    pub fn panel(&self, instrument: InstrumentType) -> Vec<f32> {
        let mut params = crate::preset::defaults(instrument);
        for (to, from) in params.iter_mut().zip(&self.params) {
            *to = *from;
        }
        crate::session::apply_selectors(instrument, &mut params, &self.discrete);
        params
    }
}

/// Whether `instrument` can be a layer: a built-in that makes its sound
/// from its panel alone. The sampler needs its pads, the sequencer drives
/// rather than plays, an external synth is a layer of its own kind, a
/// plugin's state is not a panel, and a Dream Synth inside a Dream Synth
/// is a loop.
#[must_use]
pub fn can_layer(instrument: InstrumentType) -> bool {
    !matches!(
        instrument,
        InstrumentType::Sampler
            | InstrumentType::Sequencer
            | InstrumentType::External
            | InstrumentType::Plugin(_)
            | InstrumentType::Dream
    )
}

/// A fresh id: sixteen hex digits, from the standard library's own random
/// keys, so two Phosphors making a patch in the same moment still differ.
#[must_use]
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    format!("{:016x}", hasher.finish())
}

/// A note as the panel names it, middle C being C4.
#[must_use]
pub fn note_name(note: i32) -> String {
    match u8::try_from(note) {
        Ok(n) if n < 128 => phosphor_midi::note::note_name(n),
        _ => "--".to_string(),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod fx_tests;
