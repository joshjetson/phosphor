//! Keeping clean mode at the input's level.
//!
//! A spectral stretch does not quite keep power. With the formants kept,
//! the stretcher reshapes each spectrum by the ratio of its envelope at
//! two places, and its envelope — a peak-holding smooth through the
//! partials — loses energy doing it: measured, a chord of saws came out 3
//! to 8 dB quieter, a chord of sines up to 9 dB. With them followed, a
//! dense chord still lost a decibel. A pitch shifter should not be a fader,
//! so the stretched stream is brought back to the input's level: the power
//! of each call's output set beside the power of the input it holds (the
//! stretcher's own latency earlier), both averaged over half a second, and
//! the ratio's root glided onto the output.
//!
//! Matched against the input the output actually holds, and slowly, it
//! follows the level of a passage and not of a note: a hit is not pumped
//! up while the stretcher catches up with it.

use super::latency::CHUNK;

/// Seconds the powers are averaged over.
const AVERAGE_SECONDS: f64 = 0.5;
/// The most the gain moves the level either way: a guard for passages the
/// averages cannot judge, not a limit any real sound reaches.
const MOST: f64 = 4.0;
/// Below this average power a passage is silence, and the gain holds.
const SILENT: f64 = 1.0e-12;

/// The level match.
pub(super) struct Level {
    /// The two averaged powers, and the one-pole coefficient per call.
    heard: f64,
    made: f64,
    a: f64,
    /// Calls matched since the averages were last empty.
    seen: f64,
    /// The gain on the last frame let through.
    gain: f64,
}

impl Level {
    pub(super) fn new(sample_rate: f64) -> Self {
        Self { heard: 0.0, made: 0.0, a: 1.0 - (-(CHUNK as f64) / (AVERAGE_SECONDS * sample_rate)).exp(), seen: 0.0, gain: 1.0 }
    }

    /// Forget every power, the gain back at one.
    pub(super) fn reset(&mut self) {
        (self.heard, self.made, self.seen, self.gain) = (0.0, 0.0, 0.0, 1.0);
    }

    /// Let one call's `frames` through at the gain as it stands, learning
    /// nothing from them: what a stretcher made before it had taken in the
    /// input those frames hold, which says nothing about its level.
    pub(super) fn pass(&self, out: &mut [Vec<f32>; 2], frames: usize) {
        let g = self.gain as f32;
        out.iter_mut().flat_map(|c| &mut c[..frames]).for_each(|v| *v *= g);
    }

    /// Bring one call's `frames` of output to the level of the input it
    /// holds, of mean power `heard`.
    pub(super) fn apply(&mut self, out: &mut [Vec<f32>; 2], frames: usize, heard: f64) {
        let made = out.iter().flat_map(|c| &c[..frames]).map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / (2 * frames.max(1)) as f64;
        // A plain mean over the first calls, so a start is matched as soon
        // as there is anything to match, then the long average.
        self.seen += 1.0;
        let a = self.a.max(1.0 / self.seen);
        self.heard += a * (heard - self.heard);
        self.made += a * (made - self.made);
        let target = if self.heard < SILENT || self.made < SILENT { self.gain } else { (self.heard / self.made).sqrt().clamp(1.0 / MOST, MOST) };
        // A straight glide across the call, so the gain never steps.
        let step = (target - self.gain) / frames.max(1) as f64;
        let [left, right] = out;
        for (i, (l, r)) in left[..frames].iter_mut().zip(&mut right[..frames]).enumerate() {
            let g = (self.gain + step * (i + 1) as f64) as f32;
            *l *= g;
            *r *= g;
        }
        self.gain = target;
    }
}
