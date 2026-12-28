//! The once-a-frame follow: what tells the engine the lanes, and what sees
//! the player override one.
//!
//! **One road to the engine.** Before each frame, every track's lanes are
//! compared with what its engine track was last sent — by the lanes' stamp
//! ([`super::Lanes::rev`]) and by where each lane's control is now — and a
//! track whose lanes differ is sent them whole. An edit, an undo, an
//! instrument swapped, an effect moved, a plugin's panel arriving, an
//! override, a re-enable: every cause takes the same road, so nothing that
//! changes a lane can forget to tell the engine.
//!
//! **The override watch.** Each automated control's setting is compared
//! with the one seen the frame before; a change is the player turning it —
//! by a key, the mouse, a learned MIDI knob, the Deck, whatever path — and
//! its lane is overridden until re-enabled, as Ableton does. Not saved: a
//! song opens playing what is drawn. The same watch is where recording a
//! knob into its lane will look (roadmap item 2).
//!
//! UI-free, and cheap: per frame, a comparison per lane and a short list
//! per automated track; points are copied only when a track is sent.

use std::collections::{HashMap, HashSet};

use phosphor_core::mixer::MixerCommand;
use phosphor_core::modulation::Taper;

use super::{engine_lanes, resolved, setting, taper, Param};
use crate::state::TrackState;

/// What a track's engine was last sent: the lanes' stamp, whether its
/// slot was lent, and each lane as resolved then — the part of a lane that
/// can change with no edit to its points.
#[derive(Debug, Clone, PartialEq)]
struct Sent {
    rev: u64,
    lent: bool,
    resolved: Vec<Resolved>,
}

/// One lane as the engine would play it, its points aside: its control
/// now, that control's travel and setting, and whether it is overridden.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Resolved {
    param: Option<Param>,
    taper: Option<Taper>,
    setting: Option<f32>,
    overridden: bool,
}

/// A control a lane draws, as the screen marks it: overridden or playing,
/// and where the lane has it at the playhead while it plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Automated {
    pub overridden: bool,
    pub position: Option<f32>,
}

impl crate::state::NavState {
    /// What the screen shows of `param` on `track` with the playhead where
    /// the transport last said: `None` when no lane with points draws it;
    /// else whether it is overridden and, while it plays, its place on the
    /// travel there. A walk of the track's lanes per control drawn.
    #[must_use]
    pub fn automated(&self, track: &TrackState, param: Param) -> Option<Automated> {
        let index = (0..track.automation.len()).find(|&i| {
            track.automation.get(i).is_some_and(|l| !l.points.is_empty()) && resolved(track, i) == Some(param)
        })?;
        let overridden = track.mixer_id.is_some_and(|id| self.automation.follow.is_overridden(id, param));
        let position = (!overridden).then(|| track.automation.get(index)?.position_at(self.playhead_ticks)).flatten();
        Some(Automated { overridden, position })
    }
}

/// The follow's memory, kept with the screen's state.
#[derive(Debug, Default)]
pub struct Follow {
    sent: HashMap<usize, Sent>,
    /// Each automated control's setting as last seen, by track id.
    seen: HashMap<(usize, Param), f32>,
    /// The lanes the player has overridden, by track id and control.
    overridden: HashSet<(usize, Param)>,
}

impl Follow {
    /// Look at every track once: overrides first, then whatever the engine
    /// has to be told. `lent` is the track whose instrument slot is lent to
    /// another instrument for the moment (a sampler's source mode), whose
    /// instrument lanes wait.
    pub fn follow(&mut self, tracks: &[TrackState], lent: Option<usize>) -> Vec<MixerCommand> {
        let mut out = Vec::new();
        for (index, track) in tracks.iter().enumerate() {
            let Some(id) = track.mixer_id else { continue };
            self.watch(id, track);
            let now = self.sent_for(id, track, lent == Some(index));
            let had = self.sent.get(&id);
            let empty = now.resolved.is_empty();
            if had == Some(&now) || (had.is_none() && empty) {
                continue;
            }
            let lanes = engine_lanes(track, |p| self.overridden.contains(&(id, p)), lent == Some(index));
            out.extend(super::command(track, lanes));
            if empty {
                self.sent.remove(&id);
            } else {
                self.sent.insert(id, now);
            }
        }
        // Tracks gone take what was kept for them — looked for only while
        // something is kept, so a song without automation does nothing.
        if !(self.sent.is_empty() && self.seen.is_empty() && self.overridden.is_empty()) {
            let live: HashSet<usize> = tracks.iter().filter_map(|t| t.mixer_id).collect();
            self.sent.retain(|id, _| live.contains(id));
            self.seen.retain(|(id, _), _| live.contains(id));
            self.overridden.retain(|(id, _)| live.contains(id));
        }
        out
    }

    /// The overrides a frame's turns made: a control whose setting moved
    /// since the last frame, under a lane with points.
    fn watch(&mut self, id: usize, track: &TrackState) {
        for index in 0..track.automation.len() {
            if track.automation.get(index).is_none_or(|lane| lane.points.is_empty()) {
                continue;
            }
            let Some(param) = resolved(track, index) else { continue };
            let Some(now) = setting(track, param) else { continue };
            if self.seen.insert((id, param), now).is_some_and(|was| was.to_bits() != now.to_bits()) {
                self.overridden.insert((id, param));
            }
        }
    }

    /// What the engine of track `id` would be sent now, its points aside.
    fn sent_for(&self, id: usize, track: &TrackState, lent: bool) -> Sent {
        let resolved = (0..track.automation.len())
            .filter(|&i| track.automation.get(i).is_some_and(|lane| !lane.points.is_empty()))
            .map(|i| {
                let param = resolved(track, i);
                Resolved {
                    param,
                    taper: param.and_then(|p| taper(track, p).ok()),
                    setting: param.and_then(|p| setting(track, p)),
                    overridden: param.is_some_and(|p| self.overridden.contains(&(id, p))),
                }
            })
            .collect();
        Sent { rev: track.automation.rev(), lent, resolved }
    }

    /// Whether the lane on `param` of track `id` is overridden.
    #[must_use]
    pub fn is_overridden(&self, id: usize, param: Param) -> bool {
        self.overridden.contains(&(id, param))
    }

    /// Whether any lane is overridden: the transport's `auto` cell shows.
    #[must_use]
    pub fn any_overridden(&self) -> bool {
        !self.overridden.is_empty()
    }

    /// The lane on `param` of track `id` plays again. Answers whether it
    /// was overridden.
    pub fn reenable(&mut self, id: usize, param: Param) -> bool {
        self.overridden.remove(&(id, param))
    }

    /// Every lane plays again. Answers how many were overridden.
    pub fn reenable_all(&mut self) -> usize {
        let count = self.overridden.len();
        self.overridden.clear();
        count
    }

    /// A new song: nothing sent, seen or overridden — the build sends each
    /// track its lanes, and the first frame takes up from there.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The engine was rebuilt for track `id` (a build sends its lanes):
    /// what it holds is no longer what was last sent from here.
    pub fn resend(&mut self, id: usize) {
        self.sent.remove(&id);
    }
}
