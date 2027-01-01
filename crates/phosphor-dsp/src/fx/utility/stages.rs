//! The utility's switches, crossed over rather than thrown, and its bass
//! mono.
//!
//! # Bass mono without touching what is already mono
//!
//! The usual bass mono splits each channel at the corner, sums the lows to
//! mono and adds the highs back: a crossover in the path of everything,
//! whose phase smears the very bass it was meant to tidy. Here nothing is
//! split but the side: the mid (what both channels share, the mono already
//! there) passes untouched, and only the side — the difference between the
//! channels — is high-passed, by a fourth-order Linkwitz–Riley (two
//! Butterworth sections). Below the corner the two channels become the
//! same; an octave and more above it the image is as it was (the side's
//! phase turns back to the mid's); and a bass that was centred comes out
//! unchanged in level and phase, since the mid is never filtered.

use crate::filter::{Svf, SvfCoeffs};

/// A switch that crosses from one setting to the next rather than jumping:
/// `before` fading out as `now` fades in, linearly, so the cross lands.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cross<T> {
    pub(super) now: T,
    pub(super) before: T,
    across: f64,
}

impl<T: Copy + PartialEq> Cross<T> {
    pub(super) fn new(value: T) -> Self {
        Self { now: value, before: value, across: 1.0 }
    }

    /// Head for `value`; a change mid-cross starts again from where the
    /// switch was heading.
    pub(super) fn set(&mut self, value: T) {
        if value != self.now {
            self.before = self.now;
            self.now = value;
            self.across = 0.0;
        }
    }

    pub(super) fn snap(&mut self) {
        self.before = self.now;
        self.across = 1.0;
    }

    /// Whether the switch has landed on `value`.
    pub(super) fn rests_at(&self, value: T) -> bool {
        self.landed() && self.now == value
    }

    /// Whether the switch has landed, wherever it is.
    pub(super) fn landed(&self) -> bool {
        self.across >= 1.0
    }

    /// One sample on: how far across, 0 (all `before`) to 1 (all `now`).
    #[inline]
    pub(super) fn tick(&mut self, step: f64) -> f64 {
        self.across = (self.across + step).min(1.0);
        self.across
    }

    /// `f` of each setting, blended at `across`.
    #[inline]
    pub(super) fn blend(&self, across: f64, f: impl Fn(T) -> f64) -> f64 {
        let now = f(self.now);
        if across >= 1.0 {
            return now;
        }
        let before = f(self.before);
        (now - before).mul_add(across, before)
    }
}

/// The side's fourth-order Linkwitz–Riley high-pass.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SideHighPass {
    sections: [Svf; 2],
}

/// The sections' Q: Butterworth, so two make a Linkwitz–Riley.
const BUTTERWORTH: f64 = std::f64::consts::FRAC_1_SQRT_2;

impl SideHighPass {
    pub(super) fn coeffs(hz: f64, sample_rate: f64) -> SvfCoeffs {
        SvfCoeffs::new(hz, BUTTERWORTH, sample_rate)
    }

    #[inline]
    pub(super) fn tick(&mut self, side: f64, c: SvfCoeffs) -> f64 {
        let once = self.sections[0].tick_with(side, c).2;
        self.sections[1].tick_with(once, c).2
    }

    pub(super) fn clear(&mut self) {
        self.sections = [Svf::new(); 2];
    }

    pub(super) fn flush(&mut self) {
        for s in &mut self.sections {
            s.flush_below(1.0e-20);
        }
    }

    pub(super) fn is_silent(&self) -> bool {
        self.sections.iter().all(Svf::is_silent)
    }
}
