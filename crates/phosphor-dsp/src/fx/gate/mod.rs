//! The gate: a noise gate and expander — and, flipped, a ducker — that
//! opens on the track or on the slot's key, with hysteresis, a hold, a
//! key filter and a lookahead the mix keeps in time.
//!
//! # What it is
//!
//! ```text
//! key (or the track) ─ hp · lp ─ loudest over 25 ms ─ open at thresh, shut below thresh−return after hold
//!                                                       │
//! in ─ lookahead (0–10 ms) ──────────────────────────── × gain (rises at attack, falls at release) ─ out
//! ```
//!
//! * **No chatter** ([`detector`]): the level is held over a window longer
//!   than half a cycle of the lowest note, and the gate closes only below
//!   its threshold less the return, after the hold.
//! * **No clicks** ([`motion`]): the gain rises in a straight line of
//!   amplitude and falls in a straight line of decibels, each in exactly
//!   the time set.
//! * **The lookahead** is a plain delay of whole samples on the sound while
//!   the detector hears the key undelayed, so the gate is open before the
//!   drum's front arrives; it is declared to the mix as latency (see
//!   [`latency`]), and the gate takes its own bypass so a bypassed gate
//!   keeps that delay and nothing re-plans.
//! * **Listen** plays what the detector hears — the key through its
//!   filter — so the filter can be set by ear. It is a monitor, never a
//!   control: the panel asks for it and a render's gate is built without.
//!
//! Every count here is of samples, so a render cut into any blocks is the
//! same render.

mod detector;
mod motion;
mod params;
mod sounds;
#[cfg(test)]
mod tests;

pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use crate::frame_delay::FrameDelay;
use crate::glide::Smoother;
use crate::level::db_to_gain;
use detector::{Detector, Thresholds};
use motion::{Motion, Rates};

/// How long the bypass takes to cross over: the mixer's own fade.
const BYPASS_SECONDS: f64 = 0.008;
/// How often the key filter's memory is cleared of what has died away, in
/// samples: a count, so a render is the same in any blocks.
const FLUSH_EVERY: u32 = 4_096;

/// What the gate read in the last block, for the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// The least gain the block came down to.
    pub least_gain: f32,
    /// The detector's level at the block's end, in dBFS.
    pub level_db: f32,
    pub open: bool,
}

/// The stereo gate.
pub struct Gate {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    detector: Detector,
    motion: Motion,
    ahead: FrameDelay,
    /// 1 in the signal, 0 bypassed; linear, so the switch lands.
    engaged: Smoother,
    bypass_step: f64,
    listening: bool,
    until_flush: u32,
    reading: Reading,
}

impl Gate {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut gate = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            detector: Detector::new(),
            motion: Motion::new(0.0),
            ahead: FrameDelay::with_room(0, most_latency(192_000.0)),
            engaged: Smoother { value: 1.0, target: 1.0 },
            bypass_step: 1.0,
            listening: false,
            until_flush: FLUSH_EVERY,
            reading: Reading { least_gain: 1.0, level_db: -140.0, open: false },
        };
        gate.set_sample_rate(sample_rate);
        gate
    }

    /// Redesign for a new rate. Allocates nothing.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        self.detector.set_rate(fs);
        self.bypass_step = 1.0 / (BYPASS_SECONDS * fs);
        self.reset();
    }

    /// Drop every tail: the key's filter and window empty, the gate at rest
    /// (shut, or open for a ducker), the lookahead silent.
    pub fn reset(&mut self) {
        self.detector.clear();
        self.motion.set(self.rest_gain());
        self.ahead.set_len(latency(&self.params, self.sample_rate));
        self.until_flush = FLUSH_EVERY;
    }

    /// The gain at rest: shut for a gate, open for a ducker.
    fn rest_gain(&self) -> f64 {
        if is_flipped(&self.params) { 1.0 } else { self.floor() }
    }

    /// The least the gain goes to: the range, or exact zero at its bottom.
    fn floor(&self) -> f64 {
        let range = self.params[PARAM_RANGE];
        if range <= RANGE_SHUT_DB { 0.0 } else { db_to_gain(f64::from(range)) }
    }

    /// A session load sets the controls before the effect is in a slot:
    /// the gate starts at rest with them.
    pub fn snap(&mut self) {
        self.engaged.snap(self.engaged.target);
        self.reset();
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

    /// Samples of delay at these settings: the lookahead.
    #[must_use]
    pub fn latency(&self) -> usize {
        self.ahead.len()
    }

    /// Bypassed, the gate passes its input held back by its lookahead,
    /// crossing over in the mixer's own fade.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// Play what the detector hears instead of the gated sound.
    pub fn set_listening(&mut self, on: bool) {
        self.listening = on;
    }

    /// What the last block read.
    #[must_use]
    pub fn reading(&self) -> Reading {
        self.reading
    }

    /// Rewrite one block in place; `key` is the slot's sidechain, which
    /// the detector hears in place of the track when there is one.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], key: Option<(&[f32], &[f32])>) {
        self.follow_lookahead();
        let ms = self.sample_rate / 1000.0;
        let p = self.params.map(f64::from);
        let floor = self.floor();
        let flipped = is_flipped(&self.params);
        let span_db = -p[PARAM_RANGE];
        let rates = Rates::new(p[PARAM_ATTACK] * ms, p[PARAM_RELEASE] * ms, floor, span_db);
        let thresholds = Thresholds {
            open: db_to_gain(p[PARAM_THRESHOLD]),
            close: db_to_gain(p[PARAM_THRESHOLD] - p[PARAM_RETURN]),
            hold: (p[PARAM_HOLD] * ms) as u32,
        };
        let filter = self.detector.filter(self.params[PARAM_HIGH_PASS], self.params[PARAM_LOW_PASS], self.sample_rate);
        let mut least = 1.0f64;
        let mut level = 0.0;
        for n in 0..left.len().min(right.len()) {
            let input = [left[n], right[n]];
            let key_frame = key.map_or(input, |(kl, kr)| [kl.get(n).copied().unwrap_or(0.0), kr.get(n).copied().unwrap_or(0.0)]);
            let (heard, peak) = self.detector.hear(key_frame.map(f64::from), &filter);
            level = peak;
            let open = self.detector.decide(peak, &thresholds);
            let target = if open != flipped { 1.0 } else { floor };
            let gain = self.motion.tick(target, open, &rates);
            least = least.min(gain);
            let held = self.ahead.next(input);
            let engaged = self.engaged.advance_linear(self.bypass_step);
            let out = if self.listening { heard.map(|v| v as f32) } else { gated(held, gain, engaged) };
            left[n] = out[0];
            right[n] = out[1];
            self.count_flush();
        }
        self.read(least, level);
    }

    /// The lookahead the controls ask for, started from silence when it
    /// changes.
    fn follow_lookahead(&mut self) {
        let wanted = latency(&self.params, self.sample_rate);
        if wanted != self.ahead.len() {
            self.ahead.set_len(wanted);
        }
    }

    /// One sample nearer the next flush of the key filter, and the flush
    /// when it comes.
    #[inline]
    fn count_flush(&mut self) {
        self.until_flush -= 1;
        if self.until_flush == 0 {
            self.until_flush = FLUSH_EVERY;
            self.detector.flush();
        }
    }

    /// The block's reading, from the least gain it came down to and the
    /// level at its end.
    fn read(&mut self, least: f64, level: f64) {
        self.reading = Reading { least_gain: least as f32, level_db: (20.0 * level.max(1.0e-7).log10()) as f32, open: self.detector.is_open() };
    }

    /// Whether a block of silence would put out zeros and change nothing
    /// but the bypass's switch and the flush count: the detector shut and
    /// hearing nothing, the gain landed where a shut gate (or an open
    /// ducker) rests at the controls as they are, and the lookahead
    /// holding only silence. Not while the panel listens to the key, which
    /// is only ever the speakers and not worth the care.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        !self.listening && self.detector.is_quiet() && self.motion.gain() == self.rest_gain() && self.ahead.is_silent()
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::at_rest`] says so: the lookahead follows its control, the
    /// bypass's switch and the flush count move on as the frames would
    /// have moved them, and the reading is the one they would have left.
    pub fn rest(&mut self, frames: usize) {
        self.follow_lookahead();
        for _ in 0..frames {
            self.engaged.advance_linear(self.bypass_step);
            self.count_flush();
        }
        let least = if frames > 0 { self.motion.gain().min(1.0) } else { 1.0 };
        self.read(least, 0.0);
    }
}

/// One held frame through the gain, crossing over to the held frame itself
/// as the bypass comes in (`engaged` falling to 0): exactly it, once the
/// bypass lands.
#[inline]
fn gated(held: [f32; 2], gain: f64, engaged: f64) -> [f32; 2] {
    if engaged == 0.0 {
        return held;
    }
    let g = engaged.mul_add(gain - 1.0, 1.0);
    held.map(|v| (f64::from(v) * g) as f32)
}
