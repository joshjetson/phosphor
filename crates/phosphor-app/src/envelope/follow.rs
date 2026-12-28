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
//! playing what is drawn. A turn, of any size, starts from where the lane
//! had the control, not from the setting under it, so the sound never
//! jumps; it is landed as soon as its undo step is taken, so the step holds
//! what is heard. The same watch is where recording a knob into its lane
//! will look (roadmap item 2).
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
#[derive(Default)]
pub struct Follow {
    sent: HashMap<usize, Sent>,
    /// Every automated control, by track id, as the last frame found it.
    marks: HashMap<(usize, Param), Automated>,
    /// What a turn landed between frames tells the engine — the setting a
    /// turn from the lane's place comes to — sent ahead of the frame's own.
    pending: Vec<MixerCommand>,
    /// Lanes an absolute input took over since the last undo step, by
    /// track id and lane index: the next step keeps them as its own.
    taken: Vec<(usize, usize)>,
}

/// The engine's commands print nothing of themselves: the count stands in.
impl std::fmt::Debug for Follow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Follow")
            .field("sent", &self.sent)
            .field("marks", &self.marks)
            .field("pending", &self.pending.len())
            .field("taken", &self.taken)
            .finish()
    }
}

impl Follow {
    /// Look at every track once: overrides first, then whatever the engine
    /// has to be told. `lent` is the track whose instrument slot is lent to
    /// another instrument for the moment (a sampler's source mode), whose
    /// instrument lanes wait; `playhead` is where the marks are read.
    pub fn follow(&mut self, tracks: &mut [TrackState], lent: Option<usize>, playhead: i64) -> Vec<MixerCommand> {
        let mut out = std::mem::take(&mut self.pending);
        // A take-over no undo step claimed within its frame belongs to none.
        self.taken.clear();
        self.marks.clear();
        for (index, track) in tracks.iter_mut().enumerate() {
            let Some(id) = track.mixer_id else { continue };
            // Overridden between undo steps, by a road that takes none: no
            // step to keep it in.
            watch(track, playhead, &mut out, &mut Vec::new());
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

    /// What the engine is to be told ahead of the next frame's own
    /// commands: where the recorder puts a setting back.
    pub(super) fn pending_mut(&mut self) -> &mut Vec<MixerCommand> {
        &mut self.pending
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
/// A sound recalled — a preset, a factory patch, a bank, an undo — is no
/// hand on a knob: every road that recalls one forgets what the lanes saw
/// ([`super::Lanes::forget_seen`]) before this looks, so the lanes stay in
/// charge, as in Ableton. An absolute input — a typed value, a learned
/// knob's position, a click on a place — overrides its lane itself
/// ([`crate::state::NavState::take_over_lane`]) and goes where it was put.
///
/// The lanes a turn overrode are added to `overrode`, by index.
fn watch(track: &mut TrackState, playhead: i64, out: &mut Vec<MixerCommand>, overrode: &mut Vec<usize>) {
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
        if turned {
            overrode.push(i);
        }
    }
}

/// Where a turn of `param` from `was` to `now` lands: the same turn, of
/// whatever size — a key's step, a stride, a drag of many cells, an
/// encoder's clicks — from where the lane had the control (`from`, a place
/// on its travel), so the sound never jumps. A switch goes where it was
/// put: it has no place between.
fn from_lane(track: &TrackState, param: Param, (was, now): (Option<f32>, f32), from: Option<f32>) -> f32 {
    let (Some(was), Some(from), Ok(taper)) = (was, from, taper(track, param)) else { return now };
    if param.steps() {
        return now;
    }
    let turn = taper.position(now) - taper.position(was);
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

    /// Every turn since the last look landed now — taken from the lane's
    /// place — rather than at the next frame: what an undo step records
    /// as done is then what the player hears, and a redo puts back the
    /// same. The engine is told with the next frame's commands. Answers the
    /// lanes the turns overrode — by track id and lane index — for the
    /// step to keep, so an undo of the turn gives them back their control.
    pub fn land_turns(&mut self) -> Vec<(usize, usize)> {
        // Writing, a turn goes into its lane, its setting put back: the
        // watch below then finds nothing turned.
        self.record_turns(std::time::Instant::now());
        let playhead = self.playhead_ticks;
        let mut overrode = std::mem::take(&mut self.automation.follow.taken);
        let pending = &mut self.automation.follow.pending;
        let mut here = Vec::new();
        for track in &mut self.tracks {
            watch(track, playhead, pending, &mut here);
            if let Some(id) = track.mixer_id {
                overrode.extend(here.drain(..).map(|lane| (id, lane)));
            }
            here.clear();
        }
        overrode
    }

    /// Lanes an undo step kept as overridden by its turn, `overridden` again
    /// (a redo) or playing again (an undo): what was heard either side of
    /// the step. Each looks at its control afresh.
    pub fn set_turned(&mut self, turned: &[(usize, usize)], overridden: bool) {
        for &(id, index) in turned {
            let Some(track) = self.tracks.iter_mut().find(|t| t.mixer_id == Some(id)) else { continue };
            if let Some(lane) = track.automation.watch_mut(index) {
                lane.overridden = overridden;
                lane.seen = None;
            }
        }
    }

    /// An absolute input — a typed value, a learned knob's position, a
    /// drawbar pulled to a place — about to put `param` of track
    /// `track_idx` somewhere: its lane, if one plays it, is overridden
    /// first, so the control goes where it is put rather than a turn from
    /// the lane's place. Answers whether a lane was taken over.
    pub fn take_over_lane(&mut self, track_idx: usize, param: Param) -> bool {
        let Some(index) = self.playing_lane(track_idx, param) else { return false };
        // Writing, the input goes into the lane where it was put, and the
        // lane plays on (see `envelope::record`).
        if self.automation.record.writing() {
            if let Some(id) = self.tracks[track_idx].mixer_id {
                self.automation.record.mark_absolute(id, param);
            }
            return true;
        }
        if let Some(lane) = self.tracks[track_idx].automation.watch_mut(index) {
            lane.overridden = true;
        }
        // Kept by the undo step the input takes, as a turn's is.
        if let Some(id) = self.tracks[track_idx].mixer_id {
            self.automation.follow.taken.push((id, index));
        }
        true
    }

    /// Whether `param` of track `track_idx` is played by a lane now — one
    /// with points, not overridden: what an absolute input takes over.
    #[must_use]
    pub fn lane_plays(&self, track_idx: usize, param: Param) -> bool {
        self.playing_lane(track_idx, param).is_some()
    }

    /// The lane playing `param` of track `track_idx`, by its index.
    fn playing_lane(&self, track_idx: usize, param: Param) -> Option<usize> {
        let track = self.tracks.get(track_idx)?;
        super::find_live(track, param).filter(|&i| track.automation.get(i).is_some_and(|l| !l.points.is_empty() && !l.overridden))
    }

    /// Every overridden lane plays again. Answers how many there were.
    pub fn reenable_all_lanes(&mut self) -> usize {
        self.tracks.iter_mut().map(|t| t.automation.reenable_all()).sum()
    }
}
