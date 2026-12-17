//! A track's LFOs as a session file keeps them.
//!
//! Each by the words its control is named by — `instrument/31`,
//! `fx/2/11`, `mix/pan` — with the track it is on implied, and with the
//! control's setting beside it: the base, which is what the player set and
//! what the LFO swings round. A plugin saves its own state, and a plugin
//! saved in the middle of a swing holds the swing; the base is how the song
//! puts it back. Absent from every track that has none, so a song without
//! LFOs is the file it always was.

use serde::{Deserialize, Serialize};

use super::{strip_target, Division, Lfo, Shape, Target};
use crate::midi_learn::Mix;
use crate::state::TrackState;

/// One LFO, written down.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionLfo {
    pub target: String,
    pub shape: String,
    pub sync: bool,
    /// The synced rate, by its label (`1/4.`); kept when the LFO runs free,
    /// so flipping sync back finds it.
    pub rate: String,
    /// The free rate in hertz, kept the same way.
    pub hz: f32,
    pub depth: i8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub phase: u16,
    pub seed: u32,
    #[serde(default, skip_serializing_if = "crate::session::is_false")]
    pub muted: bool,
    pub base: f32,
    /// A plugin's own id for the control, on an LFO on a plugin's: the
    /// place in `target` is where the panel had it, and a plugin update
    /// can reorder its panel. Absent on every other LFO.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param_id: Option<u32>,
    /// The instrument an LFO on an instrument's control was made on, when
    /// the track plays another one now (its sequencer's child swapped):
    /// the LFO waits for its own. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument: Option<String>,
}

impl SessionLfo {
    /// The LFO this record holds, or `None` for words this build does not
    /// know.
    fn lfo(&self) -> Option<Lfo> {
        Some(Lfo {
            target: target_from_key(&self.target)?,
            shape: Shape::from_key(&self.shape)?,
            sync: self.sync,
            division: Division::from_label(&self.rate).unwrap_or(Division::DEFAULT),
            hz: self.hz,
            depth: self.depth.clamp(-100, 100),
            phase: self.phase % 360,
            seed: self.seed,
            muted: self.muted,
        })
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_zero(v: &u16) -> bool {
    *v == 0
}

/// The words a target is kept under.
#[must_use]
pub fn target_key(target: Target) -> String {
    let mix = |m: Mix| format!("mix/{}", m.key());
    match target {
        Target::Instrument(param) => format!("instrument/{param}"),
        Target::Effect { slot, param } => format!("fx/{slot}/{param}"),
        Target::Volume => mix(Mix::Volume),
        Target::Pan => mix(Mix::Pan),
        Target::Send(phosphor_core::fx::SendSlot::A) => mix(Mix::SendA),
        Target::Send(phosphor_core::fx::SendSlot::B) => mix(Mix::SendB),
    }
}

/// [`target_key`] read back; `None` for words this build does not know.
#[must_use]
pub fn target_from_key(key: &str) -> Option<Target> {
    let mut parts = key.split('/');
    let target = match parts.next()? {
        "instrument" => Target::Instrument(parts.next()?.parse().ok()?),
        "fx" => Target::Effect { slot: parts.next()?.parse().ok()?, param: parts.next()?.parse().ok()? },
        "mix" => {
            let word = parts.next()?;
            strip_target(Mix::ALL.into_iter().find(|m| m.key() == word)?)
        }
        _ => return None,
    };
    parts.next().is_none().then_some(target)
}

/// A track's LFOs, written down, each with its control's setting.
#[must_use]
pub fn to_session(track: &TrackState) -> Vec<SessionLfo> {
    track
        .lfos
        .iter()
        .filter_map(|(slot, lfo)| Some((track.lfos.place(slot)?, lfo)))
        .map(|(place, lfo)| SessionLfo {
            target: target_key(lfo.target),
            shape: lfo.shape.key().into(),
            sync: lfo.sync,
            rate: lfo.division.label().into(),
            hz: lfo.hz,
            depth: lfo.depth,
            phase: lfo.phase,
            seed: lfo.seed,
            muted: lfo.muted,
            base: super::base(track, lfo.target).unwrap_or_default(),
            param_id: place.param_id,
            instrument: place
                .made_on
                .filter(|made_on| track.instrument_type != Some(*made_on))
                .map(crate::midi_learn::target::instrument_word),
        })
        .collect()
}

/// `saved` onto `track`, whose panel, effects and strip are already laid:
/// each LFO in a place of its own, and each control put back at the
/// setting saved with it. Answers how many were left out — words this
/// build does not know, or more than a track holds.
pub fn from_session(track: &mut TrackState, saved: &[SessionLfo]) -> usize {
    let mut dropped = 0;
    for stored in saved {
        let Some(lfo) = stored.lfo().filter(|lfo| track.lfos.slot_of(lfo.target).is_none()) else {
            dropped += 1;
            continue;
        };
        let mut place = super::Place::on(track, lfo);
        if let Some(word) = &stored.instrument {
            place.made_on = crate::midi_learn::target::instrument_from_word(word);
        }
        place.param_id = stored.param_id.or(place.param_id);
        let Some(slot) = track.lfos.add_place(place) else {
            dropped += 1;
            continue;
        };
        super::put_bases(track, &[(slot, stored.base)]);
    }
    dropped
}
