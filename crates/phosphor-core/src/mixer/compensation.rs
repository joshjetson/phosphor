//! Plugin delay compensation: every path through the mix held back to the
//! latest one, so a track through a plugin that delays its sound stays in
//! time with the rest.
//!
//! Three places a path can be late, and three places it is evened out:
//!
//! * **Tracks.** A track's instrument and inserts can delay it. Each track
//!   is held back to the latest track, after its inserts and before its
//!   fader, so its sends arrive at the buses in time as well.
//! * **Buses.** A bus's inserts delay what comes back from it. Each bus is
//!   held back to the latest bus, and the tracks' direct sum to the master
//!   is held back by that same latest bus, so the returns land on it.
//! * **The master.** Its own inserts delay everything equally, which needs
//!   no evening out; it is only counted, in [`Compensation::total`].
//!
//! The plan is made off the audio thread, where its delay lines are sized,
//! and handed over whole by [`super::MixerCommand::SetCompensation`]. The
//! mixer swaps the new lines in for its old ones and sends the plan, now
//! holding the old lines, back to be dropped (see [`super::Retired`]): the
//! audio thread never allocates or frees one. A mix with no latency anywhere
//! has no lines at all, and is the very same samples it always was.
//!
//! # Changing a delay while the song plays
//!
//! A path's delay can change mid-song — a pitch shifter's mode is the
//! everyday case — and every other path's line then changes with it. A line
//! never starts again empty: each keeps as much of its strip's past as the
//! longest delay the mix could move to ([`Latencies::reach`]), so the new
//! delay reads sound that is already there, and it crosses from the old
//! read to the new over [`RETIME_SECONDS`], the time an effect takes to
//! cross between its own delays, starting in the same block. The whole mix
//! moves together: it plays a moment again (the delay grew) or skips one
//! (it shrank), smoothly, with no gap and no click.

/// How long a line takes to cross from one delay to another. The pitch
/// shifter crosses between its modes in the same time, so a track moving
/// through one and the tracks held back for it move as one.
pub const RETIME_SECONDS: f64 = 0.020;

/// A stereo delay that can change how late it is without a gap: a ring of
/// the strip's recent sound, read some frames back.
pub struct DelayLine {
    left: Vec<f32>,
    right: Vec<f32>,
    /// The next frame written.
    at: usize,
    /// The delay heard, or being crossed to.
    delay: usize,
    /// The delay being crossed from, and how far over, 0 to 1 (1: there).
    from: usize,
    crossed: f64,
    /// How far a crossing goes a frame.
    step: f64,
    /// A delay asked for while a crossing is under way, begun once it lands.
    next: usize,
}

impl DelayLine {
    /// A line delaying by `frames`, keeping no more of the past than that:
    /// the plain delay the tests' late inserts are.
    #[cfg(test)]
    pub(super) fn new(frames: usize) -> Self {
        Self::keeping(frames, frames)
    }

    /// A line delaying by `frames` (none at all is a line that only keeps)
    /// that keeps `room` frames of its strip's past, enough to move to any
    /// delay up to that.
    pub(super) fn keeping(frames: usize, room: usize) -> Self {
        let size = room.max(frames) + 1;
        Self { left: vec![0.0; size], right: vec![0.0; size], at: 0, delay: frames, from: frames, crossed: 1.0, step: 1.0, next: frames }
    }

    /// How many frames it delays by, or is on its way to.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.next
    }

    /// The longest delay it can move to.
    fn room(&self) -> usize {
        self.left.len() - 1
    }

    /// Move to `frames` of delay, crossing over `step` a frame from the
    /// next block on — or, while a crossing is under way, once it lands.
    pub(super) fn retime(&mut self, frames: usize, step: f64) {
        self.next = frames.min(self.room());
        self.step = step;
    }

    /// Take up where `old` left off: its past, and where its delay stands,
    /// then move to this line's own delay. What `old` never kept is
    /// silence, as it would have been in `old`. Once per plan, a frame per
    /// frame of room, which only a chain edit changes.
    pub(super) fn take_over(&mut self, old: &Self, step: f64) {
        let frames = self.next;
        let (size, old_size) = (self.left.len(), old.left.len());
        for back in 1..=size.min(old_size) {
            let (to, from) = (size - back, (old.at + old_size - back) % old_size);
            self.left[to] = old.left[from];
            self.right[to] = old.right[from];
        }
        self.at = 0;
        let room = self.room();
        (self.delay, self.from, self.crossed) = (old.delay.min(room), old.from.min(room), old.crossed);
        self.retime(frames, step);
    }

    /// At the top of a block, a delay asked for begins once any crossing
    /// has landed, as an effect's change of mode does.
    fn begin(&mut self) {
        if self.crossed >= 1.0 && self.next != self.delay {
            (self.from, self.delay, self.crossed) = (self.delay, self.next, 0.0);
        }
    }

    /// Where the frame `back` frames before the one just written sits.
    #[inline]
    fn behind(&self, back: usize) -> usize {
        if self.at >= back { self.at - back } else { self.at + self.left.len() - back }
    }

    /// Write one frame and move the crossing on: the read now, and the one
    /// crossed from with how far over, while crossing.
    #[inline]
    fn write(&mut self, l: f32, r: f32) -> (usize, Option<(usize, f32)>) {
        self.left[self.at] = l;
        self.right[self.at] = r;
        let now = self.behind(self.delay);
        let crossing = (self.crossed < 1.0).then(|| {
            self.crossed = (self.crossed + self.step).min(1.0);
            (self.behind(self.from), self.crossed as f32)
        });
        self.at += 1;
        if self.at == self.left.len() {
            self.at = 0;
        }
        (now, crossing)
    }

    /// Delay a block in place: each sample out is the one that went in
    /// [`DelayLine::frames`] samples ago, or a linear crossing from the old
    /// delay to it.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.begin();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (now, crossing) = self.write(*l, *r);
            (*l, *r) = (self.left[now], self.right[now]);
            // Plain arithmetic rather than `mul_add`, which is a library
            // call on processors without a fused multiply-add.
            if let Some((then, f)) = crossing {
                *l = self.left[then] + f * (*l - self.left[then]);
                *r = self.right[then] + f * (*r - self.right[then]);
            }
        }
    }

    /// Take a block in without giving one out: what a strip heard ahead of
    /// the compensation still goes through its line, so the line holds the
    /// strip's own recent sound — not what it held when it was last used —
    /// the moment the strip is held back again.
    pub fn feed(&mut self, left: &[f32], right: &[f32]) {
        self.begin();
        for (&l, &r) in left.iter().zip(right) {
            self.write(l, r);
        }
    }
}

/// One plan: the line each track, each bus and the tracks' direct sum is
/// held back by — `None` where nothing is.
pub struct Compensation {
    /// Every track's line, by the mixer's track id. Every track is named,
    /// so the old lines of tracks that no longer need one have somewhere to
    /// go back in.
    pub(super) tracks: Vec<(usize, Option<DelayLine>)>,
    /// The tracks' direct sum to the master, held back by the latest bus.
    pub(super) direct: Option<DelayLine>,
    /// Each return's line, by its slot.
    pub(super) buses: [Option<DelayLine>; crate::fx::MAX_RETURNS],
    /// How late everything is heard, in frames: the latest track, the latest
    /// bus and the master's own inserts. What the screen reports.
    pub total: usize,
}

/// Put `plan` in `mixer`'s strips, none made or freed. A strip whose line
/// keeps as much past as the plan's moves its own line to the new delay —
/// nothing at all where the delay is the same — and the plan's goes back
/// unused; otherwise the plan's line takes over from the old one, its past
/// and where its delay stands, and the plan goes back holding the old. A
/// track the plan does not name keeps its line until the next plan does.
/// A walk of the tracks per track the plan names: tens, once per change.
pub(super) fn apply(mixer: &mut super::Mixer, plan: &mut Compensation) {
    fn take(slot: &mut Option<DelayLine>, new: &mut Option<DelayLine>, step: f64) {
        if let (Some(old), Some(line)) = (slot.as_mut(), new.as_mut()) {
            if old.room() == line.room() {
                old.retime(line.frames(), step);
                return;
            }
            line.take_over(old, step);
        }
        std::mem::swap(slot, new);
    }
    let step = 1.0 / (RETIME_SECONDS * f64::from(mixer.sample_rate));
    for (id, line) in &mut plan.tracks {
        if let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) {
            take(&mut track.pdc, line, step);
        }
    }
    take(&mut mixer.direct_pdc, &mut plan.direct, step);
    for (bus, line) in mixer.returns.iter_mut().zip(&mut plan.buses) {
        take(&mut bus.pdc, line, step);
    }
    mixer.pdc_total = plan.total;
}

/// Whether a track is being played live through — the armed track the
/// keyboard plays, or an armed audio track monitoring its input. Such a
/// track is not held back while someone can be playing along on it (see
/// [`super::mix::Pass::live_input`]): what is played has to be heard as it
/// is played, as other DAWs keep monitoring free of compensation.
pub(super) fn is_monitored(handle: &crate::project::TrackHandle, kind: crate::project::TrackKind) -> bool {
    let config = &handle.config;
    config.is_armed()
        && match kind {
            crate::project::TrackKind::Audio => config.is_monitoring(),
            _ => config.is_midi_active(),
        }
}

/// One track's latency, as [`Compensation::plan`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackLatency {
    pub track_id: usize,
    pub frames: usize,
}

/// The latency of every path in a mix, as [`Compensation::plan`] reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Latencies {
    pub tracks: Vec<TrackLatency>,
    /// Each return's inserts, by its slot: `None` for a slot with no return
    /// in it, which is held back by nothing — eight lines for a song of two
    /// returns would run six empty slots every block for no one.
    pub buses: [Option<usize>; crate::fx::MAX_RETURNS],
    /// The master's inserts.
    pub master: usize,
    /// The latest any track's or bus's path could become by turning a
    /// control — a pitch shifter's mode — rather than by editing a chain.
    /// Every line keeps that much of its strip's past, so a delay that
    /// changes mid-song reads sound that is there.
    pub reach: usize,
}

impl Latencies {
    /// Whether any path is late at all, or could become late by a turn of
    /// a control. A mix where none is needs no lines.
    #[must_use]
    pub fn is_late(&self) -> bool {
        self.reach > 0
            || self.master > 0
            || self.buses.iter().any(|&b| b.unwrap_or(0) > 0)
            || self.tracks.iter().any(|t| t.frames > 0)
    }
}

impl Compensation {
    /// The lines that even out `latencies`. Allocates: call it anywhere but
    /// the audio thread.
    #[must_use]
    pub fn plan(latencies: &Latencies) -> Self {
        let latest_track = latencies.tracks.iter().map(|t| t.frames).max().unwrap_or(0);
        let latest_bus = latencies.buses.iter().flatten().copied().max().unwrap_or(0);
        // Where a delay can change, every strip keeps the past it may need,
        // held back or not: a line at no delay passes its strip's sound
        // through untouched.
        let room = latencies.reach.max(latest_track).max(latest_bus);
        let line = |frames: usize| (room > 0).then(|| DelayLine::keeping(frames, room));
        Self {
            tracks: latencies.tracks.iter().map(|t| (t.track_id, line(latest_track - t.frames))).collect(),
            direct: line(latest_bus),
            buses: latencies.buses.map(|frames| frames.and_then(|frames| line(latest_bus - frames))),
            total: latest_track + latest_bus + latencies.master,
        }
    }
}

/// A song's first two returns' latencies, the other slots empty.
#[cfg(test)]
pub(super) fn two_returns(a: usize, b: usize) -> [Option<usize>; crate::fx::MAX_RETURNS] {
    let mut buses = [None; crate::fx::MAX_RETURNS];
    buses[0] = Some(a);
    buses[1] = Some(b);
    buses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_delays_by_its_length_across_blocks() {
        let mut line = DelayLine::new(3);
        let mut left: Vec<f32> = (1..=5).map(|i| i as f32).collect();
        let mut right = left.clone();
        line.process(&mut left[..2], &mut right[..2]);
        line.process(&mut left[2..], &mut right[2..]);
        assert_eq!(left, [0.0, 0.0, 0.0, 1.0, 2.0]);
        assert_eq!(left, right);
    }

    #[test]
    fn every_path_is_held_back_to_the_latest() {
        let latencies = Latencies {
            tracks: vec![TrackLatency { track_id: 4, frames: 64 }, TrackLatency { track_id: 7, frames: 0 }],
            buses: two_returns(10, 0),
            master: 5,
            reach: 0,
        };
        let plan = Compensation::plan(&latencies);
        let frames = |line: &Option<DelayLine>| line.as_ref().map_or(0, DelayLine::frames);
        assert_eq!(plan.tracks.iter().map(|(id, l)| (*id, frames(l))).collect::<Vec<_>>(), [(4, 0), (7, 64)]);
        assert_eq!(frames(&plan.direct), 10, "the direct sum waits for the latest bus");
        assert_eq!(plan.buses.each_ref().map(frames)[..2], [0, 10]);
        assert!(plan.buses[2..].iter().all(Option::is_none), "a slot with no return is held back by nothing");
        assert_eq!(plan.total, 64 + 10 + 5);
    }

    #[test]
    fn a_mix_with_no_latency_has_no_lines() {
        let latencies = Latencies { tracks: vec![TrackLatency { track_id: 0, frames: 0 }], buses: two_returns(0, 0), master: 0, reach: 0 };
        let plan = Compensation::plan(&latencies);
        assert!(plan.tracks.iter().all(|(_, l)| l.is_none()) && plan.direct.is_none());
        assert!(plan.buses.iter().all(Option::is_none) && plan.total == 0);
    }
}
