//! The utility: gain, pan with a choice of law, width from mono to twice
//! as wide, bass mono, channel routing, phase inversion and a DC filter —
//! the boring essential one, a wire at its defaults.
//!
//! ```text
//! in ─ dc ─ channels ─ invert ─ mid/side · width · side high-pass (bass mono) ─ pan ─ gain ─ out
//! ```
//!
//! **Bit-exact at unity, stage by stage.** Each stage steps out of the
//! path entirely while it rests at its identity — a gain of 0 dB, a width
//! of 100 %, a centred pan, a switch off — so a default utility returns
//! its input to the bit, and so does one with only its gain moved, apart
//! from the gain. Every knob arrives at its value on a straight line in
//! exactly 15 ms ([`crate::glide::Ramp`]), so a knob turned back to its
//! identity lands on it and the stage steps out again; a one-pole would
//! only approach. Every switch crosses over in 20 ms ([`stages::Cross`]),
//! so nothing clicks.

mod params;
mod stages;
#[cfg(test)]
mod tests;

pub use params::*;

use crate::dc_block::{DcBlock, OUTPUT_HZ};
use crate::filter::SvfCoeffs;
use crate::glide::{Ramp, SMOOTH_SECONDS};
use crate::level::{db_to_gain, finite_or_silent_f64 as finite};
use crate::memo::Memo;
use stages::{Cross, SideHighPass};

/// How long a switch crosses over.
const CROSS_SECONDS: f64 = 0.020;
/// How often the filters' memories are cleared of what has died away.
const FLUSH_EVERY: u32 = 4_096;

/// The stereo utility.
pub struct Utility {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    glide: f64,
    cross_step: f64,
    gain_db: Ramp,
    pan: Ramp,
    width: Ramp,
    bass_hz: Ramp,
    law: Cross<Law>,
    channels: Cross<Channels>,
    invert: [Cross<bool>; 2],
    dc: Cross<bool>,
    mono: Cross<bool>,
    blockers: [DcBlock; 2],
    dc_pole: f64,
    side: SideHighPass,
    side_coeffs: Memo<(u64, u64), SvfCoeffs>,
    /// The gain the ramp last arrived at, so a gain resting off unity costs
    /// no `powf` a sample.
    resting_gain: Memo<u64, f64>,
    until_flush: u32,
}

impl Utility {
    /// Build one at a sample rate.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut utility = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            glide: 1.0,
            cross_step: 1.0,
            gain_db: Ramp::at(0.0),
            pan: Ramp::at(0.0),
            width: Ramp::at(1.0),
            bass_hz: Ramp::at(120.0),
            law: Cross::new(Law::Balance),
            channels: Cross::new(Channels::Stereo),
            invert: [Cross::new(false); 2],
            dc: Cross::new(false),
            mono: Cross::new(false),
            blockers: [DcBlock::new(); 2],
            dc_pole: 1.0,
            side: SideHighPass::default(),
            side_coeffs: Memo::new(),
            resting_gain: Memo::new(),
            until_flush: FLUSH_EVERY,
        };
        utility.set_sample_rate(sample_rate);
        utility
    }

    /// Redesign for a new rate. Allocates nothing.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        self.glide = SMOOTH_SECONDS * fs;
        self.cross_step = 1.0 / (CROSS_SECONDS * fs);
        self.dc_pole = DcBlock::coefficient(OUTPUT_HZ, fs);
        self.snap();
        self.reset();
    }

    /// Drop every tail: the DC filters and the side's high-pass empty.
    pub fn reset(&mut self) {
        self.blockers = [DcBlock::new(); 2];
        self.side.clear();
        self.until_flush = FLUSH_EVERY;
    }

    /// Every knob and switch straight to where it is set: a session load
    /// sets the controls before the effect is in a slot.
    pub fn snap(&mut self) {
        self.resolve();
        for ramp in [&mut self.gain_db, &mut self.pan, &mut self.width, &mut self.bass_hz] {
            ramp.snap();
        }
        self.law.snap();
        self.channels.snap();
        self.invert.iter_mut().for_each(Cross::snap);
        self.dc.snap();
        self.mono.snap();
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

    /// The targets for a block.
    fn resolve(&mut self) {
        let p = self.params.map(f64::from);
        self.gain_db.aim(p[PARAM_GAIN], self.glide);
        self.pan.aim(p[PARAM_PAN] / 100.0, self.glide);
        self.width.aim(p[PARAM_WIDTH] / 100.0, self.glide);
        self.bass_hz.aim(p[PARAM_BASS_HZ], self.glide);
        self.law.set(law_of(&self.params));
        self.channels.set(channels_of(&self.params));
        self.invert[0].set(is_on(&self.params, PARAM_INVERT_LEFT));
        self.invert[1].set(is_on(&self.params, PARAM_INVERT_RIGHT));
        self.dc.set(is_on(&self.params, PARAM_DC));
        self.mono.set(is_on(&self.params, PARAM_BASS_MONO));
    }

    /// Rewrite one block in place. A stage resting at its identity does
    /// not touch the samples.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.begin();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let [a, b] = self.tick([f64::from(*l), f64::from(*r)]);
            *l = a as f32;
            *r = b as f32;
        }
    }

    /// The start of a block: the filters out of the path emptied, and the
    /// targets read.
    fn begin(&mut self) {
        // A filter at rest out of the path starts again from silence when
        // it comes back, never from what it held when it left.
        if self.dc.rests_at(false) {
            self.blockers = [DcBlock::new(); 2];
        }
        if self.mono.rests_at(false) {
            self.side.clear();
        }
        self.resolve();
    }

    /// Whether a block of silence would put out zeros and leave every
    /// filter empty: the DC filters and the side's high-pass hold nothing,
    /// and no channel is inverted or about to be — an inverted zero is a
    /// negative zero, a sign a resting utility would not write.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        self.blockers.iter().all(DcBlock::is_silent)
            && self.side.is_silent()
            && self.invert.iter().all(|i| i.rests_at(false))
            && ![PARAM_INVERT_LEFT, PARAM_INVERT_RIGHT].iter().any(|&p| is_on(&self.params, p))
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::at_rest`] says so. With every knob and switch landed nothing
    /// moves but the flush count; while one is still on its way, the frames
    /// are run on silence as they would have been, which moves it and
    /// leaves the empty filters empty.
    pub fn rest(&mut self, frames: usize) {
        self.begin();
        let ramps = [&self.gain_db, &self.pan, &self.width, &self.bass_hz];
        let landed = ramps.iter().all(|r| r.settled())
            && self.law.landed()
            && self.channels.landed()
            && self.invert.iter().all(Cross::landed)
            && self.dc.landed()
            && self.mono.landed();
        for _ in 0..frames {
            if landed {
                self.count_flush();
            } else {
                self.tick([0.0; 2]);
            }
        }
    }

    /// One sample nearer the next flush of what the filters hold, and the
    /// flush when it comes.
    #[inline]
    fn count_flush(&mut self) {
        self.until_flush -= 1;
        if self.until_flush == 0 {
            self.until_flush = FLUSH_EVERY;
            self.blockers.iter_mut().for_each(|b| b.flush_below(1.0e-20));
            self.side.flush();
        }
    }

    /// One frame, through every stage not at rest.
    #[inline]
    fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let mut x = frame;
        let step = self.cross_step;
        self.count_flush();

        if !self.dc.rests_at(false) {
            let across = self.dc.tick(step);
            for (v, blocker) in x.iter_mut().zip(&mut self.blockers) {
                // A filter with memory never takes in a NaN, which it would
                // keep: the stateless stages pass whatever comes.
                let blocked = blocker.tick(finite(*v), self.dc_pole);
                let raw = *v;
                *v = self.dc.blend(across, |on| if on { blocked } else { raw });
            }
        }
        if !self.channels.rests_at(Channels::Stereo) {
            let across = self.channels.tick(step);
            let [l, r] = x;
            let route = |c: Channels, side: usize| match (c, side) {
                (Channels::Stereo, 0) | (Channels::Left, _) | (Channels::Swap, 1) => l,
                _ => r,
            };
            x = [self.channels.blend(across, |c| route(c, 0)), self.channels.blend(across, |c| route(c, 1))];
        }
        for (v, invert) in x.iter_mut().zip(&mut self.invert) {
            if !invert.rests_at(false) {
                let across = invert.tick(step);
                let raw = *v;
                *v = invert.blend(across, |on| if on { -raw } else { raw });
            }
        }
        if !(self.width.settled() && self.width.value == 1.0 && self.mono.rests_at(false)) {
            x = self.image(x);
        }
        if !(self.pan.settled() && self.pan.value == 0.0) {
            let pan = self.pan.next();
            let across = self.law.tick(step);
            let left = self.law.blend(across, |law| pan_gains(pan, law).0);
            let right = self.law.blend(across, |law| pan_gains(pan, law).1);
            x = [x[0] * left, x[1] * right];
        }
        if !(self.gain_db.settled() && self.gain_db.value == 0.0) {
            let db = self.gain_db.next();
            let gain = if self.gain_db.settled() { self.resting_gain.get(db.to_bits(), || db_to_gain(db)) } else { db_to_gain(db) };
            x = x.map(|v| v * gain);
        }
        x
    }

    /// The stereo image: mid and side, the side high-passed while bass mono
    /// is in, then widened or narrowed.
    #[inline]
    fn image(&mut self, [l, r]: [f64; 2]) -> [f64; 2] {
        let width = self.width.next();
        let mid = 0.5 * (l + r);
        let mut side = 0.5 * (l - r);
        if !self.mono.rests_at(false) {
            let across = self.mono.tick(self.cross_step);
            let hz = self.bass_hz.next();
            let rate = self.sample_rate;
            let c = self.side_coeffs.get((hz.to_bits(), rate.to_bits()), || SideHighPass::coeffs(hz, rate));
            let high = self.side.tick(finite(side), c);
            let raw = side;
            side = self.mono.blend(across, |on| if on { high } else { raw });
        }
        side *= width;
        [mid + side, mid - side]
    }
}
