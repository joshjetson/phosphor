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
//! cross between its own delays, starting in the same block — after the
//! same wait, when the effect has to get ready first ([`Compensation::wait`]).
//! The whole mix moves together: it plays a moment again (the delay grew)
//! or skips one (it shrank), smoothly, with no gap and no click. When a
//! chain edit has every line keep more past, the bigger lines take over a
//! strip a block ([`grow`]), never all at once.

pub use super::delay_line::{DelayLine, RETIME_SECONDS};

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
    /// Frames every line waits before it crosses to its new delay: the
    /// time the effect that moved waits too (a pitch shifter priming its
    /// clean mode), so the two still cross in the same block. Set by the
    /// caller; none for a plan of its own.
    pub wait: usize,
}

/// Put `plan` in `mixer`'s strips, none made or freed, every line moving
/// to its new delay from the next block. A strip whose line keeps at least
/// as much past as the plan's moves its own line, and the plan's goes back
/// unused; a strip with no line, or one the plan takes away, swaps. A
/// strip whose line keeps less moves its own as far as it reaches for now,
/// and the plan's bigger line takes over later, a few a block ([`grow`]):
/// the answer is whether any is left to, and then the mixer keeps the plan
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
    mixer.pdc_total = plan.total;
    grows
}

/// How far a crossing goes a frame at the mixer's rate.
fn step(mixer: &super::Mixer) -> f64 {
    1.0 / (RETIME_SECONDS * f64::from(mixer.sample_rate))
}

/// Frames of past the lines that grow copy in one block, past the first:
/// a strip a block at a pitch shifter's reach. Measured on an M1 Max, a
/// take-over of 32 768 frames is 78 µs, 2.9% of a 128-frame block, so this
/// is about 1.5% — rather than every strip's at once, which for a big song
/// was more than a whole block.
const GROWTH_PER_BLOCK: usize = 16_384;

/// At the top of a block, while the mixer keeps a plan whose lines are
/// bigger than the strips', the next few take over from the strips' own
/// (at least one a block, so it always finishes); once none is left the
/// plan goes home holding the old lines. A line waiting its turn has gone
/// on being written and read meanwhile, so it hands over its whole past.
pub(super) fn grow(mixer: &mut super::Mixer) {
    fn adopt(slot: &mut Option<DelayLine>, new: &mut Option<DelayLine>, budget: &mut usize) -> bool {
        let (Some(old), Some(line)) = (slot.as_mut(), new.as_mut()) else { return false };
        if line.room() <= old.room() {
            return false;
        }
        let cost = old.room() + 1;
        if cost > *budget && *budget < GROWTH_PER_BLOCK {
            return true;
        }
        *budget = budget.saturating_sub(cost);
        line.take_over(old);
        std::mem::swap(slot, new);
        false
    }
    let Some(mut plan) = mixer.growing.take() else { return };
    let mut budget = GROWTH_PER_BLOCK;
    let mut left = false;
    for (id, line) in &mut plan.tracks {
        if let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) {
            left |= adopt(&mut track.pdc, line, &mut budget);
        }
    }
    left |= adopt(&mut mixer.direct_pdc, &mut plan.direct, &mut budget);
    for (bus, line) in mixer.returns.iter_mut().zip(&mut plan.buses) {
        left |= adopt(&mut bus.pdc, line, &mut budget);
    }
    if left {
        mixer.growing = Some(plan);
    } else {
        mixer.retire(super::Retired::Compensation(plan));
    }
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
