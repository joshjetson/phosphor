//! What the gate hears: the key (or the track), through its filter, as a
//! level held over a window — and when that level opens and closes it.
//!
//! # No chatter
//!
//! A level taken sample by sample from a low note falls to nothing twice a
//! cycle, and a gate on it opens and shuts on every half cycle — the rattle
//! a poor gate makes on a decaying bass. So the level here is the loudest
//! sample of the last [`WINDOW_SECONDS`] (Lemire's deque, a constant time
//! per sample), longer than half a cycle of 20 Hz: on a steady note it
//! never dips. Opening is instant (the window always holds the newest
//! sample); and the gate opens at the threshold but closes only below the
//! threshold less the return, and only once it has stayed there for the
//! hold — a note fading slowly through the threshold crosses it once.

use crate::filter::{Svf, SvfCoeffs};
use crate::memo::Memo;
use crate::min_deque::MinDeque;

use super::params::{HIGH_PASS_OFF_HZ, LOW_PASS_OFF_HZ};

/// How long the level holds its loudest sample: past half a cycle of the
/// lowest note anyone plays.
pub(super) const WINDOW_SECONDS: f64 = 0.025;
/// The most room the window is built with: its length at 192 kHz.
const WINDOW_MOST: usize = (WINDOW_SECONDS * 192_000.0) as usize + 1;
/// The key filter's sections: Butterworth, 12 dB an octave.
const FILTER_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// The key's filter and level, and the gate's open-or-shut.
pub(super) struct Detector {
    high: [Svf; 2],
    low: [Svf; 2],
    high_coeffs: Memo<(u32, u64), Option<SvfCoeffs>>,
    low_coeffs: Memo<(u32, u64), Option<SvfCoeffs>>,
    window: MinDeque,
    index: u64,
    span: u64,
    open: bool,
    hold_left: u32,
}

/// The key's filter for this block: each half, or `None` with it at the
/// end of its travel.
#[derive(Clone, Copy)]
pub(super) struct KeyFilter {
    pub(super) high: Option<SvfCoeffs>,
    pub(super) low: Option<SvfCoeffs>,
}

/// When the gate opens and closes, for this block.
#[derive(Clone, Copy)]
pub(super) struct Thresholds {
    /// The level that opens it, and the lower one under which it may close.
    pub(super) open: f64,
    pub(super) close: f64,
    pub(super) hold: u32,
}

impl Detector {
    pub(super) fn new() -> Self {
        Self {
            high: [Svf::new(); 2],
            low: [Svf::new(); 2],
            high_coeffs: Memo::new(),
            low_coeffs: Memo::new(),
            window: MinDeque::new(WINDOW_MOST),
            index: 0,
            span: 1,
            open: false,
            hold_left: 0,
        }
    }

    pub(super) fn set_rate(&mut self, sample_rate: f64) {
        self.span = ((WINDOW_SECONDS * sample_rate) as u64).clamp(1, WINDOW_MOST as u64);
    }

    pub(super) fn clear(&mut self) {
        self.high = [Svf::new(); 2];
        self.low = [Svf::new(); 2];
        self.window.clear();
        self.index = 0;
        self.open = false;
        self.hold_left = 0;
    }

    /// Whether the gate is open now.
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// The key filter for corners `high` and `low` (Hz) at `sample_rate`,
    /// worked only when one of them moves.
    pub(super) fn filter(&mut self, high: f32, low: f32, sample_rate: f64) -> KeyFilter {
        let rate = sample_rate.to_bits();
        let section = |hz: f32, off: bool| (!off).then(|| SvfCoeffs::new(f64::from(hz), FILTER_Q, sample_rate));
        KeyFilter {
            high: self.high_coeffs.get((high.to_bits(), rate), || section(high, high <= HIGH_PASS_OFF_HZ)),
            low: self.low_coeffs.get((low.to_bits(), rate), || section(low, low >= LOW_PASS_OFF_HZ)),
        }
    }

    /// One frame of the key: what the gate hears of each channel, filtered
    /// — what listening plays — and its level over the window, as a gain.
    #[inline]
    pub(super) fn hear(&mut self, key: [f64; 2], f: &KeyFilter) -> ([f64; 2], f64) {
        let mut heard = key;
        for (ch, x) in heard.iter_mut().enumerate() {
            if let Some(c) = f.high {
                *x = self.high[ch].tick_with(*x, c).2;
            }
            if let Some(c) = f.low {
                *x = self.low[ch].tick_with(*x, c).0;
            }
        }
        let peak = heard[0].abs().max(heard[1].abs());
        self.index += 1;
        self.window.push(self.index, -(peak as f32), self.index.saturating_sub(self.span - 1));
        (heard, f64::from(-self.window.min()))
    }

    /// The gate's state after a frame whose level is `level`: open at the
    /// threshold, shut only after the hold below the return.
    #[inline]
    pub(super) fn decide(&mut self, level: f64, t: &Thresholds) -> bool {
        if level >= t.open {
            self.open = true;
            self.hold_left = t.hold;
        } else if self.open {
            if level >= t.close {
                self.hold_left = t.hold;
            } else if self.hold_left > 0 {
                self.hold_left -= 1;
            } else {
                self.open = false;
            }
        }
        self.open
    }

    /// Whether it hears nothing and will go on hearing nothing while
    /// silence comes: shut, its filters empty and its window holding only
    /// silence. A window of silence is the same window whatever it has
    /// counted to, since the first sound pushes every silence out of it.
    pub(super) fn is_quiet(&self) -> bool {
        !self.open && self.window.min() == 0.0 && self.high.iter().chain(&self.low).all(Svf::is_silent)
    }

    /// Zero whichever filter memory has decayed past hearing.
    pub(super) fn flush(&mut self) {
        for svf in self.high.iter_mut().chain(&mut self.low) {
            svf.flush_below(1.0e-20);
        }
    }
}
