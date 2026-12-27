//! Groups as a session keeps them: one entry per group, naming its tracks
//! as a run of positions in the file's own track list — the identity a
//! sidechain key uses, for the same reason: the mixer's ids mean nothing
//! between one run and the next.
//!
//! Absent from every session without a group, so those files are what
//! they were before groups existed.

use serde::{Deserialize, Serialize};

use phosphor_core::fx::ReturnSlot;
use phosphor_core::project::TrackKind;

use super::{chain_from_session, chain_to_session, is_false, is_zero, SessionFx};
use crate::state::{NavState, TrackState};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionGroup {
    pub name: String,
    /// The first of its tracks, as a position in the file's track list…
    pub first: usize,
    /// …and how many it holds from there.
    pub count: usize,
    pub volume: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub soloed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    #[serde(default)]
    pub color_index: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pan: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_a: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_b: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<SessionFx>,
    /// The LFOs on the group's strip, as a track's are kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lfos: Vec<crate::lfo::session::SessionLfo>,
}

impl SessionGroup {
    /// Every group in `nav`, its tracks named by `position_of` — a mixer id
    /// to the track's position in the file. A group whose first track is
    /// not written is not either.
    pub(super) fn all(nav: &NavState, position_of: impl Fn(usize) -> Option<usize>) -> Vec<Self> {
        let mut out = Vec::new();
        for (index, group) in nav.tracks.iter().enumerate().filter(|(_, t)| t.is_group()) {
            let members = nav.group_members(index);
            let Some(first) = nav.tracks.get(members.start).and_then(|t| t.mixer_id).and_then(&position_of) else {
                continue;
            };
            out.push(Self {
                name: group.name.clone(),
                first,
                count: members.len(),
                volume: group.volume,
                muted: group.muted,
                soloed: group.soloed,
                folded: group.folded,
                color_index: group.color_index,
                pan: group.pan,
                send_a: group.send(ReturnSlot::at(0)),
                send_b: group.send(ReturnSlot::at(1)),
                fx: chain_to_session(&group.fx_chain),
                lfos: crate::lfo::session::to_session(group),
            });
        }
        out
    }

    /// The group's strip as the file has it — no mixer id or handle yet;
    /// whoever builds it gives it those.
    #[must_use]
    pub fn strip(&self) -> TrackState {
        let mut strip = TrackState::new(&self.name, self.color_index, false, TrackKind::Group, Vec::new());
        strip.volume = self.volume;
        strip.muted = self.muted;
        strip.soloed = self.soloed;
        strip.folded = self.folded;
        strip.pan = self.pan;
        strip.sends[0] = self.send_a;
        strip.sends[1] = self.send_b;
        let (chain, dropped) = chain_from_session(&self.fx);
        if dropped > 0 {
            tracing::warn!("group '{}': {dropped} effect(s) are not in this build", self.name);
        }
        strip.fx_chain = chain;
        let dropped = crate::lfo::session::from_session(&mut strip, &self.lfos);
        if dropped > 0 {
            tracing::warn!("group '{}': {dropped} LFO(s) this build does not know, left out", self.name);
        }
        strip
    }
}
