//! True peak, after BS.1770-4's annex 2: the stream read four times over
//! between its samples, so a peak that falls between two of them — the one
//! a converter or an MP3 encoder will meet — is seen. A sample peak can sit
//! three decibels under it; the true peak is what a master is checked by.

/// Taps a phase: twelve, as the standard's own filter has.
const TAPS: usize = 12;
/// Readings a sample: four times over.
const PHASES: usize = 4;

/// The loudest a stereo stream reaches between its samples, linear.
///
/// Constant work per sample: four short filters a channel, 48 multiplies.
#[derive(Debug, Clone)]
pub struct TruePeak {
    /// Each phase's taps, newest sample first.
    phases: [[f32; TAPS]; PHASES],
    /// Each channel's last [`TAPS`] samples, written round from `at`.
    history: [[f32; TAPS]; 2],
    at: usize,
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
        // A windowed sinc cutting at the original Nyquist, centred between
        // two taps so the four phases land at the quarter points between
        // samples. Each phase is scaled to pass a steady level unchanged.
        let len = TAPS * PHASES;
        let centre = (len - 1) as f64 / 2.0;
        let tap = |n: usize| {
            let x = (n as f64 - centre) / PHASES as f64;
            let sinc = if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * (n as f64 + 0.5) / len as f64).cos();
            sinc * hann
        };
        let mut phases = [[0.0f32; TAPS]; PHASES];
        for (k, phase) in phases.iter_mut().enumerate() {
            let taps: Vec<f64> = (0..TAPS).map(|j| tap(j * PHASES + k)).collect();
            let sum: f64 = taps.iter().sum();
            for (slot, t) in phase.iter_mut().zip(taps) {
                *slot = (t / sum) as f32;
            }
        }
        Self { phases, history: [[0.0; TAPS]; 2], at: 0, peak: 0.0 }
    }

    /// Interleaved stereo frames, in order.
    pub fn feed(&mut self, interleaved: &[f32]) {
        for frame in interleaved.as_chunks::<2>().0 {
            self.at = (self.at + TAPS - 1) % TAPS;
            for (channel, &sample) in frame.iter().enumerate() {
                let history = &mut self.history[channel];
                history[self.at] = sample;
                // The sample itself counts: a true peak is never under the
                // sample peak.
                let mut loudest = sample.abs();
                for phase in &self.phases {
                    let mut sum = 0.0;
                    for (j, &c) in phase.iter().enumerate() {
                        sum += c * history[(self.at + j) % TAPS];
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
}
