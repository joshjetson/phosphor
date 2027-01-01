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
//! cross between its own delays, starting on the same frame — after the
//! same wait, when the effect has to get ready first ([`Compensation::wait`]).
//! The whole mix moves together: it plays a moment again (the delay grew)
//! or skips one (it shrank), smoothly, with no gap and no click. When a
//! chain edit has every line keep more past, the bigger lines take over a
//! slice at a time (`growth`), never all at once.

pub use super::delay_line::{DelayLine, RETIME_SECONDS};

/// A track's lines for what its instrument feeds the returns itself, a
/// line a return slot.
///
/// Such a feed leaves the instrument beside the strip's dry sound, so it is
/// held back by all the strip's dry sound is: the track's inserts' delay
/// and its line's, the two together the latest track's delay — the same
/// frame the dry sound reaches the fader. Boxed so a track stays narrow.
pub type FeedLines = Box<[Option<DelayLine>; crate::fx::MAX_RETURNS]>;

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
    /// The lines a track's instrument's own feeds into the returns are held
    /// back by — a Dream layer's sends — by the mixer's track id, a line a
    /// return slot fed (see [`FeedLines`]).
    pub(super) feeds: Vec<(usize, FeedLines)>,
    /// How late everything is heard, in frames: the latest track, the latest
    /// bus and the master's own inserts. What the screen reports.
    pub total: usize,
    /// How late the master's own inserts make everything, in frames — the
    /// part of [`Compensation::total`] no stem passes through.
    pub master: usize,
    /// Frames every line waits before it crosses to its new delay: the
    /// time the effect that moved waits too (a pitch shifter priming its
    /// clean mode), so the two still cross on the same frame. Set by the
    /// caller; none for a plan of its own.
    pub wait: usize,
}

/// The new delays alone, for a change that leaves every line as it is — a
/// pitch shifter's mode turned, its reach the same: the lines are moved
/// rather than made, so a turn of the mode allocates no line at all.
pub struct Retime {
    /// Every track's new delay, by the mixer's track id.
    tracks: Vec<(usize, usize)>,
    direct: usize,
    buses: [Option<usize>; crate::fx::MAX_RETURNS],
    /// Every track's feed lines' delay, by the mixer's track id: the
    /// latest track's.
    feeds: Vec<(usize, usize)>,
    /// As a plan's.
    pub total: usize,
    pub wait: usize,
}

/// What a change of delay sends with the control that made it: new lines,
/// or the lines as they are told new delays.
pub enum Replan {
    Lines(Box<Compensation>),
    Delays(Box<Retime>),
}

impl Replan {
    /// How late everything is heard after it.
    #[must_use]
    pub fn total(&self) -> usize {
        match self {
            Self::Lines(plan) => plan.total,
            Self::Delays(delays) => delays.total,
        }
    }

    /// Every line to wait `frames` before it crosses.
    pub fn set_wait(&mut self, frames: usize) {
        match self {
            Self::Lines(plan) => plan.wait = frames,
            Self::Delays(delays) => delays.wait = frames,
        }
    }
}

/// Put `plan` in `mixer`'s strips, none made or freed, every line moving
/// to its new delay from the next frame. A strip whose line keeps at least
/// as much past as the plan's moves its own line, and the plan's goes back
/// unused; a strip with no line, or one the plan takes away, swaps. A
/// strip whose line keeps less moves its own as far as it reaches for now,
/// and the plan's bigger line takes over later, bit by bit (`growth`): the
/// answer is whether any is left to, and then the mixer keeps the plan
/// until they have. A track the plan does not name keeps its line until the
/// next plan does. A walk of the tracks per track the plan names: tens,
/// once per change.
pub(super) fn apply(mixer: &mut super::Mixer, plan: &mut Compensation) -> bool {
    fn take(slot: &mut Option<DelayLine>, new: &mut Option<DelayLine>, step: f64, wait: usize) -> bool {
        if let (Some(old), Some(line)) = (slot.as_mut(), new.as_mut()) {
            old.retime(line.frames(), step, wait);
            return line.room() > old.room();
        }
        std::mem::swap(slot, new);
        false
    }
    let (step, wait) = (step(mixer), plan.wait);
    let mut grows = false;
    for (id, line) in &mut plan.tracks {
        if let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) {
            grows |= take(&mut track.pdc, line, step, wait);
        }
    }
    grows |= take(&mut mixer.direct_pdc, &mut plan.direct, step, wait);
    for (bus, line) in mixer.returns.iter_mut().zip(&mut plan.buses) {
        grows |= take(&mut bus.pdc, line, step, wait);
    }
    // A feed line bigger than the one it replaces takes over its past
    // whole, at once: a few of them, where the strips' are many.
    for (id, lines) in &mut plan.feeds {
        let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) else { continue };
        for (slot, new) in track.feed_pdc.iter_mut().zip(lines.iter_mut()) {
            if let (Some(old), Some(line)) = (slot.as_ref(), new.as_mut()) {
                if line.room() > old.room() {
                    line.take_over(old);
                }
            }
            // `take` moves a line that keeps enough past on to its new
            // delay; one that does not gives way to the new one, which now
            // holds its past.
            if take(slot, new, step, wait) {
                std::mem::swap(slot, new);
            }
        }
    }
    mixer.pdc_total = plan.total;
    grows
}

/// Tell `mixer`'s lines `delays`' new delays. A strip with no line is held
/// back by nothing, as the plan that made the lines said.
pub(super) fn retime(mixer: &mut super::Mixer, delays: &Retime) {
    let (step, wait) = (step(mixer), delays.wait);
    for &(id, frames) in &delays.tracks {
        if let Some(line) = mixer.tracks.iter_mut().find(|t| t.id == id).and_then(|t| t.pdc.as_mut()) {
            line.retime(frames, step, wait);
        }
    }
    if let Some(line) = mixer.direct_pdc.as_mut() {
        line.retime(delays.direct, step, wait);
        // A render's stems are held back as the direct sum they are part of.
        if let Some(stems) = mixer.stems.as_mut() {
            stems.retime_direct(delays.direct, step, wait);
        }
    }
    for (bus, frames) in mixer.returns.iter_mut().zip(delays.buses) {
        if let (Some(line), Some(frames)) = (bus.pdc.as_mut(), frames) {
            line.retime(frames, step, wait);
        }
    }
    for &(id, frames) in &delays.feeds {
        let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == id) else { continue };
        for line in track.feed_pdc.iter_mut().flatten() {
            line.retime(frames, step, wait);
        }
    }
    mixer.pdc_total = delays.total;
}

/// How far a crossing goes a frame at the mixer's rate.
fn step(mixer: &super::Mixer) -> f64 {
    1.0 / (RETIME_SECONDS * f64::from(mixer.sample_rate))
}

/// Whether a track is being played live through — the armed track the
/// keyboard plays, or an armed audio track monitoring its input. Such a
/// track is not held back while someone can be playing along on it (see
/// [`super::mix::Pass::live_input`]): what is played has to be heard as it
/// is played, as other DAWs keep monitoring free of compensation.
#[must_use]
pub fn is_monitored(handle: &crate::project::TrackHandle, kind: crate::project::TrackKind) -> bool {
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
    /// Where a turn of a control — a pitch shifter's mode — can move a
    /// delay, the latest any track's or bus's path could become; none where
    /// nothing can (no shifter, plugins alone). Every line then keeps that
    /// much of its strip's past, so a delay that changes mid-song reads
    /// sound that is there.
    pub reach: usize,
    /// The tracks whose instrument feeds the returns itself — a Dream
    /// patch's layers' sends — by track id, a bit a return slot fed: each
    /// is given a line for each, held back as its dry sound is.
    pub feeds: Vec<(usize, u8)>,
}

impl Latencies {
    /// Whether the lines `self` was planned with serve `now` as they are,
    /// told new delays: delays that can move, as far as they could before,
    /// on the same strips.
    #[must_use]
    pub fn keeps_lines(&self, now: &Self) -> bool {
        let strips = |l: &Self| {
            (l.tracks.iter().map(|t| t.track_id).collect::<Vec<_>>(), l.buses.map(|b| b.is_some()), l.feeds.clone())
        };
        self.reach > 0 && self.reach == now.reach && strips(self) == strips(now)
    }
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
        let delays = Retime::of(latencies);
        // Where a delay can move, every strip keeps the past it may need,
        // held back or not — a line at no delay passes its strip's sound
        // through untouched; where none can, only the strips held back have
        // a line, and only as long as their delay.
        let room = latencies.reach;
        let line = |frames: usize| match room {
            0 => (frames > 0).then(|| DelayLine::keeping(frames, frames)),
            room => Some(DelayLine::keeping(frames, room)),
        };
        let feeds = latencies
            .feeds
            .iter()
            .zip(&delays.feeds)
            .map(|(&(id, fed), &(_, frames))| {
                let lines: FeedLines = Box::new(std::array::from_fn(|slot| if fed & (1 << slot) != 0 { line(frames) } else { None }));
                (id, lines)
            })
            .collect();
        Self {
            tracks: delays.tracks.iter().map(|&(id, frames)| (id, line(frames))).collect(),
            direct: line(delays.direct),
            buses: delays.buses.map(|frames| frames.and_then(line)),
            feeds,
            total: delays.total,
            master: latencies.master,
            wait: 0,
        }
    }
}

impl Retime {
    /// Every strip's delay to even out `latencies`. Allocates a little:
    /// call it anywhere but the audio thread.
    #[must_use]
    pub fn of(latencies: &Latencies) -> Self {
        let latest_track = latencies.tracks.iter().map(|t| t.frames).max().unwrap_or(0);
        let latest_bus = latencies.buses.iter().flatten().copied().max().unwrap_or(0);
        Self {
            tracks: latencies.tracks.iter().map(|t| (t.track_id, latest_track - t.frames)).collect(),
            direct: latest_bus,
            buses: latencies.buses.map(|frames| frames.map(|frames| latest_bus - frames)),
            // A feed is held back by the track's inserts and its line
            // together: the latest track's delay, whoever it is.
            feeds: latencies.feeds.iter().map(|&(id, _)| (id, latest_track)).collect(),
            total: latest_track + latest_bus + latencies.master,
            wait: 0,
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
            feeds: Vec::new(),
        };
        let plan = Compensation::plan(&latencies);
        let frames = |line: &Option<DelayLine>| line.as_ref().map_or(0, DelayLine::frames);
        assert_eq!(plan.tracks.iter().map(|(id, l)| (*id, frames(l))).collect::<Vec<_>>(), [(4, 0), (7, 64)]);
        assert_eq!(frames(&plan.direct), 10, "the direct sum waits for the latest bus");
        assert_eq!(plan.buses.each_ref().map(frames)[..2], [0, 10]);
        assert!(plan.buses[2..].iter().all(Option::is_none), "a slot with no return is held back by nothing");
        assert_eq!(plan.total, 64 + 10 + 5);
    }

    /// Where nothing can move a delay (plugins alone), only the late are
    /// held back, each by a line as long as its delay — the plan of old;
    /// where a control can, every strip keeps the room to move in, and a
    /// change keeping that room is sent as delays alone.
    #[test]
    fn only_a_mix_whose_delays_can_move_keeps_room() {
        let fixed = Latencies { tracks: vec![TrackLatency { track_id: 4, frames: 64 }, TrackLatency { track_id: 7, frames: 0 }], ..Latencies::default() };
        let plan = Compensation::plan(&fixed);
        assert!(plan.tracks[0].1.is_none(), "the latest track has a line where nothing can move");
        assert_eq!(plan.tracks[1].1.as_ref().map(|l| (l.frames(), l.room())), Some((64, 64)));
        let movable = Latencies { reach: 500, ..fixed.clone() };
        let plan = Compensation::plan(&movable);
        assert!(plan.tracks.iter().all(|(_, l)| l.as_ref().is_some_and(|l| l.room() == 500)), "a strip without room to move");
        assert!(!fixed.keeps_lines(&fixed), "lines without room were kept for new delays");
        let moved = Latencies { tracks: vec![TrackLatency { track_id: 4, frames: 300 }, TrackLatency { track_id: 7, frames: 0 }], ..movable.clone() };
        assert!(movable.keeps_lines(&moved), "a turn of a control made new lines");
        assert!(!movable.keeps_lines(&Latencies { reach: 900, ..moved }), "more room was not asked for with new lines");
    }

    #[test]
    fn a_mix_with_no_latency_has_no_lines() {
        let latencies = Latencies { tracks: vec![TrackLatency { track_id: 0, frames: 0 }], buses: two_returns(0, 0), master: 0, reach: 0, feeds: Vec::new() };
        let plan = Compensation::plan(&latencies);
        assert!(plan.tracks.iter().all(|(_, l)| l.is_none()) && plan.direct.is_none());
        assert!(plan.buses.iter().all(Option::is_none) && plan.total == 0);
    }
}
