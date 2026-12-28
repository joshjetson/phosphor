//! The recorder on the song: a run begun and ended, each frame's look at
//! the controls and at the writes under way, and the run's undo step.

use std::time::Instant;

use super::super::{find_live, name, set_setting, takes_lanes, taper, value_of, Lane, Param, Refusal};
use super::touch::Touch;
use super::{Mode, Run, LET_GO};
use crate::state::undo::StateSlice;
use crate::state::{elide_right, NavState, TrackState};

/// What a frozen track's knobs say to a recording.
pub const FROZEN: &str = "frozen \u{00b7} unfreeze to record its knobs";

/// What a switch's throw says when it holds over throws already there.
pub const REPLACES: &str = "holds to the next throw, over later ones";

/// Where a turn lands: the tick it was heard at, and when it came.
#[derive(Clone, Copy)]
struct When {
    tick: i64,
    now: Instant,
}

impl NavState {
    /// Whether a run should be on: armed, the song playing on the song's
    /// screen, no count-in under way.
    fn run_wanted(&self) -> bool {
        let record = &self.automation.record;
        record.armed
            && !self.playground_screen.open
            && record.clock.as_deref().is_some_and(|clock| clock.is_playing() && !clock.is_counting_in())
    }

    /// The transport's tick now, if there is one.
    fn clock_tick(&self) -> Option<i64> {
        self.automation.record.clock.as_deref().map(phosphor_core::transport::Transport::position_ticks)
    }

    /// Once a frame, before the follow: a run begun or ended, and each
    /// write under way held, let go or ended at the loop's wrap. What the
    /// settings are now is taken as seen: a change between inputs — a
    /// plugin reading back a rounded value — is no hand on a knob.
    pub fn record_frame(&mut self, now: Instant) {
        let wanted = self.run_wanted();
        match (self.automation.record.run.is_some(), wanted) {
            (false, true) => self.begin_run(),
            (true, false) => {
                self.end_run(false);
            }
            (true, true) => {
                // Not in the middle of an input (an undo or a rebuild runs
                // a frame's follow): its own turns are still to be written.
                if self.automation.record.depth == 0 {
                    self.take_settings();
                }
                self.tend_touches(now);
            }
            (false, false) => {}
        }
    }

    /// A run begun: every control's setting taken as the first look. A
    /// track's lanes are kept for the undo step when the run first writes
    /// on it, so whatever happened to them before then is in its before.
    fn begin_run(&mut self) {
        let last_tick = self.clock_tick().unwrap_or(self.playhead_ticks);
        let mark = self.undo_stack.newest_id();
        self.automation.record.run = Some(Run { last_tick, mark, ..Run::default() });
        self.automation.record.absolute.clear();
        self.take_settings();
    }

    /// Every control's setting taken as seen.
    fn take_settings(&mut self) {
        let record = &mut self.automation.record;
        for track in &self.tracks {
            if let Some(id) = track.mixer_id.filter(|_| takes_lanes(track)) {
                record.seen.take(id, track);
            }
        }
    }

    /// A player's input about to be handled, played at `tick` — `None`
    /// while the song is stopped. A run the song asks for begins first, so
    /// the input's own turn is its first.
    pub fn open_record_input(&mut self, tick: Option<i64>) {
        self.automation.record.depth += 1;
        if self.automation.record.depth > 1 {
            return;
        }
        if self.automation.record.run.is_none() && self.run_wanted() {
            self.begin_run();
        } else if self.automation.record.run.is_some() {
            // Only what the input itself turns is a turn: a plugin's read
            // back since the last frame is taken as it is.
            self.take_settings();
        }
        self.automation.record.input = tick;
    }

    /// The input handled: the turns it made written, at its tick.
    pub fn close_record_input(&mut self, now: Instant) {
        let record = &mut self.automation.record;
        if record.depth == 0 {
            return;
        }
        record.depth -= 1;
        if record.depth > 0 {
            return;
        }
        self.record_turns(now);
        self.automation.record.input = None;
        self.automation.record.written_tracks.clear();
    }

    /// Every turn since the last look, written at the open input's tick.
    /// Run where the follow lands turns — before every undo step — and as
    /// the input closes, so a knob's own step finds its setting put back.
    pub(crate) fn record_turns(&mut self, now: Instant) {
        let Some(tick) = self.automation.record.input else { return };
        if self.automation.record.run.is_none() || !self.run_wanted() {
            return;
        }
        let when = When { tick, now };
        let mut changes = Vec::new();
        for index in 0..self.tracks.len() {
            let track = &self.tracks[index];
            let Some(id) = track.mixer_id.filter(|_| takes_lanes(track)) else { continue };
            changes.clear();
            self.automation.record.seen.changes(id, track, &mut changes);
            for &(param, was, to) in &changes {
                self.record_turn(index, param, (was, to), when);
            }
            self.automation.record.seen.take(id, &self.tracks[index]);
        }
        // An absolute input marks the turn it is about to make, which this
        // look has written: a mark left over would take a later key's step
        // as a place.
        self.automation.record.absolute.clear();
    }

    /// One turn of `param` on track `index`, from `was` to `to`, written
    /// into its lane — made if there is none — and the setting put back.
    fn record_turn(&mut self, index: usize, param: Param, (was, to): (f32, f32), when: When) {
        let map = std::sync::Arc::clone(&self.tempo);
        let track = &mut self.tracks[index];
        let Some(id) = track.mixer_id else { return };
        // A switch is not drawn: it stays where it was turned.
        let Ok(travel) = taper(track, param) else { return };
        if !param.is_strip() && track.frozen.is_some() {
            self.automation.record.words = Some(FROZEN.into());
            return;
        }
        // The track's lanes as the run found them, before its first write.
        if let Some(run) = self.automation.record.run.as_mut() {
            if !run.before.iter().any(|(i, _)| *i == id) {
                run.before.push((id, track.automation.clone()));
            }
        }
        if !self.automation.record.written_tracks.contains(&index) {
            self.automation.record.written_tracks.push(index);
        }
        let lane_at = match find_live(track, param) {
            Some(at) => at,
            None => {
                let lane = Lane::on(track, param);
                let Some(at) = track.automation.add(lane) else {
                    self.automation.record.words = Some(Refusal::Full.words().into());
                    return;
                };
                at
            }
        };
        let absolute = self.automation.record.take_absolute(id, param);
        let Some(lane) = track.automation.get(lane_at) else { return };
        let plays = lane.plays();
        let heard = if plays { lane.position_at(when.tick).unwrap_or(0.0) } else { travel.position(was) };
        let place = if param.steps() {
            // A throw flips what is heard: the setting is put back after
            // every throw, so its own value would mute again and again.
            if super::super::is_muted(heard) { 0.0 } else { 1.0 }
        } else if absolute || !plays {
            travel.position(to)
        } else {
            // A turn from what is heard, as the follow lands one.
            (heard + travel.position(to) - travel.position(was)).clamp(0.0, 1.0)
        };
        let flat = travel.position(was);
        // The setting put back: the recording is the lane's, the setting
        // the player's.
        set_setting(track, param, was, self.automation.follow.pending_mut());
        // Written over, an overridden lane plays again.
        track.automation.reenable(lane_at);
        let Some(lane) = track.automation.get_mut(lane_at) else { return };
        let record = &mut self.automation.record;
        let grab = record.grab;
        let Some(run) = record.run.as_mut() else { return };
        let held = run.touches.iter().position(|t| t.track == id && t.param == param);
        match held {
            Some(k) if run.touches[k].continues(when.tick, &map) => {
                run.touches[k].move_to(lane, (when.tick, place), when.now, &map);
                run.touches[k].grabbed |= grab;
            }
            other => {
                // The loop went round, or the playhead jumped: what it
                // held ends where it got to, and a new write begins.
                if let Some(k) = other {
                    let old = run.touches.remove(k);
                    let end = old.reached;
                    old.finish(lane, end, false, &map);
                }
                // A switch holds each throw to the next, the wrap or stop:
                // throws a pass before made after this one are written
                // over, and the bar says so.
                let replaces = param.steps() && lane.points.iter().any(|p| p.tick > when.tick);
                let mut touch = Touch::begin(lane, id, (heard, flat), (when.tick, place), when.now, &map);
                if replaces {
                    record.words = Some(REPLACES.into());
                }
                touch.grabbed = grab;
                run.touches.push(touch);
                // The lane being written is the one shown under its track —
                // unless that lane row has the keys, whose held point and
                // cursor belong to the lane they are on.
                let drawing = self.automation.editing && self.track_cursor == index;
                if !drawing {
                    self.tracks[index].automation.shown = lane_at;
                }
            }
        }
        if !run.written.contains(&(id, param)) {
            if run.written.is_empty() && record.words.as_deref() != Some(REPLACES) {
                let label = elide_right(&name(&self.tracks[index], param), 12);
                record.words = Some(format!("writing {label} ({}) \u{00b7} u scraps", record.mode.word()));
            }
            run.written.push((id, param));
        }
    }

    /// Each write under way, at the playhead: ended where the loop went
    /// round, let go after a rest in touch, or held, the old points ahead
    /// taken off.
    fn tend_touches(&mut self, now: Instant) {
        let Some(tick) = self.clock_tick() else { return };
        let looping = self.automation.record.clock.as_deref().filter(|c| c.is_looping()).map(|c| c.loop_end());
        let touch_mode = self.automation.record.mode == Mode::Touch;
        let Some(run) = self.automation.record.run.as_mut() else { return };
        run.last_tick = tick;
        let map = std::sync::Arc::clone(&self.tempo);
        let mut k = 0;
        while k < run.touches.len() {
            let touch = &run.touches[k];
            let wrapped = !touch.continues(tick, &map);
            let rested = touch_mode && !touch.param.steps() && !touch.grabbed && now.duration_since(touch.moved) > LET_GO;
            let Some(lane) = lane_of(&mut self.tracks, touch.track, touch.param, wrapped || rested || touch.needs_hold(tick, &map)) else {
                // Its track or control is gone: nothing to hold.
                if !wrapped && !rested {
                    run.touches[k].reach(tick);
                    k += 1;
                } else {
                    run.touches.remove(k);
                }
                continue;
            };
            if wrapped {
                let touch = run.touches.remove(k);
                // A latch lets go at the wrap: carried round, it would
                // flatten the pass before's move. Round the loop, it held
                // to the loop's end; jumped, to where it got.
                let round = tick < touch.reached;
                let end = looping
                    .filter(|&e| round && touch.reached < e)
                    .map_or(touch.reached, |e| (e - 1).max(touch.last().tick));
                touch.finish(lane, end, false, &map);
            } else if rested {
                let touch = run.touches.remove(k);
                touch.finish(lane, tick, true, &map);
            } else {
                run.touches[k].hold_through(lane, tick, &map);
                k += 1;
            }
        }
    }

    /// The value the lane playing `param` of track `track_idx` has at the
    /// transport's tick now — not the last frame's — for a learned knob to
    /// pick up while writing. `None` when no lane plays it.
    #[must_use]
    pub fn heard_now(&self, track_idx: usize, param: Param) -> Option<f32> {
        let track = self.tracks.get(track_idx)?;
        let lane = track.automation.get(find_live(track, param)?).filter(|lane| lane.plays())?;
        let tick = self.clock_tick().unwrap_or(self.playhead_ticks);
        value_of(track, param, lane.position_at(tick)?)
    }

    /// A mouse button down, or up: a touch moved under it lets go as it
    /// comes up.
    pub fn record_grab(&mut self, down: bool) {
        self.automation.record.grab = down;
        if down || self.automation.record.mode != Mode::Touch {
            return;
        }
        let Some(tick) = self.clock_tick() else { return };
        let map = std::sync::Arc::clone(&self.tempo);
        let Some(run) = self.automation.record.run.as_mut() else { return };
        let mut k = 0;
        while k < run.touches.len() {
            let touch = &run.touches[k];
            if !touch.grabbed || touch.param.steps() {
                k += 1;
                continue;
            }
            let touch = run.touches.remove(k);
            if let Some(lane) = lane_of(&mut self.tracks, touch.track, touch.param, true) {
                touch.finish(lane, tick, true, &map);
            }
        }
    }

    /// The run over — the song stopped, the arm off, or (`again`) a step
    /// of something else about to go on the stack, or `u`: every write
    /// ended where it got to, and what the run wrote one undo step. With
    /// `again`, a fresh run carries on at once. Answers whether a step was
    /// made.
    pub fn end_run(&mut self, again: bool) -> bool {
        let Some(mut run) = self.automation.record.run.take() else { return false };
        let map = std::sync::Arc::clone(&self.tempo);
        // Stopped, the playhead is already back at the start: each write
        // ends at the furthest the song played it through.
        for touch in run.touches.drain(..) {
            let end = touch.reached;
            if let Some(lane) = lane_of(&mut self.tracks, touch.track, touch.param, true) {
                touch.finish(lane, end, false, &map);
            }
        }
        self.automation.record.absolute.clear();
        let made = self.commit_run(&run);
        if !again {
            self.automation.record.seen.forget();
            if made {
                self.say_recorded(&run);
            }
        } else if self.run_wanted() {
            self.begin_run();
        }
        made
    }

    /// The run's one undo step: every track it wrote on, its lanes as the
    /// run found them and as they are. Answers whether there was one.
    fn commit_run(&mut self, run: &Run) -> bool {
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut ids: Vec<usize> = Vec::new();
        for &(id, _) in &run.written {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        for id in ids {
            let Some(track_idx) = self.tracks.iter().position(|t| t.mixer_id == Some(id)) else { continue };
            let was = run.before.iter().find(|(i, _)| *i == id).map(|(_, l)| l.clone()).unwrap_or_default();
            let now = self.tracks[track_idx].automation.clone();
            if was == now {
                continue;
            }
            before.push(StateSlice::TrackAutomation { track_idx, lanes: Box::new(was) });
            after.push(StateSlice::TrackAutomation { track_idx, lanes: Box::new(now) });
        }
        if before.is_empty() {
            return false;
        }
        self.push_recorded_step(StateSlice::Group(before), StateSlice::Group(after));
        true
    }

    /// The writes on tracks `rows` (by index) ended and their step taken,
    /// before a change of those tracks is captured: a track deleted,
    /// duplicated or ungrouped keeps a finished write in its step, and the
    /// recording's own step is never lost with the track.
    pub fn end_writes_on_tracks(&mut self, rows: &[usize]) {
        if !self.automation.record.writing() {
            return;
        }
        let ids: Vec<usize> = rows.iter().filter_map(|&row| self.tracks.get(row)?.mixer_id).collect();
        self.end_writes_on(&ids);
    }

    /// The writes the next undo (`undo`) or redo would change ended and
    /// their step taken, before it is applied: the tracks whose lanes its
    /// slice holds, by the track it carries where it carries one, else by
    /// its row; every track for a section's slice. Writes on other tracks —
    /// a latch — carry on.
    pub fn end_writes_for_next(&mut self, undo: bool) {
        if !self.automation.record.writing() {
            return;
        }
        let next = if undo {
            self.undo_stack.done().last().map(|step| &step.before)
        } else {
            self.undo_stack.undone().last().map(|step| &step.after)
        };
        let Some(slice) = next else { return };
        let mut ids = Vec::new();
        if self.lane_ids(slice, &mut ids) {
            self.end_writes_on(&ids);
        } else {
            self.end_run(true);
        }
    }

    /// The mixer ids of the tracks whose lanes `slice` holds, into `ids`.
    /// Answers false for a slice that holds every track's.
    fn lane_ids(&self, slice: &StateSlice, ids: &mut Vec<usize>) -> bool {
        let row = |at: usize| self.tracks.get(at).and_then(|t| t.mixer_id);
        match slice {
            StateSlice::TrackFx { track_idx, .. } | StateSlice::TrackAutomation { track_idx, .. } => {
                ids.extend(row(*track_idx));
            }
            StateSlice::Track { track_idx, track } | StateSlice::TrackGroup { at: track_idx, strip: track, .. } => {
                ids.extend(track.as_ref().and_then(|t| t.mixer_id).filter(|id| self.tracks.iter().any(|t| t.mixer_id == Some(*id))).or_else(|| row(*track_idx)));
            }
            StateSlice::Return { lanes, .. } => ids.extend(lanes.iter().filter_map(|(at, _)| row(*at))),
            StateSlice::Song { .. } | StateSlice::Arrangement { .. } => return false,
            StateSlice::Group(parts) => return parts.iter().all(|part| self.lane_ids(part, ids)),
            _ => {}
        }
        true
    }

    /// Whether the newest undo step is older than this run's writes: `u`
    /// then scraps the run, the newest change there is. A step taken while
    /// the run writes — a point drawn on another track — is newer, and `u`
    /// takes that back while the writes carry on.
    #[must_use]
    pub fn record_owns_top(&self) -> bool {
        self.automation.record.run.as_ref().is_some_and(|run| !run.written.is_empty() && run.mark == self.undo_stack.newest_id())
    }

    /// The writes on the tracks with mixer ids `ids` ended where they got
    /// to, and what the run wrote on those tracks one undo step: an edit of
    /// their lanes is about to be made. The run carries on for every other
    /// track — a latch there holds on to stop or the loop's wrap.
    pub(crate) fn end_writes_on(&mut self, ids: &[usize]) {
        let map = std::sync::Arc::clone(&self.tempo);
        let Some(run) = self.automation.record.run.as_mut() else { return };
        let mut part = Run::default();
        let mut k = 0;
        while k < run.touches.len() {
            if !ids.contains(&run.touches[k].track) {
                k += 1;
                continue;
            }
            let touch = run.touches.remove(k);
            let end = touch.reached;
            if let Some(lane) = lane_of(&mut self.tracks, touch.track, touch.param, true) {
                touch.finish(lane, end, false, &map);
            }
        }
        // What the run kept and wrote on those tracks is the part's: a
        // later write there starts a before of its own.
        (part.before, run.before) = std::mem::take(&mut run.before).into_iter().partition(|(id, _)| ids.contains(id));
        (part.written, run.written) = std::mem::take(&mut run.written).into_iter().partition(|(id, _)| ids.contains(id));
        if self.commit_run(&part) {
            // The newest step is the recording's own: `u` still scraps
            // what the run writes on from here first.
            let newest = self.undo_stack.newest_id();
            if let Some(run) = self.automation.record.run.as_mut() {
                run.mark = newest;
            }
        }
    }

    /// The stop's word: what was recorded, and that `u` takes it back.
    fn say_recorded(&mut self, run: &Run) {
        let words = match run.written.as_slice() {
            [(id, param)] => {
                let Some(track) = self.tracks.iter().find(|t| t.mixer_id == Some(*id)) else { return };
                let control = elide_right(&name(track, *param), 12);
                format!("recorded {control} on {} \u{00b7} u undoes", elide_right(&track.name, 8))
            }
            many => format!("recorded {} lanes \u{00b7} u undoes", many.len()),
        };
        self.automation.record.words = Some(words);
    }

    /// Space A, or Enter on the transport's `write` cell: armed, or not.
    /// Disarmed mid-run, what was written is kept as the run's step.
    pub fn toggle_write_arm(&mut self) -> String {
        let record = &mut self.automation.record;
        record.armed = !record.armed;
        if record.armed {
            return format!("write on ({}) \u{00b7} play, then turn a knob", record.mode.word());
        }
        self.end_run(false);
        "write off".into()
    }

    /// Space W: touch, or latch. Answers what the status bar says; the
    /// caller keeps it as this computer's preference.
    pub fn flip_write_mode(&mut self) -> String {
        let record = &mut self.automation.record;
        record.mode = record.mode.other();
        match record.mode {
            Mode::Touch => "write mode: touch \u{00b7} back when let go".into(),
            Mode::Latch => "write mode: latch \u{00b7} holds to stop".into(),
        }
    }
}

/// The lane on `param` of the track with mixer id `id`, to change (`edit`,
/// which takes a fresh stamp so the engine hears it) or to look at.
fn lane_of(tracks: &mut [TrackState], id: usize, param: Param, edit: bool) -> Option<&mut Lane> {
    let track = tracks.iter_mut().find(|t| t.mixer_id == Some(id))?;
    let at = find_live(track, param)?;
    if edit {
        track.automation.get_mut(at)
    } else {
        track.automation.watch_mut(at)
    }
}
