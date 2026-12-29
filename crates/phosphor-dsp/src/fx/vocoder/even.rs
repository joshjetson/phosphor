//! `even`: the carrier's spectrum taken out, so the voice's sets the tone.
//!
//! A vocoder's output is the voice's band levels times the carrier's: a
//! dull pad gives a dull, muffled voice (a saw chord tilts the output to
//! −10.5 dB/oct against the voice's own −7.3, measured). Each synthesis
//! band's carrier level is followed — as the length of its quadrature
//! pair, so a steady harmonic has no ripple to put back into the gain —
//! and the band is lifted towards the loudest band's level:
//!
//! `gain_b = (c_max / max(c_b, c_max·10^(−24/20)))^even`
//!
//! At 100% every carrier band stands at the loudest one's level and the
//! output's tilt follows the voice (measured: within half a dB an octave);
//! at 0% the carrier's own colour shows, the classic sound. The lift stops
//! at +24 dB, so a sparse carrier — one sine — cannot raise its own noise
//! floor to the level of a band. Relative to the loudest band rather than
//! to a fixed level, so the synth's own volume still sets how loud the
//! vocoder is, as players expect.
//!
//! # Never louder than the law
//!
//! The follower takes each band's level the moment it rises and lets it
//! fall over 30 ms. The law itself is worked out once a control step and
//! ramped across it — a power a band per step, not per sample — and, every
//! sample, a band whose level has risen since the step is held down by the
//! rise, `gain · min(1, c_step/c_now)`: never more than the law would give
//! at the level as it stands (for any `even` up to one, `(c_step/c_now)^even`
//! is at least `c_step/c_now`). So a note's onset, or a change of carrier,
//! is never lifted before its band has sounded, even for a moment; the
//! next step puts the gain back on the law.

use super::follow::one_pole;
use super::params::MAX_BANDS;

/// The most a band is lifted, as a gain: +24 dB.
const FLOOR: f32 = 0.063_095_73;

/// The carrier follower's fall, seconds.
const FALL_S: f64 = 0.030;

/// Below this the carrier is nothing, and no band is lifted.
const SILENT: f32 = 1.0e-9;

/// The carrier bands' levels and the gains they ask for.
#[derive(Debug, Clone)]
pub(super) struct Evenness {
    carrier: [f32; MAX_BANDS],
    /// Each band's level when the step's gains were worked out.
    planned_at: [f32; MAX_BANDS],
    /// The ramp across the step: where it is, and how far it moves a sample.
    ramp: [f32; MAX_BANDS],
    step: [f32; MAX_BANDS],
    target: [f32; MAX_BANDS],
    gain: [f32; MAX_BANDS],
    fall: f32,
}

impl Evenness {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            carrier: [0.0; MAX_BANDS],
            planned_at: [0.0; MAX_BANDS],
            ramp: [1.0; MAX_BANDS],
            step: [0.0; MAX_BANDS],
            target: [1.0; MAX_BANDS],
            gain: [1.0; MAX_BANDS],
            fall: one_pole(FALL_S, fs),
        }
    }

    pub(super) fn reset(&mut self) {
        let fall = self.fall;
        *self = Self { fall, ..Self::new(1.0) };
    }

    /// Work out the next `steps` samples' gains for `even` (0 to 1) from the
    /// levels as they stand. The ramp starts from the gain the last sample
    /// had — held down or not — so a step's end never jumps. At 0 every gain
    /// is exactly one.
    pub(super) fn plan(&mut self, even: f32, bands: usize, steps: usize) {
        let loudest = self.carrier[..bands].iter().fold(0.0f32, |m, &c| m.max(c));
        let per = 1.0 / steps.max(1) as f32;
        let floor = loudest * FLOOR;
        for b in 0..bands {
            self.ramp[b] = self.gain[b];
            self.target[b] = if even <= 0.0 || loudest < SILENT { 1.0 } else { (loudest / self.carrier[b].max(floor)).powf(even) };
            self.step[b] = (self.target[b] - self.ramp[b]) * per;
            self.planned_at[b] = self.carrier[b];
        }
    }

    /// One sample of the carrier bands' quadrature pairs: each band's
    /// level, and its gain — on the step's ramp, held down by any rise.
    #[inline]
    pub(super) fn follow(&mut self, i: &[f32; MAX_BANDS], q: &[f32; MAX_BANDS], lanes: usize) {
        let fall = self.fall;
        for b in 0..lanes {
            let level = (i[b] * i[b] + q[b] * q[b]).sqrt();
            let c = if level > self.carrier[b] { level } else { self.carrier[b] + fall * (level - self.carrier[b]) };
            self.carrier[b] = c;
            // Along the ramp, and never past its end.
            let (step, target) = (self.step[b], self.target[b]);
            let ramp = self.ramp[b] + step;
            let ramp = if step >= 0.0 { ramp.min(target) } else { ramp.max(target) };
            self.ramp[b] = ramp;
            // A lifted band, held down by its rise since the step — never
            // under one, which the law never is.
            let held = ramp * if c > self.planned_at[b] { self.planned_at[b] / c } else { 1.0 };
            self.gain[b] = if ramp > 1.0 { held.max(1.0) } else { ramp };
        }
    }

    pub(super) fn gains(&self) -> &[f32; MAX_BANDS] {
        &self.gain
    }

    /// Each carrier band's level, for the meter.
    pub(super) fn carrier(&self) -> &[f32; MAX_BANDS] {
        &self.carrier
    }

    pub(super) fn flush_below(&mut self, floor: f32) {
        for c in &mut self.carrier {
            if *c < floor {
                *c = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lift: every band brought to the loudest at 100%, a quiet band
    /// lifted at most 24 dB, nothing at 0% — and a band that rises between
    /// steps is never lifted past the law at its new level.
    #[test]
    fn the_lift_follows_the_law() {
        let mut even = Evenness::new(48_000.0);
        let mut i = [0.0f32; MAX_BANDS];
        let q = [0.0f32; MAX_BANDS];
        (i[0], i[1], i[2]) = (1.0, 0.1, 1.0e-4);
        even.follow(&i, &q, 4);
        even.plan(1.0, 4, 1);
        even.follow(&i, &q, 4);
        let g = *even.gains();
        assert!((g[0] - 1.0).abs() < 1e-4 && (g[1] - 10.0).abs() < 1e-2, "{g:?}");
        assert!((g[2] - 1.0 / FLOOR).abs() < 0.01 * g[2], "the lift went past 24 dB: {}", g[2]);
        // Band 1 jumps to the loudest's level mid-step: its gain falls at
        // once to what the law gives there, one.
        i[1] = 1.0;
        even.follow(&i, &q, 4);
        assert!(even.gains()[1] <= 1.0 + 1e-4, "a rising band was lifted past the law: {}", even.gains()[1]);
        even.plan(0.0, 4, 1);
        even.follow(&i, &q, 4);
        assert!(even.gains()[..4].iter().all(|&g| g == 1.0));
    }
}
