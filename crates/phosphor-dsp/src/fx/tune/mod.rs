//! Tune: a voice snapped to the notes of the song, live.
//!
//! ```text
//! in ─┬─ tracker (the range's) ── a reading a hop ─┐
//!     │                                            ↓
//!     │   the notes here (the song's, the strip) → target → shift, ramped
//!     │                                            ↓
//!     ├─ engine: read at the ratio, a period skipped or repeated ─┐
//!     └─ dry, read at the same delay ─────────────────────────────┴ mix → out
//! ```
//!
//! This file is the coordinator: the controls, the hop, the ramp, the mix,
//! the bypass and the rest. What the notes are at any moment is the
//! caller's to say ([`Follow`]), since the song's key and chords live
//! outside this crate; the strip's notes on, free and taken out are laid
//! over them here. The tracker is the crate's shared one ([`crate::pitch`]).
//!
//! Every schedule counts samples from the effect's own start — the hops,
//! the ramps, the joins — so a render cut into any blocks is the same
//! render to the bit. Nothing allocates after [`Tune::set_sample_rate`].

mod aim;
mod engine;
mod hiss;
mod latency;
mod params;
mod poly;
mod sounds;
mod target;
#[cfg(test)]
mod tests;

pub use aim::{notes_for, Aim, Follow};
pub use latency::{latency, most_latency, range_latency};
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};
pub use target::{nearest, Notes};

use crate::glide::{Ramp, SMOOTH_SECONDS};
use crate::pitch::PitchTracker;
use engine::{Engine, MOST_SHIFT, SONG_SHIFT};
use hiss::Hiss;
use poly::Chords;
use target::{Shape, Target};

/// How long the bypass takes to cross over: the mixer's own bypass fade.
pub const BYPASS_SECONDS: f64 = 0.008;

/// How long a change of range takes to cross to its new delay: the
/// mixer's own time for crossing from one delay to another, so the tracks
/// held back for this one move with it.
pub const RETIME_SECONDS: f64 = 0.020;

/// One hop of the curve, as MIDI note numbers against the reference A.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hop {
    /// The pitch heard.
    pub heard: Option<f32>,
    /// The pitch put out.
    pub out: Option<f32>,
}

/// What Tune is doing now, for its face.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Now {
    pub note: Option<u8>,
    /// The voice against that note before correction, cents.
    pub cents: f32,
    pub notes: Option<Notes>,
    pub polyphonic: bool,
}

/// Tune.
pub struct Tune {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    /// One tracker a range, built once; the range's listens.
    trackers: Vec<PitchTracker>,
    range: Range,
    engine: Engine,
    target: Target,
    shape: Shape,
    strip: (u16, u16, u16),
    reference: f64,
    hop: usize,
    hop_ms: f64,
    /// The shift now, semitones, ramping over a hop to the one decided.
    shift: f64,
    step: f64,
    ramp_left: usize,
    aim: f64,
    /// The voice's period, samples: the size of a jump.
    period: f64,
    mix: Ramp,
    engaged: Ramp,
    /// What the notes handed in are (see [`Aim`]), and the crossing to or
    /// from the dry at the same delay while it passes.
    aiming: Aim,
    passing: Ramp,
    mix_frames: f64,
    engage_frames: f64,
    /// The input's energy over the hop so far.
    energy: f64,
    hiss: Hiss,
    chords: Chords,
    now: Now,
    /// The dry's last delay after a change of range, how far through the
    /// crossing, and how long.
    dry_leaving: Option<(usize, u32, u32)>,
}

impl Tune {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut tune = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            trackers: Vec::new(),
            range: Range::HighVoice,
            engine: Engine::new(48_000.0, 64),
            target: Target::default(),
            shape: Shape { speed_ms: 0.0, flex: 0.0, humanize: 0.0, vibrato: 0.0, warble: false },
            strip: (0, 0, 0),
            reference: 440.0,
            hop: 1,
            hop_ms: 1.0,
            shift: 0.0,
            step: 0.0,
            ramp_left: 0,
            aim: 0.0,
            period: 0.0,
            mix: Ramp::at(1.0),
            engaged: Ramp::at(1.0),
            aiming: Aim::Song,
            passing: Ramp::at(1.0),
            mix_frames: 1.0,
            engage_frames: 1.0,
            energy: 0.0,
            hiss: Hiss::default(),
            chords: Chords::default(),
            now: Now::default(),
            dry_leaving: None,
        };
        tune.set_sample_rate(sample_rate);
        tune
    }

    /// Rebuild for a new rate. Allocates: called from the effect's `init`,
    /// never while audio runs.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        self.trackers = Range::ALL.iter().map(|r| PitchTracker::tracker(fs, r.hertz().0, r.hertz().1)).collect();
        self.engine = Engine::new(fs, most_latency(fs) + latency::longest_period(Range::Bass, fs));
        self.hop = self.trackers[0].hop();
        self.hop_ms = self.hop as f64 * 1000.0 / fs;
        self.mix_frames = SMOOTH_SECONDS * fs;
        self.engage_frames = BYPASS_SECONDS * fs;
        self.range = range_of(&self.params);
        self.reset();
        self.snap();
    }

    /// Drop every tail and every memory of the voice.
    pub fn reset(&mut self) {
        self.trackers.iter_mut().for_each(PitchTracker::reset);
        self.engine.clear(self.latency());
        self.target.reset();
        (self.shift, self.step, self.ramp_left, self.aim, self.energy) = (0.0, 0.0, 0, 0.0, 0.0);
        self.hiss = Hiss::default();
        self.period = latency::longest_period(self.range, self.sample_rate) as f64 / 2.0;
        self.chords = Chords::default();
        self.now = Now::default();
        self.dry_leaving = None;
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot.
    pub fn snap(&mut self) {
        self.resolve();
        if range_of(&self.params) != self.range {
            self.range = range_of(&self.params);
            self.reset();
        }
        self.mix.snap();
        self.engaged.snap();
        self.passing.snap();
    }

    /// One control, in its own unit. Real-time safe.
    pub fn set_param_natural(&mut self, index: usize, value: f32) {
        let Some(info) = natural_param(index) else { return };
        if value.is_finite() {
            self.params[index] = value.clamp(info.min, info.max);
        }
    }

    /// A control's current value, in its own unit.
    #[must_use]
    pub fn param_natural(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Session samples of delay at the current settings.
    #[must_use]
    pub fn latency(&self) -> usize {
        range_latency(self.range, self.sample_rate)
    }

    /// Take the effect out of the signal (`true`) or put it back, over the
    /// bypass fade. Bypassed, what comes out is the input at the same
    /// delay, so the track never moves in time and nothing re-plans.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.aim(if bypassed { 0.0 } else { 1.0 }, self.engage_frames);
    }

    /// What the notes handed in are, from the next sample. Passing or back,
    /// the voice crosses over the bypass fade; passing, what comes out is
    /// the input at the same delay, to the bit once the fade is over, and
    /// the correction lets go, so the next note held starts from the voice
    /// as sung.
    pub fn set_aim(&mut self, aim: Aim) {
        self.aiming = aim;
        self.passing.aim(if aim == Aim::Pass { 0.0 } else { 1.0 }, self.engage_frames);
    }

    /// What it is doing now.
    #[must_use]
    pub fn now(&self) -> Now {
        self.now
    }

    /// The controls, settled once a block. Bypassed, everything still runs
    /// — a few tenths of a percent of a core — so putting it back is the
    /// correction as it would have been, with nothing to wake.
    fn resolve(&mut self) {
        let p = self.params.map(f64::from);
        self.shape = Shape {
            speed_ms: p[PARAM_SPEED],
            flex: p[PARAM_FLEX] / 100.0,
            humanize: p[PARAM_HUMANIZE] / 100.0,
            vibrato: p[PARAM_VIBRATO] / 100.0,
            warble: p[PARAM_WARBLE] >= 0.5,
        };
        self.strip = strip_masks(&self.params);
        self.reference = p[PARAM_REFERENCE];
        self.mix.aim(p[PARAM_MIX] / 100.0, self.mix_frames);
    }

    /// Before a block: the controls, and a range newly asked for.
    fn begin(&mut self) {
        self.resolve();
        let wanted = range_of(&self.params);
        if wanted != self.range {
            let (was, frames) = (self.latency(), (RETIME_SECONDS * self.sample_rate) as u32);
            self.range = wanted;
            let index = self.listening();
            self.trackers[index].reset();
            self.engine.retime(self.latency(), frames);
            self.dry_leaving = Some((was, 0, frames.max(1)));
        }
    }

    /// The dry at the delay, crossing from the last one after a change of
    /// range.
    #[inline]
    fn dry(&mut self, delay: usize) -> (f64, f64) {
        let now = self.engine.dry(delay);
        let now = (f64::from(now.0), f64::from(now.1));
        let Some((was, done, length)) = self.dry_leaving else { return now };
        let old = self.engine.dry(was);
        let w = f64::from(done + 1) / f64::from(length);
        self.dry_leaving = (done + 1 < length).then_some((was, done + 1, length));
        (f64::from(old.0) + w * (now.0 - f64::from(old.0)), f64::from(old.1) + w * (now.1 - f64::from(old.1)))
    }

    /// The notes at a hop: what the song says, with the strip over it; the
    /// notes held, exactly, while it plays to them.
    fn notes(&self, follow: Follow) -> Notes {
        notes_for(follow, if self.aiming == Aim::Played { (0, 0, 0) } else { self.strip })
    }

    /// Rewrite one block in place, the notes being `follow` throughout;
    /// `on_hop` hears every hop's reading. A caller whose chord changes
    /// mid-block splits it there.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], follow: Follow, on_hop: &mut impl FnMut(Hop)) {
        self.begin();
        let notes = self.notes(follow);
        // A note played is where the voice is meant to go, up to the
        // tritone the nearest held note can be: flex, which leaves notes
        // sung well off alone, stands aside for played notes.
        let shape = if self.aiming == Aim::Played { Shape { flex: 0.0, ..self.shape } } else { self.shape };
        let tracker = self.listening();
        let delay = self.latency();
        let most = ((self.sample_rate / self.range.hertz().0).ceil()).max(16.0);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let mono = 0.5 * (f64::from(*l) + f64::from(*r));
            self.energy += mono * mono;
            self.hiss.sample(mono);
            if let Some(reading) = self.trackers[tracker].push(mono) {
                let hop_energy = std::mem::take(&mut self.energy) / self.hop as f64;
                let polyphonic = self.chords.hear(hop_energy, reading);
                let hissing = self.hiss.hop(self.hop, self.sample_rate, reading);
                // A consonant, or nothing held to play to: the correction
                // goes at once, not over a breath's release.
                if hissing || self.aiming == Aim::Pass {
                    self.target.let_go();
                }
                let heard = reading.hz.filter(|_| !polyphonic && !hissing);
                if let Some(hz) = heard {
                    self.period = (self.sample_rate / hz).clamp(16.0, most);
                }
                let sung = heard.map(|hz| 69.0 + 12.0 * (hz / self.reference).log2());
                let decision = self.target.hop(sung.filter(|_| self.aiming != Aim::Pass), notes, shape, self.hop_ms);
                let most = if self.aiming == Aim::Played { MOST_SHIFT } else { SONG_SHIFT };
                let wanted = decision.shift.clamp(-most, most);
                self.step = (wanted - self.shift) / self.hop as f64;
                self.ramp_left = self.hop;
                self.aim = wanted;
                self.now = Now {
                    note: decision.note.and_then(|n| u8::try_from(n).ok()),
                    cents: decision.note.zip(sung).map_or(0.0, |(n, m)| ((m - f64::from(n)) * 100.0) as f32),
                    notes: Some(notes),
                    polyphonic,
                };
                on_hop(Hop { heard: sung.map(|m| m as f32), out: sung.map(|m| (m + wanted) as f32) });
            }
            if self.ramp_left > 0 {
                self.ramp_left -= 1;
                // Landing on the shift decided exactly, so a correction let
                // go is a ratio of exactly one.
                self.shift = if self.ramp_left == 0 { self.aim } else { self.shift + self.step };
            }
            let ratio = if self.shift == 0.0 { 1.0 } else { (self.shift / 12.0).exp2() };
            let wet = self.engine.next(*l, *r, ratio, self.period);
            let dry = self.dry(delay);
            let amount = self.engaged.next() * self.mix.next() * self.passing.next();
            *l = amount.mul_add(wet.0 - dry.0, dry.0) as f32;
            *r = amount.mul_add(wet.1 - dry.1, dry.1) as f32;
        }
    }

    /// Whether a block of silence would change nothing but where it
    /// stands: the rings hold only silence, no join or ramp is moving, the
    /// correction has let go and the controls have arrived.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        self.trackers[self.listening()].is_silent()
            && self.engine.is_silent()
            && self.dry_leaving.is_none()
            && self.target.is_released()
            && self.shift == 0.0
            && self.step == 0.0
            && self.energy == 0.0
            && self.hiss.is_still()
            && self.mix.settled()
            && self.engaged.settled()
            && self.passing.settled()
    }

    /// Stand in for [`Self::process`] over `frames` of silence while
    /// [`Self::at_rest`] says so, the notes being `follow`: the hops still
    /// pass, each saying it heard nothing, as they would.
    pub fn rest(&mut self, frames: usize, follow: Follow, on_hop: &mut impl FnMut(Hop)) {
        self.begin();
        let tracker = self.listening();
        let hops = self.trackers[tracker].rest(frames);
        if hops > 0 {
            self.now = Now { notes: Some(self.notes(follow)), polyphonic: self.chords.on(), ..Now::default() };
        }
        for _ in 0..hops {
            on_hop(Hop { heard: None, out: None });
        }
        self.engine.rest(frames);
    }

    /// The tracker of the range in use.
    fn listening(&self) -> usize {
        Range::ALL.iter().position(|&r| r == self.range).unwrap_or(0)
    }
}
