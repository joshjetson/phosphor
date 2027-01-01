//! The B-3's percussion: a second or third harmonic struck and left to die
//! away, on the upper manual's B set only.
//!
//! The circuit (V: service manual §2-36 to 2-38): the source is the 4' or
//! 2⅔' busbar, tapped ahead of its drawbar, so the percussion sounds at the
//! same level however that drawbar is set, pushed fully in included; the 1'
//! busbar is disconnected from its drawbar and used to sense a key going
//! down, which is why the 1' drawbar is silent while percussion is on. One
//! capacitor holds the envelope for the whole manual, so it is
//! **single-trigger**: it strikes from an all-keys-up state and not again
//! until every upper key is up and the grid has recharged. A key added
//! while it is dying away sounds through it at whatever level it has
//! reached.
//!
//! The percussion joins after the vibrato (§1-17), so it never wobbles,
//! through a high-pass after its control tube. FAST also raises its level
//! about half again, to keep its loudness. NORMAL volume drops the whole
//! upper manual to balance it (a series resistor); SOFT turns the
//! percussion down and gives the manual its full level back.
//!
//! The amounts are estimates (E): setBfree's published defaults for the
//! decay times (1 s and 4 s to −60 dB), the manual's drop (−4.36 dB) and the
//! soft percussion (−6 dB); 30 ms for the grid to recharge; a 150 Hz
//! first-order high-pass.

use crate::filter::OnePole;

/// The percussion source's tap: as loud as a drawbar fully out (E).
pub(crate) const SOURCE_TAP: f32 = 1.0;

/// The busbars it can take its source from: the 4' (second harmonic) and
/// the 2⅔' (third). The 1' is the one it borrows as its key sensor.
pub(crate) const SECOND_BUS: usize = 3;
pub(crate) const THIRD_BUS: usize = 4;
pub(crate) const SENSOR_BUS: usize = 8;

/// The upper manual's level with percussion on at normal volume (E).
pub(crate) const NORMAL_MANUAL: f32 = 0.605;

/// Soft percussion, and fast percussion's lift (V: "about 50 %").
const SOFT: f32 = 0.501;
const FAST_LIFT: f32 = 1.5;

/// Seconds to fall 60 dB, slow and fast (E).
const SLOW_SECONDS: f64 = 4.0;
const FAST_SECONDS: f64 = 1.0;

/// How long every key must be up before it strikes again.
const RECHARGE_SECONDS: f64 = 0.030;

/// The high-pass after the control tube.
const HIGH_PASS_HZ: f64 = 150.0;

/// The tablets, read once a block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tablets {
    pub soft: bool,
    pub fast: bool,
}

pub(crate) struct Percussion {
    /// The envelope, 1 when struck.
    level: f64,
    /// What it is multiplied by each sample, and the speed it was worked
    /// for.
    fall: f64,
    fast: Option<bool>,
    /// Whether it will strike on the next key, and how long every key has
    /// been up toward re-arming it.
    armed: bool,
    up_for: Option<u32>,
    recharge: u32,
    high_pass: OnePole,
    high_pass_a: f64,
    gain: f32,
    sample_rate: f64,
}

impl Percussion {
    pub(crate) fn new() -> Self {
        let mut percussion = Self {
            level: 0.0,
            fall: 0.0,
            fast: None,
            armed: true,
            up_for: None,
            recharge: 0,
            high_pass: OnePole::default(),
            high_pass_a: 0.0,
            gain: 0.0,
            sample_rate: 44_100.0,
        };
        percussion.set_rate(44_100.0);
        percussion
    }

    pub(crate) fn set_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        self.recharge = (RECHARGE_SECONDS * sample_rate).round() as u32;
        self.high_pass_a = OnePole::coefficient(HIGH_PASS_HZ, sample_rate);
        self.fast = None;
    }

    /// The tablets for this block. Also where a died-away envelope is
    /// stopped (180 dB down), rather than left to fall into subnormals.
    pub(crate) fn set_tablets(&mut self, tablets: Tablets) {
        if self.level < 1.0e-9 {
            self.level = 0.0;
            self.high_pass.flush_below(1.0e-12);
        }
        if self.fast != Some(tablets.fast) {
            self.fast = Some(tablets.fast);
            let seconds = if tablets.fast { FAST_SECONDS } else { SLOW_SECONDS };
            // −60 dB over `seconds`, a constant factor a sample.
            self.fall = 10f64.powf(-3.0 / (seconds * self.sample_rate));
        }
        self.gain = (if tablets.soft { SOFT } else { 1.0 }) * if tablets.fast { FAST_LIFT } else { 1.0 };
    }

    /// An upper key went down: it strikes if the percussion is on and every
    /// key had been up long enough. Off, it only stops the recharge, as a
    /// key held down does.
    pub(crate) fn key_down(&mut self, on: bool) {
        if self.armed && on {
            self.level = 1.0;
        }
        self.armed = false;
        self.up_for = None;
    }

    /// The last upper key came up: the grid starts to recharge.
    pub(crate) fn all_up(&mut self) {
        self.up_for = Some(0);
    }

    pub(crate) fn reset(&mut self) {
        self.level = 0.0;
        self.armed = true;
        self.up_for = None;
        self.high_pass.reset();
    }

    /// One sample of the percussion, from its source busbar's signal.
    /// One sample of the circuit's own clock: the recharge after the last
    /// key up, and the struck level falling.
    #[inline]
    fn age(&mut self) {
        if let Some(up_for) = &mut self.up_for {
            *up_for += 1;
            if *up_for >= self.recharge {
                self.armed = true;
                self.up_for = None;
            }
        }
        self.level *= self.fall;
    }

    #[inline]
    pub(crate) fn play(&mut self, source: f32) -> f32 {
        let struck = self.level * f64::from(source);
        self.age();
        let out = self.high_pass.high(struck, self.high_pass_a) as f32 * self.gain;
        self.high_pass.let_go(struck);
        out
    }

    /// Whether its filter is empty: with no key down nothing is struck, so
    /// it plays nothing.
    pub(crate) fn is_silent(&self) -> bool {
        self.high_pass.is_silent()
    }

    /// `frames` samples with nothing struck: the recharge and the fall go
    /// on exactly as [`Self::play`] moves them.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.age();
        }
    }
}
