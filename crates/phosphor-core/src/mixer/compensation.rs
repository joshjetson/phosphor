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

/// A stereo delay of a fixed number of frames.
pub struct DelayLine {
    left: Vec<f32>,
    right: Vec<f32>,
    at: usize,
}

impl DelayLine {
    /// A line delaying by `frames`, which must be more than zero.
    pub(super) fn new(frames: usize) -> Self {
        Self { left: vec![0.0; frames], right: vec![0.0; frames], at: 0 }
    }

    /// How many frames it delays by.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.left.len()
    }

    /// Delay a block in place: each sample out is the one that went in
    /// [`DelayLine::frames`] samples ago.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.left.len();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            std::mem::swap(l, &mut self.left[self.at]);
            std::mem::swap(r, &mut self.right[self.at]);
            self.at += 1;
            if self.at == len {
                self.at = 0;
            }
        }
    }

    /// Take a block in without giving one out: what a strip heard ahead of
    /// the compensation still goes through its line, so the line holds the
    /// strip's own recent sound — not what it held when it was last used —
    /// the moment the strip is held back again.
    pub fn feed(&mut self, left: &[f32], right: &[f32]) {
        let len = self.left.len();
        for (&l, &r) in left.iter().zip(right) {
            self.left[self.at] = l;
            self.right[self.at] = r;
            self.at += 1;
            if self.at == len {
                self.at = 0;
            }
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

/// Put `plan` in `mixer`'s strips. Every line swapped, none made or freed:
/// the plan goes back holding the lines it replaced — or, where a strip's
/// line is already the length the plan wants, the plan's own unused one, so
/// a re-plan that changes nothing for a strip leaves its sound alone. A
/// track the plan does not name keeps its line until the next plan does.
/// A walk of the tracks per track the plan names: tens, once per change.
pub(super) fn apply(mixer: &mut super::Mixer, plan: &mut Compensation) {
    fn take(slot: &mut Option<DelayLine>, new: &mut Option<DelayLine>) {
        if slot.as_ref().map(DelayLine::frames) != new.as_ref().map(DelayLine::frames) {
            std::mem::swap(slot, new);
        }
    }
    for (id, line) in &mut plan.tracks {
        if let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) {
            take(&mut track.pdc, line);
        }
    }
    take(&mut mixer.direct_pdc, &mut plan.direct);
    for (bus, line) in mixer.returns.iter_mut().zip(&mut plan.buses) {
        take(&mut bus.pdc, line);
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
}

impl Latencies {
    /// Whether any path is late at all. A mix where none is needs no lines.
    #[must_use]
    pub fn is_late(&self) -> bool {
        self.master > 0 || self.buses.iter().any(|&b| b.unwrap_or(0) > 0) || self.tracks.iter().any(|t| t.frames > 0)
    }
}

impl Compensation {
    /// The lines that even out `latencies`. Allocates: call it anywhere but
    /// the audio thread.
    #[must_use]
    pub fn plan(latencies: &Latencies) -> Self {
        let line = |frames: usize| (frames > 0).then(|| DelayLine::new(frames));
        let latest_track = latencies.tracks.iter().map(|t| t.frames).max().unwrap_or(0);
        let latest_bus = latencies.buses.iter().flatten().copied().max().unwrap_or(0);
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
        let latencies = Latencies { tracks: vec![TrackLatency { track_id: 0, frames: 0 }], buses: two_returns(0, 0), master: 0 };
        let plan = Compensation::plan(&latencies);
        assert!(plan.tracks.iter().all(|(_, l)| l.is_none()) && plan.direct.is_none());
        assert!(plan.buses.iter().all(Option::is_none) && plan.total == 0);
    }
}
