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
//! with the one its lane saw the frame before; a change is the player
//! turning it — by a key, the mouse, a learned MIDI knob, the Deck,
//! whatever path — and the lane is overridden until re-enabled, as Ableton
//! does. The override is kept on the lane itself ([`super::Lane::overridden`]),
//! so it follows the lane wherever its control goes and is in every copy
//! of the song an export or a freeze renders. Not saved: a song opens
//! playing what is drawn. A turn of a step or two starts from where the
//! lane had the control, not from the setting under it, so the sound never
//! jumps. The same watch is where recording a knob into its lane will look
//! (roadmap item 2).
//!
//! It also keeps, for the frame about to be drawn, what each automated
//! control shows — so a panel asks a map, once a control, not the lanes.
//!
//! UI-free, and cheap: per frame, a comparison per lane and a short list
//! per automated track; points are copied only when a track is sent.

use std::collections::HashMap;

use phosphor_core::mixer::MixerCommand;
use phosphor_core::modulation::Taper;

use super::{engine_lanes, resolved, setting, taper, Param};
use crate::state::TrackState;

/// The most a turn may move a control, as a share of its travel, and still
/// be taken as a turn from where it was — a key's step, a stride, a drag's
/// row. Further — a typed value, a learned knob's absolute position — and
/// the control goes where it was put.
const TURN: f32 = 0.1;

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

/// The follow's memory, kept with the screen's state.
#[derive(Debug, Default)]
pub struct Follow {
    sent: HashMap<usize, Sent>,
    /// Every automated control, by track id, as the last frame found it.
    marks: HashMap<(usize, Param), Automated>,
}

impl Follow {
    /// Look at every track once: overrides first, then whatever the engine
    /// has to be told. `lent` is the track whose instrument slot is lent to
    /// another instrument for the moment (a sampler's source mode), whose
    /// instrument lanes wait; `playhead` is where the marks are read.
    pub fn follow(&mut self, tracks: &mut [TrackState], lent: Option<usize>, playhead: i64) -> Vec<MixerCommand> {
        let mut out = Vec::new();
        self.marks.clear();
        for (index, track) in tracks.iter_mut().enumerate() {
            let Some(id) = track.mixer_id else { continue };
            watch(track, playhead, &mut out);
            for i in 0..track.automation.len() {
                let Some(lane) = track.automation.get(i).filter(|l| !l.points.is_empty()) else { continue };
                let Some(param) = resolved(track, i) else { continue };
                let position = (!lane.overridden).then(|| lane.position_at(playhead)).flatten();
                self.marks.entry((id, param)).or_insert(Automated { overridden: lane.overridden, position });
            }
            let now = sent_for(track, lent == Some(index));
            let had = self.sent.get(&id);
            let empty = now.resolved.is_empty();
            if had == Some(&now) || (had.is_none() && empty) {
                continue;
            }
            out.extend(super::command(track, engine_lanes(track, lent == Some(index))));
            if empty {
                self.sent.remove(&id);
            } else {
                self.sent.insert(id, now);
            }
        }
        // Tracks gone take what was kept for them.
        if !self.sent.is_empty() {
            self.sent.retain(|id, _| tracks.iter().any(|t| t.mixer_id == Some(*id)));
        }
        out
    }

    /// What the screen shows of `param` on the track with mixer id `id`:
    /// `None` when no lane with points draws it.
    #[must_use]
    pub fn mark(&self, id: usize, param: Param) -> Option<Automated> {
        self.marks.get(&(id, param)).copied()
    }

    /// A new song: nothing sent — the build sends each track its lanes,
    /// and the first frame takes up from there.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The engine was rebuilt for track `id` (a build sends its lanes):
    /// what it holds is no longer what was last sent from here.
    pub fn resend(&mut self, id: usize) {
        self.sent.remove(&id);
    }
}

/// The overrides a frame's turns made on `track`: a control whose setting
/// moved since its lane last looked, under a lane with points. A lane with
/// no points, or whose control is nowhere, keeps no record — drawn again,
/// or back on its control, it starts afresh rather than mistaking a change
/// made while it was away for a turn. The engine is told the setting a
/// turn from the lane's place comes to.
///
/// Several automated controls on one track moving in one frame is a sound
/// recalled — a patch picked, a preset loaded — not a hand on a knob: the
/// lanes stay in charge, as in Ableton, and only note what they saw.
fn watch(track: &mut TrackState, playhead: i64, out: &mut Vec<MixerCommand>) {
    let moved = (0..track.automation.len())
        .filter(|&i| {
            let Some(lane) = track.automation.get(i).filter(|l| !l.points.is_empty() && !l.overridden) else { return false };
            let now = resolved(track, i).and_then(|p| setting(track, p));
            lane.seen.zip(now).is_some_and(|(was, now)| was.to_bits() != now.to_bits())
        })
        .count();
    if moved > 1 {
        track.automation.forget_seen();
    }
    for i in 0..track.automation.len() {
        let param = resolved(track, i);
        let Some(lane) = track.automation.watch_mut(i) else { continue };
        let Some(param) = param.filter(|_| !lane.points.is_empty()) else {
            lane.seen = None;
            continue;
        };
        let (was, overridden, from) = (lane.seen, lane.overridden, lane.position_at(playhead));
        let Some(now) = setting(track, param) else { continue };
        let turned = was.is_some_and(|was| was.to_bits() != now.to_bits()) && !overridden;
        let landed = if turned { from_lane(track, param, (was, now), from) } else { now };
        if turned && landed.to_bits() != now.to_bits() {
            super::set_setting(track, param, landed, out);
        }
        if let Some(lane) = track.automation.watch_mut(i) {
            lane.overridden |= turned;
            lane.seen = Some(landed);
        }
    }
}

/// Where a turn of `param` from `was` to `now` lands: the same turn from
/// where the lane had the control (`from`, a place on its travel) when it
/// is a turn of a step or two, so the sound never jumps — or `now`, where
/// it was put, for anything further or for a switch.
fn from_lane(track: &TrackState, param: Param, (was, now): (Option<f32>, f32), from: Option<f32>) -> f32 {
    let (Some(was), Some(from), Ok(taper)) = (was, from, taper(track, param)) else { return now };
    if param.steps() {
        return now;
    }
    let turn = taper.position(now) - taper.position(was);
    if turn.abs() > TURN {
        return now;
    }
    taper.value((from + turn).clamp(0.0, 1.0))
}

/// What the engine of `track` would be sent now, its points aside.
fn sent_for(track: &TrackState, lent: bool) -> Sent {
    let resolved = (0..track.automation.len())
        .filter_map(|i| Some((i, track.automation.get(i).filter(|lane| !lane.points.is_empty())?)))
        .map(|(i, lane)| {
            let param = resolved(track, i);
            Resolved {
                param,
                taper: param.and_then(|p| taper(track, p).ok()),
                setting: param.and_then(|p| setting(track, p)),
                overridden: lane.overridden,
            }
        })
        .collect();
    Sent { rev: track.automation.rev(), lent, resolved }
}

impl crate::state::NavState {
    /// What the screen shows of `param` on `track`, as the last frame's
    /// follow found it: `None` when no lane with points draws it; else
    /// whether it is overridden and, while it plays, its place on the
    /// travel at the playhead. A lookup, per control drawn.
    #[must_use]
    pub fn automated(&self, track: &TrackState, param: Param) -> Option<Automated> {
        self.automation.follow.mark(track.mixer_id?, param)
    }

    /// Whether `track`'s mute switch shows on: a playing mute lane's say at
    /// the playhead, or the player's switch.
    #[must_use]
    pub fn shows_muted(&self, track: &TrackState) -> bool {
        self.automated(track, Param::Mute).and_then(|lane| lane.position).map_or(track.muted, super::is_muted)
    }

    /// Whether any lane in the song is overridden: the transport's `auto`
    /// cell shows.
    #[must_use]
    pub fn any_lane_overridden(&self) -> bool {
        self.tracks.iter().any(|t| t.automation.iter().any(|l| l.overridden && !l.points.is_empty()))
    }

    /// Every overridden lane plays again. Answers how many there were.
    pub fn reenable_all_lanes(&mut self) -> usize {
        self.tracks.iter_mut().map(|t| t.automation.reenable_all()).sum()
    }
}
