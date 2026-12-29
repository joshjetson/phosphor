//! `even`: the carrier's spectrum taken out, so the voice's sets the tone.
//!
//! A vocoder's output is the voice's band levels times the carrier's: a
//! dull pad gives a dull, muffled voice (a saw chord tilts the output to
//! −10.5 dB/oct against the voice's own −7.3, measured). Each synthesis
//! band's carrier level is followed — as the length of its quadrature
//! pair, so a steady harmonic has no ripple to put back into the gain —
//! and the band is lifted towards the loudest band's level:
//!
//! `lift_b = (c_max / max(c_b, c_max·10^(−24/20)))^even`
//!
//! and every band then scaled back by one factor, `n`, so the carrier's
//! power across the bands is what it was: `gain_b = n·lift_b` with
//! `n = √(Σc_b² / Σ(c_b·lift_b)²)`. At 100% every carrier band stands at
//! one level and the output's tilt follows the voice (measured: within
//! half a dB an octave); at 0% the carrier's own colour shows, the classic
//! sound. The lift stops at +24 dB, so a sparse carrier — one sine —
//! cannot raise its own noise floor to the level of a band. Relative to
//! the carrier's own bands rather than to a fixed level, and power kept,
//! so the synth's own volume still sets how loud the vocoder is, as
//! players expect, and turning `even` reshapes the tone without making it
//! louder.
//!
//! # Never louder than the law
//!
//! The follower takes each band's level the moment it rises and lets it
//! fall over 30 ms. The law itself is worked out once a control step and
//! ramped across it — a power a band per step, not per sample — and, every
//! sample, a band whose level has risen since the step is held down by the
//! rise, `gain · min(1, c_step/c_now)`, never under `n`: never more than the
//! law would give at the level as it stands (for any `even` up to one,
//! `(c_step/c_now)^even` is at least `c_step/c_now`). So a note's onset, or a change of carrier,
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
    /// What the step's lift is scaled back by to keep the carrier's power:
    /// the loudest band's gain.
    norm: f32,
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
            norm: 1.0,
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
        let lifting = even > 0.0 && loudest >= SILENT;
        let (mut before, mut after) = (0.0f32, 0.0f32);
        for b in 0..bands {
            self.target[b] = if lifting { (loudest / self.carrier[b].max(floor)).powf(even) } else { 1.0 };
            before += self.carrier[b] * self.carrier[b];
            after += (self.carrier[b] * self.target[b]).powi(2);
        }
        // The lift reshapes the carrier without making it louder: every
        // band is scaled back by what the lift added to its power, so the
        // synth's own level still sets the vocoder's, at any `even`.
        //
        // A silent carrier has no law yet: what its first sound will be
        // given is not known until it sounds. Rather than a gain of one,
        // which can be louder than that law, the gains wait at nothing and
        // rise to the law over the step after the sound arrives — a
        // fraction of a millisecond the bands' own rise already covers.
        // At 0% there is no lift and every gain stays exactly one.
        let waiting = even > 0.0 && loudest < SILENT;
        self.norm = if waiting {
            0.0
        } else if lifting && after > 0.0 {
            (before / after).sqrt()
        } else {
            1.0
        };
        if waiting {
            self.target[..bands].fill(1.0);
        }
        for b in 0..bands {
            self.target[b] *= self.norm;
            self.ramp[b] = self.gain[b];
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
            // under what the law gives the loudest band, which no band's
            // law is under.
            let norm = self.norm;
            let held = ramp * if c > self.planned_at[b] { self.planned_at[b] / c } else { 1.0 };
            self.gain[b] = if ramp > norm { held.max(norm) } else { ramp };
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
    /// lifted at most 24 dB against it, the carrier's power kept, nothing
    /// at 0% — and a band that rises between steps is never lifted past the
    /// law at its new level.
    #[test]
    fn the_lift_follows_the_law() {
        let mut even = Evenness::new(48_000.0);
        let mut i = [0.0f32; MAX_BANDS];
        let q = [0.0f32; MAX_BANDS];
        (i[0], i[1], i[2], i[3]) = (1.0, 0.1, 1.0e-4, 0.5);
        even.follow(&i, &q, 4);
        even.plan(1.0, 4, 1);
        even.follow(&i, &q, 4);
        let g = *even.gains();
        assert!((g[1] / g[0] - 10.0).abs() < 1e-2, "{g:?}");
        assert!((g[2] / g[0] - 1.0 / FLOOR).abs() < 0.01 / FLOOR, "the lift went past 24 dB: {}", g[2] / g[0]);
        let power = |gains: &[f32]| (0..4).map(|b| (i[b] * gains[b]).powi(2)).sum::<f32>();
        assert!((power(&g) / power(&[1.0; 4]) - 1.0).abs() < 1e-3, "the lift changed the carrier's power");
        // Band 1 jumps to the loudest's level mid-step: its gain falls at
        // once to what the law gives there, the loudest band's.
        i[1] = 1.0;
        even.follow(&i, &q, 4);
        assert!(even.gains()[1] <= g[0] + 1e-4, "a rising band was lifted past the law: {}", even.gains()[1]);
        even.plan(0.0, 4, 1);
        even.follow(&i, &q, 4);
        assert!(even.gains()[..4].iter().all(|&g| g == 1.0));
    }

    /// A carrier sounding out of silence is never given more than the law
    /// it turns out to have: nothing until a step has seen it, then the
    /// law, reached along the step.
    #[test]
    fn an_onset_from_silence_is_never_louder_than_its_law() {
        let mut even = Evenness::new(48_000.0);
        let mut i = [0.0f32; MAX_BANDS];
        let q = [0.0f32; MAX_BANDS];
        even.follow(&i, &q, 4);
        even.plan(0.6, 4, 32);
        (i[0], i[1]) = (1.0, 0.05);
        for _ in 0..32 {
            even.follow(&i, &q, 4);
            // The two that sound; the silent two pass nothing whatever their gain.
            assert!(even.gains()[..2].iter().all(|&g| g == 0.0), "a band was lifted before its law: {:?}", &even.gains()[..2]);
        }
        even.plan(0.6, 4, 32);
        let law = even.target;
        for _ in 0..32 {
            even.follow(&i, &q, 4);
            assert!((0..4).all(|b| even.gains()[b] <= law[b] + 1e-6));
        }
        assert!((even.gains()[0] - law[0]).abs() < 1e-5, "the step did not reach the law");
    }
}
