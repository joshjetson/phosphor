//! A chop being set up: the sound, how it is cut, and where it will land.
//!
//! Nothing in the kit changes until [`super::land::land`] is called with
//! what this holds. The plan carries its own handle on the source sound, so
//! an undo or a pad edit behind it cannot pull the audio out from under the
//! screen — the landing re-checks the kit it lands on, which is the one
//! thing that may have moved.
//!
//! Detection is cached per band. Reading a band walks every frame of the
//! recording, and turning the sensitivity must not — so each band is read
//! the first time it is listened through and every later pick is a walk of
//! 5 ms hops. See [`super::onset`] and [`super::pitch`]. A long recording's
//! band is read on a thread (see [`super::listen`]): until it is handed
//! over the plan [waits](ChopPlan::waiting) and keeps the cuts it had.

use std::sync::Arc;

use phosphor_plugin::sample::{SamplePcm, NUM_PADS};

use super::grid::{self, Division};
use super::land::{self, Feel};
use super::listen::{self, Curve};
use super::markers::{Marker, Markers};
use super::onset::DEFAULT_SENSITIVITY;
use super::played::{self, Played, SameChord};
use super::shortest::Shortest;
use super::Band;
use crate::sampler::{LayerState, SamplerState};

/// How the cuts are decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChopMode {
    /// Where the hits are, heard through a band.
    #[default]
    Transient,
    /// A loop of so many bars, cut at a beat division.
    Grid,
    /// So many slices of the same length.
    Equal,
    /// Where the notes of a clip began, the recording being their render:
    /// see [`super::played`]. Offered only then.
    AsPlayed,
}

impl ChopMode {
    /// Every recording's modes. [`ChopMode::AsPlayed`] joins them for a
    /// render of notes — see [`ChopPlan::modes`].
    pub const ALL: [ChopMode; 3] = [Self::Transient, Self::Grid, Self::Equal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Transient => "transient",
            Self::Grid => "grid",
            Self::Equal => "equal",
            Self::AsPlayed => "as played",
        }
    }
}

/// The key slice one lands on by default: MIDI 36 — C2 here, where middle C
/// is C4 — the key Ableton's and Logic's slicers put it on, which they call
/// C1 because their middle C is C3. The same key under the hand either way.
pub const DEFAULT_FIRST_NOTE: u8 = 36;

/// Equal slices a fresh plan offers.
pub const DEFAULT_SLICES: u32 = 8;

/// Longest loop the grid is told about.
pub const MAX_BARS: u32 = 64;

#[derive(Debug, Clone)]
pub struct ChopPlan {
    /// The sound being chopped: every slice is this layer with its own
    /// window. Its audio is present — [`ChopPlan::new`] refuses otherwise.
    source: LayerState,
    pcm: Arc<SamplePcm>,
    /// Where in the buffer the chop is taken from: the source's own trim,
    /// so a player who trimmed off the count-in chops what they kept.
    region: (u64, u64),
    pub mode: ChopMode,
    pub band: Band,
    /// 0..=1.
    pub sensitivity: f32,
    /// Transient only: keep at most this many cuts, the strongest.
    pub fit: Option<usize>,
    /// Transient only: how short a slice may be — see [`Shortest`].
    pub shortest: Shortest,
    pub bars: u32,
    pub division: Division,
    /// Equal only.
    pub slices: u32,
    /// The pad slice one lands on.
    pub first: usize,
    pub feel: Feel,
    /// Also write a clip that replays the recording through the slices.
    /// See [`super::replay`].
    pub clip: bool,
    markers: Markers,
    /// How many cuts detection proposed before a fit thinned them — what a
    /// fit is walked against.
    proposed: usize,
    /// The slice under the cursor, by its cut.
    pub selected: usize,
    curves: [Option<Curve>; 5],
    /// The band whose reading the cuts on screen came from — what a
    /// stopped listening goes back to. `None` until one has been read.
    heard: Option<Band>,
    /// A band the cuts are waiting on: a long recording's, being read on
    /// a thread.
    waiting: Option<Band>,
    /// The tempo the slices play at, for a shortest slice measured in
    /// notes: the source's own when it is synced, else the song's.
    tempo: f64,
    /// The chords of the clip the recording is a render of, when it is
    /// one — what [`ChopMode::AsPlayed`] cuts at.
    played: Option<Vec<Played>>,
    /// As played: whether a chord played again shares its key.
    pub same: SameChord,
}

fn band_slot(band: Band) -> usize {
    match band {
        Band::Full => 0,
        Band::Low => 1,
        Band::Mid => 2,
        Band::High => 3,
        Band::Pitch => 4,
    }
}

impl ChopPlan {
    /// A plan over `source`, cut at its hits at the default sensitivity —
    /// or with the settings the last chop landed with, on a run that keeps
    /// them (see [`super::prefs`]). `None` when the sound has no audio
    /// behind it to cut.
    pub fn new(source: LayerState) -> Option<Self> {
        let pcm = Arc::clone(source.pcm.as_ref()?);
        let region = source.region()?;
        let mut plan = Self {
            markers: Markers::new(region.0, region.1, pcm.sample_rate),
            source,
            pcm,
            region,
            mode: ChopMode::default(),
            band: Band::default(),
            sensitivity: DEFAULT_SENSITIVITY,
            fit: None,
            shortest: Shortest::default(),
            bars: 1,
            division: Division::default(),
            slices: DEFAULT_SLICES,
            first: SamplerState::pad_of_note(DEFAULT_FIRST_NOTE).unwrap_or(0),
            feel: Feel::default(),
            clip: false,
            proposed: 0,
            selected: 0,
            curves: Default::default(),
            heard: None,
            waiting: None,
            tempo: 120.0,
            played: None,
            same: SameChord::default(),
        };
        if let Some(kept) = super::prefs::load() {
            super::prefs::apply(&kept, &mut plan);
        }
        plan.redetect();
        Some(plan)
    }

    /// The song's tempo, for a shortest slice measured in notes when the
    /// source has no tempo of its own.
    pub fn set_tempo(&mut self, song_bpm: f64) {
        self.tempo = song_bpm;
    }

    /// Set the grid's bars outright: a clip on the timeline knows how many
    /// it spans.
    pub fn set_bars(&mut self, bars: u32) {
        self.bars = bars.clamp(1, MAX_BARS);
    }

    /// Start the grid's bar count from what the loop's own tempo says its
    /// length is, in the song's bar of `quarters_per_bar` quarter notes —
    /// the guess's own arithmetic. A sound with no tempo keeps one bar.
    pub fn bars_from_tempo(&mut self, quarters_per_bar: f64) {
        let Some(bpm) = self.source.bpm else { return };
        let seconds = (self.region.1 - self.region.0) as f64 / f64::from(self.pcm.sample_rate.max(1.0));
        let bars = crate::stretch::guess::bars_at(bpm, seconds, quarters_per_bar).round();
        self.bars = (bars as u32).clamp(1, MAX_BARS);
    }

    pub fn source(&self) -> &LayerState {
        &self.source
    }

    pub fn pcm(&self) -> &Arc<SamplePcm> {
        &self.pcm
    }

    pub fn region(&self) -> (u64, u64) {
        self.region
    }

    pub fn cuts(&self) -> &[Marker] {
        self.markers.list()
    }

    /// Cuts detection proposed before any fit.
    pub fn proposed(&self) -> usize {
        self.proposed
    }

    /// Propose the cuts again from the settings, keeping every cut the
    /// player placed or moved. A long recording's band not read yet is
    /// [waited for](Self::waiting), the cuts left as they are.
    pub fn redetect(&mut self) {
        let (start, end) = self.region;
        let (proposal, spacing) = match self.mode {
            ChopMode::Transient => {
                let slot = band_slot(self.band);
                if self.curves[slot].is_none() {
                    if listen::is_long(&self.pcm, self.region) {
                        self.waiting = Some(self.band);
                        return;
                    }
                    self.curves[slot] = Curve::read(&self.pcm, self.region, self.band, &mut |_| true);
                }
                let Some(curve) = self.curves[slot].as_ref() else { return };
                self.heard = Some(self.band);
                let bpm = self.source.synced_bpm().unwrap_or(self.tempo);
                (curve.pick(&self.pcm, self.sensitivity), self.shortest.frames(self.pcm.sample_rate, bpm))
            }
            ChopMode::Grid => (grid::beats(&self.pcm, start, end, self.bars, self.division), 0),
            ChopMode::Equal => (grid::equal(&self.pcm, start, end, self.slices), 0),
            ChopMode::AsPlayed => {
                let bpm = self.source.synced_bpm().unwrap_or(self.tempo);
                (self.played_cuts(), self.shortest.frames(self.pcm.sample_rate, bpm))
            }
        };
        self.waiting = None;
        self.markers.propose_spaced(proposal, spacing);
        self.proposed = self.markers.len();
        if let (ChopMode::Transient, Some(count)) = (self.mode, self.fit) {
            self.markers.fit(count);
        }
        self.clamp_selected();
    }

    /// The band the cuts are waiting on, being read on a thread.
    #[must_use]
    pub fn waiting(&self) -> Option<Band> {
        self.waiting
    }

    /// A band read on a thread, handed over: kept, and the cuts proposed
    /// from it when it is the one waited on.
    pub fn install(&mut self, band: Band, curve: Curve) {
        self.curves[band_slot(band)] = Some(curve);
        if self.waiting == Some(band) && self.band == band {
            self.redetect();
        }
    }

    /// The listening stopped: back to the band the cuts came from.
    /// Answers whether there was one — `false` on a first listening, when
    /// nothing has been heard yet and there is nothing to go back to.
    pub fn stop_waiting(&mut self) -> bool {
        self.waiting = None;
        match self.heard {
            Some(band) => {
                self.band = band;
                true
            }
            None => false,
        }
    }

    fn clamp_selected(&mut self) {
        self.selected = self.selected.min(self.markers.len().saturating_sub(1));
    }

    pub fn slices(&self) -> Vec<(u64, u64)> {
        self.markers.slices()
    }

    /// The slice under the cursor.
    pub fn selected_slice(&self) -> Option<(u64, u64)> {
        self.slices().get(self.selected).copied()
    }

    /// Step the cursor through the slices, stopping at both ends.
    pub fn select(&mut self, delta: i32) {
        let last = self.markers.len().saturating_sub(1) as i32;
        self.selected = (self.selected as i32 + delta).clamp(0, last.max(0)) as usize;
    }

    /// `a`: a cut of the player's own in the middle of the slice under the
    /// cursor, or at the region's start when there are no cuts yet. The
    /// cursor moves onto it, ready to be held and walked to the hit.
    pub fn add_cut(&mut self) -> bool {
        let at = match self.selected_slice() {
            Some((start, end)) => start + (end - start) / 2,
            None => self.region.0,
        };
        match self.markers.add(&self.pcm, at) {
            Some(index) => {
                self.selected = index;
                true
            }
            None => false,
        }
    }

    /// `d`: take the cut under the cursor away; its slice joins the one
    /// before.
    pub fn remove_cut(&mut self) -> bool {
        let removed = self.markers.remove(self.selected).is_some();
        if removed {
            self.selected = self.selected.saturating_sub(1);
            self.clamp_selected();
        }
        removed
    }

    /// Move the cut under the cursor, pinning it. Returns where it went.
    pub fn nudge_cut(&mut self, delta: i64, snap: bool) -> Option<u64> {
        self.markers.nudge(&self.pcm, self.selected, delta, snap)
    }

    /// Put the cut under the cursor at `frame`, pinning it — where a drag
    /// takes it. Returns where it went.
    pub fn set_cut(&mut self, frame: u64, snap: bool) -> Option<u64> {
        self.markers.move_to(&self.pcm, self.selected, frame, snap)
    }

    /// The cuts as they stand, to be put back by [`Self::restore_cuts`] —
    /// a drag called off. The plan is not on the undo stack until it
    /// lands, so a gesture taken back is taken back here.
    pub fn cuts_now(&self) -> Markers {
        self.markers.clone()
    }

    pub fn restore_cuts(&mut self, cuts: Markers) {
        self.markers = cuts;
        self.clamp_selected();
    }

    /// The keys the slices will land on, first and last.
    pub fn keys(&self) -> Option<(usize, usize)> {
        let count = self.key_count();
        (count > 0).then(|| (self.first, (self.first + count - 1).min(NUM_PADS - 1)))
    }

    /// The keys the slices will land on, in words: `C2`, or `C2–E2`.
    pub fn keys_label(&self) -> String {
        land::span_label(self.first, self.key_count())
    }

    /// Start the landing where it fits on `state`: C2 when those keys are
    /// free, otherwise the first free run above it, otherwise the first
    /// free run anywhere. Where nothing fits it stays at C2, and the screen
    /// says why before the player asks.
    ///
    /// Asked once, as the screen opens. The keys are the player's to move
    /// after that, and a landing that walked about on its own every time a
    /// setting changed the count would be a landing nobody could aim.
    ///
    /// The reason it exists: a chop of a sound already on the bed — the
    /// slice of a break chopped before, say — would otherwise start on top
    /// of that sound and refuse on the first press, every time.
    pub fn place(&mut self, state: &SamplerState) {
        let count = self.key_count().max(1);
        let home = SamplerState::pad_of_note(DEFAULT_FIRST_NOTE).unwrap_or(0);
        if let Some(first) = (home..NUM_PADS).chain(0..home).find(|&f| land::fits(state, f, count)) {
            self.first = first;
        }
    }

    /// Why this chop cannot land on `state` as it stands, or `None`.
    pub fn refusal(&self, state: &SamplerState) -> Option<String> {
        land::refusal(state, self.key_count(), self.first)
    }

    /// Land it: a slice a key — for a key several slices share, the
    /// longest of them. See [`land::land`].
    pub fn land(&self, state: &mut SamplerState) -> Result<land::Landing, String> {
        let landed = played::representatives(&self.slices(), &self.slice_keys());
        land::land(state, &self.source, &landed, self.first, self.feel)
    }
}

// The plan's as-played half, beside it so it reads the plan's own fields.
#[path = "plan_played.rs"]
mod as_played;

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
