//! The shared Juno circuits at the Juno-60's own values: its high-pass
//! corners, its cutoff slider's law into the ladder, and its chorus buttons.

use crate::bbd_chorus::{ChorusTable, Sweep};
use crate::memo::Memo;

use super::super::hpf::{one_pole_gain, OnePole};
#[cfg(test)]
use crate::ladder::gain_for;
use crate::ladder::{ringing_at, Ladder};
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
        self.pole.highpass(input, g, one_plus_g)
    }

    pub(super) fn reset(&mut self) { self.pole.reset(); }
}

// ── VCF ──

/// The two curves behind the ladder's gain, tabulated: the 60's cutoff
/// slider law over the slider's travel, and the prewarp's `tan` from 0 to
/// where the corner is clamped, 0.45 of the way to Nyquist. Read with a
/// straight line between entries, each is within a few parts in ten million
/// of the function — `the_tabulated_gain_is_the_gain` holds it to 1e-5 —
/// and a sample costs two lookups where it cost a `powf` and a `tan`.
struct GainTables {
    hz: Vec<f64>,
    tan: Vec<f64>,
}

const HZ_STEPS: usize = 4_096;
const TAN_STEPS: usize = 8_192;
const TAN_TOP: f64 = std::f64::consts::PI * 0.45;

/// Built on first use, which `JunoFilter::new` makes: off the audio thread,
/// when an instrument is made. After that, reaching them is one atomic
/// load, with no lock.
fn gain_tables() -> &'static GainTables {
    static TABLES: std::sync::OnceLock<GainTables> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| GainTables {
        hz: (0..=HZ_STEPS).map(|i| cutoff_hz(i as f64 / HZ_STEPS as f64)).collect(),
        tan: (0..=TAN_STEPS).map(|i| (TAN_TOP * i as f64 / TAN_STEPS as f64).tan()).collect(),
    })
}

/// `table` read at `x` steps along, a straight line between entries.
#[inline]
fn read(table: &[f64], x: f64) -> f64 {
    let x = x.clamp(0.0, (table.len() - 1) as f64);
    let i = (x as usize).min(table.len() - 2);
    table[i] + (x - i as f64) * (table[i + 1] - table[i])
}

/// The ladder's gain for the 60's slider at `cutoff_norm`, raised as far as
/// the loop's half-sample delay would pull a ringing filter flat (see
/// `ringing_at`): `gain_for(ringing_at(cutoff_hz(..)))`, from the tables.
#[inline]
fn tabulated_gain(cutoff_norm: f64, resonance: f64, sr: f64) -> f64 {
    let tables = gain_tables();
    let hz = ringing_at(read(&tables.hz, cutoff_norm * HZ_STEPS as f64), resonance, sr).min(sr * 0.45);
    read(&tables.tan, std::f64::consts::PI * hz / sr / TAN_TOP * TAN_STEPS as f64)
}

/// The ladder driven by the Juno-60's cutoff slider, a sample at a time.
#[derive(Debug, Clone)]
pub(super) struct JunoFilter {
    ladder: Ladder,
}

impl JunoFilter {
    pub(super) fn new() -> Self {
        gain_tables();
        Self { ladder: Ladder::new() }
    }

    pub(super) fn process(&mut self, input: f64, cutoff_norm: f64, resonance: f64, sr: f64) -> f64 {
        self.ladder.process(input, tabulated_gain(cutoff_norm, resonance, sr), resonance)
    }

    pub(super) fn reset(&mut self) { self.ladder.reset(); }

    /// Start a note with the filter already ringing, if the resonance is up
    /// past the knee.
    pub(super) fn start(&mut self, resonance: f64) { self.ladder.start(resonance); }
}

/// The exact gain the tables stand in for, for the test that holds them to
/// it.
#[cfg(test)]
pub(super) fn exact_gain(cutoff_norm: f64, resonance: f64, sr: f64) -> f64 {
    gain_for(ringing_at(cutoff_hz(cutoff_norm), resonance, sr), sr)
}

#[cfg(test)]
pub(super) fn table_gain(cutoff_norm: f64, resonance: f64, sr: f64) -> f64 {
    tabulated_gain(cutoff_norm, resonance, sr)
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

/// I, II and I+II. The vocoder's ensemble is the first two: the VP-330's
/// was the same family of circuit.
pub(crate) const CHORUS: [ChorusTable; 3] = [chorus_table(1), chorus_table(2), chorus_table(3)];
