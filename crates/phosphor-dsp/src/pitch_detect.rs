//! The pitch of a voice, as it sings: YIN (de Cheveigné and Kawahara,
//! 2002) on a 40 ms window every 5 ms, 50 Hz to 1 kHz.
//!
//! The detector the vocoder's following carriers sing with, kept on its
//! own so anything else that needs a voice's pitch shares it.
//!
//! # How
//!
//! The voice is low-passed and decimated to about 8 kHz, where a window
//! of 40 ms is 320 samples and the longest period 160: the difference
//! function `d(τ) = Σ (xⱼ − xⱼ₊τ)²`, its cumulative-mean normalisation
//! `d′(τ) = d(τ)·τ / Σₖ₌₁..τ d(k)`, the first dip of `d′` under 0.15
//! followed down to its floor, which is the octave decision YIN is good
//! at. The period is then refined at the full rate — the difference
//! function over a few lags around the coarse period, and a parabola
//! through its floor — so a 1 kHz tone, eight samples long at 8 kHz, is
//! told to within a few cents rather than a few percent.
//!
//! A window without a dip under the threshold is unvoiced: the last
//! confident pitch is kept, as a singer's pitch is kept through a breath
//! (Ableton's vocoder does the same). Every buffer is made in
//! [`PitchDetector::new`]; the work per update is fixed, about 60 000
//! multiply-adds every 5 ms.

use std::f64::consts::PI;

use crate::filter::{Svf, SvfCoeffs};

/// The window and the update, seconds.
const WINDOW_S: f64 = 0.040;
const HOP_S: f64 = 0.005;

/// The range of pitches, hertz.
pub(crate) const LOWEST_HZ: f64 = 50.0;
pub(crate) const HIGHEST_HZ: f64 = 1_000.0;

/// The rate the coarse search runs at, about.
const COARSE_RATE: f64 = 8_000.0;

/// YIN's threshold on the normalised difference.
const THRESHOLD: f64 = 0.15;

/// The anti-alias corner before decimating, as a fraction of the coarse
/// rate: well above the highest pitch, under the coarse Nyquist.
const ANTI_ALIAS: f64 = 0.36;

/// The pitch detector, sized for one rate.
#[derive(Debug, Clone)]
pub(crate) struct PitchDetector {
    decimate: usize,
    coarse_rate: f64,
    full_rate: f64,
    lowpass: [Svf; 2],
    lowpass_c: [SvfCoeffs; 2],
    /// The low-passed voice at the full rate, and the coarse samples of it:
    /// rings, newest last at `write`.
    full: Vec<f32>,
    full_write: usize,
    coarse: Vec<f32>,
    coarse_write: usize,
    /// The window and the longest lag, in coarse and full samples.
    window: (usize, usize),
    longest: (usize, usize),
    /// Scratch for the difference function, sized once.
    diff: Vec<f64>,
    /// Samples until the next decimated sample, and until the next update.
    until_coarse: usize,
    until_update: usize,
    hop: usize,
    filled: usize,
    /// The last confident pitch, hertz.
    pitch: Option<f64>,
    voiced: bool,
}

impl PitchDetector {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let fs = sample_rate.max(8_000.0);
        let decimate = ((fs / COARSE_RATE).round() as usize).max(1);
        let coarse_rate = fs / decimate as f64;
        let window = ((WINDOW_S * coarse_rate).round() as usize, (WINDOW_S * fs).round() as usize);
        let longest = ((coarse_rate / LOWEST_HZ).ceil() as usize + 2, (fs / LOWEST_HZ).ceil() as usize + 2 * decimate + 2);
        let corner = (ANTI_ALIAS * coarse_rate).min(0.45 * fs);
        let g = (PI * corner / fs).tan();
        // A fourth-order Butterworth: Q 0.541 and 1.307.
        let lowpass_c = [SvfCoeffs::from_g(g, 1.0 / 0.541_196), SvfCoeffs::from_g(g, 1.0 / 1.306_563)];
        Self {
            decimate,
            coarse_rate,
            full_rate: fs,
            lowpass: [Svf::new(); 2],
            lowpass_c,
            full: vec![0.0; window.1 + longest.1 + 1],
            full_write: 0,
            coarse: vec![0.0; window.0 + longest.0 + 1],
            coarse_write: 0,
            window,
            longest,
            diff: vec![0.0; longest.0 + 2],
            until_coarse: 0,
            until_update: (HOP_S * fs).round() as usize,
            hop: ((HOP_S * fs).round() as usize).max(1),
            filled: 0,
            pitch: None,
            voiced: false,
        }
    }

    /// Forget the voice and its pitch.
    pub(crate) fn reset(&mut self) {
        self.lowpass = [Svf::new(); 2];
        self.full.fill(0.0);
        self.coarse.fill(0.0);
        (self.full_write, self.coarse_write, self.until_coarse, self.filled) = (0, 0, 0, 0);
        self.until_update = self.hop;
        self.pitch = None;
        self.voiced = false;
    }

    /// One sample of the voice. Real-time: fixed work, an update every
    /// 5 ms.
    pub(crate) fn push(&mut self, x: f64) {
        let mut y = x;
        for (state, c) in self.lowpass.iter_mut().zip(self.lowpass_c) {
            y = state.tick_with(y, c).0;
        }
        self.full[self.full_write] = y as f32;
        self.full_write = (self.full_write + 1) % self.full.len();
        if self.until_coarse == 0 {
            self.coarse[self.coarse_write] = y as f32;
            self.coarse_write = (self.coarse_write + 1) % self.coarse.len();
            self.until_coarse = self.decimate;
        }
        self.until_coarse -= 1;
        self.filled = (self.filled + 1).min(self.full.len());
        self.until_update -= 1;
        if self.until_update == 0 {
            self.until_update = self.hop;
            if self.filled == self.full.len() {
                self.update();
            }
        }
    }

    /// The pitch to sing, hertz: the last confident one.
    pub(crate) fn pitch(&self) -> Option<f64> {
        self.pitch
    }

    /// Whether the last window was voiced.
    #[cfg(test)]
    pub(crate) fn voiced(&self) -> bool {
        self.voiced
    }

    /// The coarse sample `back` samples before the newest.
    fn coarse_at(&self, back: usize) -> f64 {
        let len = self.coarse.len();
        f64::from(self.coarse[(self.coarse_write + len - 1 - back) % len])
    }

    fn full_at(&self, back: usize) -> f64 {
        let len = self.full.len();
        f64::from(self.full[(self.full_write + len - 1 - back) % len])
    }

    /// One YIN update over the newest window.
    fn update(&mut self) {
        let (window, longest) = (self.window.0, self.longest.0.min(self.diff.len() - 1));
        let shortest = ((self.coarse_rate / HIGHEST_HZ).floor() as usize).max(2);
        // The window is the oldest `window` samples of the ring's newest
        // `window + longest`, compared against the samples after them.
        let start = window + longest;
        let mut energy = 0.0;
        for j in 0..window {
            energy += self.coarse_at(start - j).powi(2);
        }
        if energy < 1.0e-9 {
            self.voiced = false;
            return;
        }
        self.diff[0] = 0.0;
        let mut running = 0.0;
        let mut found = None;
        for tau in 1..=longest {
            let mut d = 0.0;
            for j in 0..window {
                let e = self.coarse_at(start - j) - self.coarse_at(start - j - tau);
                d += e * e;
            }
            running += d;
            self.diff[tau] = if running > 0.0 { d * tau as f64 / running } else { 1.0 };
            if found.is_none() && tau >= shortest && self.diff[tau] < THRESHOLD {
                found = Some(tau);
            }
            // Followed down to its floor, then done.
            if let Some(at) = found {
                if tau > at && self.diff[tau] > self.diff[tau - 1] {
                    found = Some(tau - 1);
                    break;
                }
            }
        }
        let Some(coarse) = found.filter(|&t| t >= shortest && t < longest) else {
            self.voiced = false;
            return;
        };
        let period = self.refine(coarse);
        let hz = self.full_rate / period;
        if (LOWEST_HZ * 0.9..=HIGHEST_HZ * 1.1).contains(&hz) {
            self.pitch = Some(hz);
            self.voiced = true;
        } else {
            self.voiced = false;
        }
    }

    /// The period at the full rate, from the coarse lag: the difference
    /// function over the lags it can be, its floor, and a parabola through
    /// the floor and its two neighbours.
    fn refine(&self, coarse: usize) -> f64 {
        let centre = coarse * self.decimate;
        let reach = self.decimate + 1;
        let (from, to) = (centre.saturating_sub(reach).max(2), (centre + reach).min(self.longest.1 - 1));
        let window = self.window.1;
        let start = window + self.longest.1 - 1;
        let d = |tau: usize| {
            let mut sum = 0.0;
            for j in 0..window {
                let e = self.full_at(start - j) - self.full_at(start - j - tau);
                sum += e * e;
            }
            sum
        };
        let (mut best, mut best_d) = (from, f64::MAX);
        for tau in from..=to {
            let v = d(tau);
            if v < best_d {
                (best, best_d) = (tau, v);
            }
        }
        if best <= from || best >= to {
            return best as f64;
        }
        let (a, b, c) = (d(best - 1), best_d, d(best + 1));
        let denominator = a - 2.0 * b + c;
        if denominator.abs() < 1.0e-12 {
            return best as f64;
        }
        best as f64 + 0.5 * (a - c) / denominator
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * (a / b).log2()
    }

    /// A tone's pitch after half a second of it.
    fn detect(fs: f64, hz: f64, saw: bool) -> Option<f64> {
        let mut detector = PitchDetector::new(fs);
        for n in 0..(fs * 0.5) as usize {
            let phase = hz * n as f64 / fs;
            let x = if saw { 2.0 * (phase - phase.floor()) - 1.0 } else { (std::f64::consts::TAU * phase).sin() };
            detector.push(0.3 * x);
        }
        detector.pitch()
    }

    /// **Within 5 cents**, a sine or a saw, 50 Hz to 1 kHz, at the usual
    /// rates.
    #[test]
    fn a_tone_is_told_to_five_cents() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [55.0, 82.4, 110.0, 196.0, 261.6, 440.0, 659.3, 880.0, 990.0] {
                for saw in [false, true] {
                    let found = detect(fs, hz, saw).unwrap_or_else(|| panic!("no pitch for {hz} Hz at {fs}"));
                    let off = cents(found, hz);
                    assert!(off.abs() < 5.0, "{} {hz} Hz at {fs}: {found:.2} Hz, {off:+.1} cents", if saw { "saw" } else { "sine" });
                }
            }
        }
    }

    /// Silence and noise are unvoiced, and the last pitch is kept through
    /// them.
    #[test]
    fn the_pitch_is_held_through_breath() {
        let fs = 48_000.0;
        let mut detector = PitchDetector::new(fs);
        for n in 0..24_000 {
            detector.push(0.3 * (std::f64::consts::TAU * 220.0 * n as f64 / fs).sin());
        }
        let sung = detector.pitch().unwrap();
        let mut noise = crate::noise::Noise::new(7);
        for _ in 0..24_000 {
            detector.push(0.3 * noise.tick());
        }
        assert!(!detector.voiced(), "noise was heard as a pitch");
        // The windows across the change hear a little of both; the pitch
        // kept is the sung one, within a few cents.
        let kept = detector.pitch().expect("the breath lost the pitch");
        assert!(cents(kept, sung).abs() < 25.0, "the breath moved the pitch from {sung:.1} to {kept:.1} Hz");
    }
}
