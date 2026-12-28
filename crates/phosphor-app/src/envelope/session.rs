//! A track's automation lanes as a session file keeps them.
//!
//! Each lane by the words its control is named by — the LFOs' words,
//! `instrument/31`, `fx/2/11`, `mix/pan`, and `mix/mute` — with its points
//! as `{"t": tick, "v": place on the travel}`, a bend and a hold written
//! only where a segment has one. Absent from every track that has none, so
//! a song without automation is the file it always was. A lane with no
//! points is not written: it is a view, not automation.

use serde::{Deserialize, Serialize};

use super::{Lane, Param};
use crate::state::TrackState;

/// The words mute's lane is kept under.
const MUTE_KEY: &str = "mix/mute";

/// One lane, written down.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionLane {
    pub target: String,
    pub points: Vec<SessionPoint>,
    /// A plugin's own id for the control, on a lane on a plugin's: the
    /// place in `target` is where the panel had it. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param_id: Option<u32>,
    /// The instrument a lane on an instrument's control was made on, when
    /// the track plays another one now. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument: Option<String>,
    /// The player's setting of a lane-carried instrument or effect control:
    /// a hosted plugin saves its own state wherever the lane last set it,
    /// and this is how the song puts the setting back, as an LFO's base
    /// does. Absent on the strip's lanes, whose settings are saved anyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<f32>,
}

/// One point, written down.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct SessionPoint {
    pub t: i64,
    pub v: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bend: f32,
    #[serde(default, skip_serializing_if = "crate::session::is_false")]
    pub hold: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// The words `param` is kept under.
#[must_use]
pub fn param_key(param: Param) -> String {
    match param {
        Param::Control(target) => crate::lfo::session::target_key(target),
        Param::Mute => MUTE_KEY.into(),
    }
}

/// [`param_key`] read back; `None` for words this build does not know.
#[must_use]
pub fn param_from_key(key: &str) -> Option<Param> {
    if key == MUTE_KEY {
        return Some(Param::Mute);
    }
    crate::lfo::session::target_from_key(key).map(Param::Control)
}

/// A track's lanes, written down: those with points.
#[must_use]
pub fn to_session(track: &TrackState) -> Vec<SessionLane> {
    let bases = super::bases(track);
    (0..track.automation.len())
        .filter_map(|i| Some((i, track.automation.get(i)?)))
        .filter(|(_, lane)| !lane.points.is_empty())
        .map(|(i, lane)| SessionLane {
            target: param_key(lane.param),
            points: lane
                .points
                .iter()
                .map(|p| SessionPoint { t: p.tick, v: p.position, bend: p.bend, hold: p.hold })
                .collect(),
            param_id: lane.param_id,
            instrument: lane.unknown_maker.clone().or_else(|| {
                lane.made_on
                    .filter(|made_on| track.instrument_type != Some(*made_on))
                    .map(crate::midi_learn::target::instrument_word)
            }),
            base: bases.iter().find(|(at, _)| *at == i).map(|&(_, v)| v),
        })
        .collect()
}

/// `saved` onto `track`, whose panel, effects and strip are already laid.
/// Points are put back in order, one a tick, each on the travel. Answers
/// how many lanes were left out — words this build does not know, a second
/// lane on one control, or more than a track holds.
pub fn from_session(track: &mut TrackState, saved: &[SessionLane]) -> usize {
    let mut dropped = 0;
    for stored in saved {
        let Some(param) = param_from_key(&stored.target).filter(|p| track.automation.find(*p).is_none()) else {
            dropped += 1;
            continue;
        };
        let mut lane = Lane::on(track, param);
        if let Some(word) = &stored.instrument {
            lane.made_on = crate::midi_learn::target::instrument_from_word(word);
            // A maker this build does not know is no instrument it plays:
            // the lane waits, its word kept to be saved back.
            if lane.made_on.is_none() {
                lane.unknown_maker = Some(word.clone());
            }
        }
        lane.param_id = stored.param_id.or(lane.param_id);
        for p in &stored.points {
            let at = lane.write(p.t.max(0), if p.v.is_finite() { p.v } else { 0.0 });
            lane.points[at].bend = if p.bend.is_finite() { p.bend.clamp(-1.0, 1.0) } else { 0.0 };
            lane.points[at].hold |= p.hold;
        }
        let Some(index) = track.automation.add(lane) else {
            dropped += 1;
            continue;
        };
        if let Some(base) = stored.base.filter(|b| b.is_finite()) {
            super::put_bases(track, &[(index, base)]);
        }
    }
    dropped
}
