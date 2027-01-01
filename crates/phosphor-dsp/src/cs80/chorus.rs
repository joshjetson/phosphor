//! The CHORUS/TREMOLO: a bucket-brigade line and four VCAs on the OE2
//! board (V [OM p.17; ADJ p.21]), making the instrument's stereo.
//!
//! CHORUS sweeps the line very slowly, its two sides against each other.
//! TREMOLO is the "phasing-type tremolo": the level swings between left and
//! right while the line's delay wobbles with it, so the sound turns rather
//! than only pulsing — the rotary-like effect the manual describes. How
//! deep the line swings and how the VCAs are phased are E; the tremolo's
//! fastest period, 56 ms, is V.

use std::f64::consts::TAU;

use crate::bbd_chorus::{BbdChorus, ChorusTable, Sweep};
use crate::switch::selector;

use super::curves;
use super::panel::*;

/// The delay the line is swept round, seconds (E).
const CENTRE_SECONDS: f64 = 0.005;
/// How far CHORUS swings it either way at full depth (E).
const CHORUS_SWING_SECONDS: f64 = 0.0015;
/// How far TREMOLO wobbles it at full depth (E).
const TREMOLO_SWING_SECONDS: f64 = 0.0003;

/// The switch's three positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Off,
    Chorus,
    Tremolo,
}

/// The chorus's levers, read once a block, as the line's table.
#[derive(Debug, Clone, Copy)]
pub(super) struct ChorusPanel {
    mode: Mode,
    table: ChorusTable,
    depth: f64,
}

impl ChorusPanel {
    pub(super) fn read(p: &[f32; PARAM_COUNT]) -> Self {
        let speed = f64::from(p[P_CHORUS_SPEED]);
        let depth = f64::from(p[P_CHORUS_DEPTH]);
        let mode = [Mode::Off, Mode::Chorus, Mode::Tremolo][selector(p[P_CHORUS], 3)];
        let (rate, swing, dry, wet) = match mode {
            Mode::Tremolo => (curves::tremolo_hz(speed), TREMOLO_SWING_SECONDS * depth, 0.0, 1.0),
            _ => (curves::chorus_hz(speed), CHORUS_SWING_SECONDS * depth, 0.5, 0.5),
        };
        let table = ChorusTable {
            rate,
            centre: CENTRE_SECONDS,
            swing,
            shape: Sweep::Sine,
            invert_r: true,
            dry,
            wet,
            hiss: 0.0,
        };
        Self { mode, table, depth }
    }
}

/// The line, sized when the instrument is given its sample rate.
#[derive(Debug, Clone, Default)]
pub(super) struct Chorus {
    line: Option<BbdChorus>,
}

impl Chorus {
    pub(super) fn init(&mut self, sr: f64) {
        self.line = Some(BbdChorus::new(sr));
    }

    /// One mono sample to left and right.
    #[inline]
    pub(super) fn process(&mut self, x: f32, panel: &ChorusPanel, sr: f64) -> (f32, f32) {
        let Some(line) = &mut self.line else { return (x, x) };
        match panel.mode {
            Mode::Off => (x, x),
            Mode::Chorus => line.run(x, &panel.table, sr),
            Mode::Tremolo => {
                let (left, right) = line.run(x, &panel.table, sr);
                // The VCAs follow the line's own sweep, so the level and the
                // wobble turn together.
                let swing = (TAU * line.lfo_phase).sin();
                let half = 0.5 * panel.depth;
                let left_gain = 1.0 - half * (1.0 + swing);
                let right_gain = 1.0 - half * (1.0 - swing);
                (left * left_gain as f32, right * right_gain as f32)
            }
        }
    }

    /// Whether silence through it is silence and moves only the sweep:
    /// switched off, or a line with nothing in it to hear.
    pub(super) fn is_silent(&self, panel: &ChorusPanel) -> bool {
        match &self.line {
            Some(line) if panel.mode != Mode::Off => line.is_silent(&panel.table),
            _ => true,
        }
    }

    /// `frames` samples of silence while [`Chorus::is_silent`]: the line's
    /// sweep turns as [`Chorus::process`] would turn it — not at all while
    /// the switch is off.
    pub(super) fn idle(&mut self, frames: usize, panel: &ChorusPanel, sr: f64) {
        if let Some(line) = &mut self.line {
            if panel.mode != Mode::Off {
                line.idle(frames, &panel.table, sr);
            }
        }
    }

    /// Empty the line, in constant time.
    pub(super) fn clear(&mut self) {
        if let Some(line) = &mut self.line {
            line.clear();
        }
    }
}
