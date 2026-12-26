//! The shared Juno circuits at the Juno-60's own values: its high-pass
//! corners, its cutoff slider's law into the ladder, and its chorus buttons.

use crate::memo::Memo;

use super::super::chorus::{BbdChorus, ChorusTable, Sweep};
use super::super::hpf::{one_pole_gain, OnePole};
use super::super::ladder::{gain_for, Ladder};
use super::curves::cutoff_hz;

// ── HPF ──
//
// Four positions, non-resonant, 6 dB/octave, per voice. The three corners are
// the measured ones for a Juno-60; a Juno-106 is not the same instrument
// here — its high-pass follows the voice sum, its second position sits near
// 236 Hz and its first is a bass *boost*.

pub(super) const HPF_CORNERS: [f64; 3] = [154.0, 339.0, 720.0];

#[derive(Debug, Clone)]
pub(super) struct JunoHpf {
    pole: OnePole,
    /// `g` and `1 + g` for the switch position and rate last asked for: a
    /// `tan` that only changes when the switch does.
    coefficients: Memo<(u8, u64), (f64, f64)>,
}

impl JunoHpf {
    pub(super) fn new() -> Self { Self { pole: OnePole::default(), coefficients: Memo::new() } }

    pub(super) fn process(&mut self, input: f64, position: u8, sr: f64) -> f64 {
        if position == 0 { return input; }
        let (g, one_plus_g) = self.coefficients.get((position, sr.to_bits()), || {
            one_pole_gain(HPF_CORNERS[(position as usize - 1).min(2)], sr)
        });
        input - self.pole.lowpass(input, g, one_plus_g)
    }

    pub(super) fn reset(&mut self) { self.pole.reset(); }
}

// ── VCF ──

/// The ladder driven by the Juno-60's cutoff slider, a sample at a time.
#[derive(Debug, Clone)]
pub(super) struct JunoFilter {
    ladder: Ladder,
    /// The integrator gain for the cutoff last asked for. It holds still
    /// whenever the cutoff does — through every sustained note — and so does
    /// the `tan` behind it.
    g: Memo<(u64, u64), f64>,
}

impl JunoFilter {
    pub(super) fn new() -> Self { Self { ladder: Ladder::new(), g: Memo::new() } }

    pub(super) fn process(&mut self, input: f64, cutoff_norm: f64, resonance: f64, sr: f64) -> f64 {
        let g = self.g.get((cutoff_norm.to_bits(), sr.to_bits()), || gain_for(cutoff_hz(cutoff_norm), sr));
        self.ladder.process(input, g, resonance)
    }

    pub(super) fn reset(&mut self) { self.ladder.reset(); }

    /// Start a note with the filter already ringing, if the resonance is up
    /// past the knee.
    pub(super) fn start(&mut self, resonance: f64) { self.ladder.start(resonance); }
}

// ── Chorus ──
//
// Rates and delay ranges measured off a Juno-60: 0.513 Hz and 0.863 Hz for
// the two buttons, and 9.75 Hz when both are down, where the sweep narrows to
// 3.3-3.7 ms and turns into a vibrato. Half dry and half delayed on both.

/// (rate Hz, min delay s, max delay s, invert the right channel).
pub(super) const fn chorus_mode(mode: u8) -> (f64, f64, f64, bool) {
    match mode {
        1 => (0.513, 0.00166, 0.00535, true),
        2 => (0.863, 0.00166, 0.00535, true),
        _ => (9.75, 0.0033, 0.0037, false),
    }
}

/// One button's sweep, from its measured range.
const fn chorus_table(mode: u8) -> ChorusTable {
    let (rate, min_delay, max_delay, invert_r) = chorus_mode(mode);
    ChorusTable {
        rate,
        centre: (min_delay + max_delay) / 2.0,
        swing: (max_delay - min_delay) / 2.0,
        shape: if mode <= 2 { Sweep::Triangle } else { Sweep::Sine },
        invert_r,
        dry: 0.5,
        wet: 0.5,
        hiss: 0.0,
    }
}

/// I, II and I+II.
const CHORUS: [ChorusTable; 3] = [chorus_table(1), chorus_table(2), chorus_table(3)];

impl BbdChorus {
    /// One sample through the Juno-60's chorus with its switch at `mode`:
    /// 0 off, 1 I, 2 II, 3 I+II.
    pub(super) fn process(&mut self, input: f32, mode: u8, sr: f64) -> (f32, f32) {
        match mode {
            0 => (input, input),
            mode => self.run(input, &CHORUS[usize::from(mode.min(3)) - 1], sr),
        }
    }
}
