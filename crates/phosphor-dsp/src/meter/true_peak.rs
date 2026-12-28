//! True peak, after BS.1770-4's annex 2: the stream read four times over
//! between its samples, so a peak that falls between two of them — the one
//! a converter or an MP3 encoder will meet — is seen. A sample peak can sit
//! three decibels under it; the true peak is what a master is checked by.

use super::interpolate::{hann, phases, History};

/// Taps a phase: twelve, as the standard's own filter has.
pub(crate) const TAPS: usize = 12;
/// Readings a sample: four times over.
pub(crate) const PHASES: usize = 4;

/// The standard's filter: a Hann-windowed sinc whose phases land at the
/// quarter points between samples. The limiter's detector reads the same
/// one, so it can hold its output under what this meter reads.
#[must_use]
pub(crate) fn meter_phases() -> [[f32; TAPS]; PHASES] {
    phases::<TAPS, PHASES>(hann)
}

/// The loudest a stereo stream reaches between its samples, linear.
///
/// Constant work per sample: four short filters a channel, 48 multiplies.
#[derive(Debug, Clone)]
pub struct TruePeak {
    /// Each phase's taps, newest sample first.
    phases: [[f32; TAPS]; PHASES],
    /// Each channel's last [`TAPS`] samples.
    history: [History<TAPS>; 2],
    peak: f32,
}

impl Default for TruePeak {
    fn default() -> Self {
        Self::new()
    }
}

impl TruePeak {
    #[must_use]
    pub fn new() -> Self {
        Self { phases: meter_phases(), history: [History::new(), History::new()], peak: 0.0 }
    }

    /// Interleaved stereo frames, in order.
    pub fn feed(&mut self, interleaved: &[f32]) {
        for frame in interleaved.as_chunks::<2>().0 {
            for (channel, &sample) in frame.iter().enumerate() {
                let history = &mut self.history[channel];
                history.push(sample);
                let window = history.window();
                // The sample itself counts: a true peak is never under the
                // sample peak.
                let mut loudest = sample.abs();
                for phase in &self.phases {
                    // Summed tap by tap in order, so every reading is the
                    // one this meter has always given.
                    let mut sum = 0.0;
                    for (&c, &x) in phase.iter().zip(window) {
                        sum += c * x;
                    }
                    loudest = loudest.max(sum.abs());
                }
                self.peak = self.peak.max(loudest);
            }
        }
    }

    /// The loudest so far, linear.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.peak
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine at a quarter of the rate, its samples landing 45° off its
    /// crests: the samples peak three decibels under the wave, and the
    /// true peak finds the wave.
    #[test]
    fn a_peak_between_the_samples_is_found() {
        let rate = 48_000.0;
        let frames: Vec<f32> = (0..4_800)
            .flat_map(|i| {
                let s = (std::f64::consts::TAU * 12_000.0 * i as f64 / rate + std::f64::consts::FRAC_PI_4).sin() as f32;
                [s, s]
            })
            .collect();
        let sample_peak = frames.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((sample_peak - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        let mut meter = TruePeak::new();
        meter.feed(&frames);
        let db = 20.0 * meter.peak().log10();
        assert!(db.abs() < 0.3, "the true peak read {db:.2} dBTP, not 0");
    }

    /// A low tone, whose crests the samples already catch, reads as its
    /// sample peak; silence reads as nothing.
    #[test]
    fn a_low_tone_reads_its_sample_peak() {
        let mut meter = TruePeak::new();
        meter.feed(&[0.0; 200]);
        assert_eq!(meter.peak(), 0.0);
        let frames: Vec<f32> = (0..48_000)
            .flat_map(|i| {
                let s = 0.5 * (std::f64::consts::TAU * 100.0 * i as f64 / 48_000.0).sin() as f32;
                [s, s]
            })
            .collect();
        meter.feed(&frames);
        assert!((meter.peak() - 0.5).abs() < 5e-3, "{}", meter.peak());
    }

    /// **The meter reads to the bit what it read before its filter and its
    /// history were shared with the limiter**: the readings below were
    /// taken from the meter as it was, on noise and on an inter-sample sine.
    #[test]
    fn its_readings_are_the_ones_it_always_gave() {
        let mut seed = 12_345u64;
        let noise: Vec<f32> = (0..20_000)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                ((seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
            })
            .collect();
        let mut meter = TruePeak::new();
        meter.feed(&noise);
        assert_eq!(meter.peak().to_bits(), 1_070_015_752);
        let sine: Vec<f32> = (0..9_600)
            .map(|i| {
                let s = (0.9 * (std::f64::consts::TAU * 11_000.0 * (i / 2) as f64 / 48_000.0 + 0.3).sin()) as f32;
                s * if i % 2 == 0 { 1.0 } else { 0.7 }
            })
            .collect();
        let mut meter = TruePeak::new();
        meter.feed(&sine);
        assert_eq!(meter.peak().to_bits(), 1_063_666_157);
    }
}
