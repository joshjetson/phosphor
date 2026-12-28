//! A stereo signal kept at twice the session's rate, and read back at any
//! instant between its samples.
//!
//! Both engines read through one of these: the splice engine reads the
//! input, the spectral engine reads what its stretcher made. The reader is
//! the house's sinc kernel (`clock_kernel`), which is flat to 0.22 of the
//! rate it runs at — at twice the session's rate, past 21 kHz at 48 kHz —
//! and the way in is the house's halfband (`oversample`), the time
//! processor's pairing exactly. Reading at twice an octave up, the source's
//! top still sits under the doubled rate's Nyquist, so nothing folds back
//! before the way out filters it.
//!
//! Positions are absolute: inner samples since the ring was cleared, as an
//! `f64`. Its spacing stays under a millionth of a sample for days of
//! audio, and an absolute count is what makes a render cut into any blocks
//! the same render.

use crate::clock_kernel::{read_pair, Kernel, REACH};
use crate::oversample::Oversampler;

/// One stereo ring at the inner rate.
pub(super) struct Ring {
    data: [Vec<f64>; 2],
    mask: usize,
    /// Inner samples written since the last clear.
    written: u64,
    up: [Oversampler; 2],
}

impl Ring {
    /// A ring holding at least `inner` samples of history. Allocates: build
    /// it off the audio thread.
    pub(super) fn new(inner: usize) -> Self {
        let capacity = inner.max(64).next_power_of_two();
        Self { data: [vec![0.0; capacity], vec![0.0; capacity]], mask: capacity - 1, written: 0, up: [Oversampler::new(), Oversampler::new()] }
    }

    /// Silence, and the count back to zero.
    pub(super) fn clear(&mut self) {
        self.data.iter_mut().for_each(|d| d.fill(0.0));
        self.up.iter_mut().for_each(Oversampler::clear);
        self.written = 0;
    }

    /// Inner samples written so far: the next one goes at this position.
    pub(super) fn written(&self) -> u64 {
        self.written
    }

    /// One frame at the session's rate in, two at the ring's.
    #[inline]
    pub(super) fn push(&mut self, left: f64, right: f64) {
        let (l0, l1) = self.up[0].upsample(left);
        let (r0, r1) = self.up[1].upsample(right);
        for (l, r) in [(l0, r0), (l1, r1)] {
            let at = self.written as usize & self.mask;
            self.data[0][at] = l;
            self.data[1][at] = r;
            self.written += 1;
        }
    }

    /// The newest position a read can take whole: the kernel reaches
    /// [`REACH`] samples past the instant it reads.
    #[inline]
    pub(super) fn newest(&self) -> f64 {
        self.written as f64 - REACH as f64
    }

    /// Both channels at the absolute inner position `at`, between samples,
    /// through the sinc kernel — the kernel's taps worked out once for the
    /// pair. Never past what is written: a reader pushed that far by an
    /// extreme sweep reads the newest instant it can rather than a stale lap
    /// of the ring.
    #[inline]
    pub(super) fn read(&self, at: f64, kernel: &Kernel) -> [f64; 2] {
        let at = at.min(self.newest()).max(0.0);
        let whole = at.ceil();
        read_pair([&self.data[0], &self.data[1]], self.mask, whole as usize + REACH, whole - at, kernel)
    }

    /// Take over the newest `span` inner samples of `other`, its count and
    /// its way in, so this ring carries on exactly as `other` would: for a
    /// ring that has rested to start again from the input's own history
    /// rather than from silence. A copy of a few thousand samples, no
    /// allocation.
    pub(super) fn take_recent(&mut self, other: &Ring, span: usize) {
        let end = other.written;
        for index in end.saturating_sub(span as u64)..end {
            for channel in 0..2 {
                self.data[channel][index as usize & self.mask] = other.data[channel][index as usize & other.mask];
            }
        }
        self.written = end;
        self.up = other.up.clone();
    }

    /// Channel `channel` at a whole inner position, silence before the
    /// first sample.
    #[inline]
    pub(super) fn at(&self, channel: usize, index: i64) -> f64 {
        if index < 0 { 0.0 } else { self.data[channel][index as usize & self.mask] }
    }
}
