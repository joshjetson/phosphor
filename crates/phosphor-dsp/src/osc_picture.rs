//! A picture of an oscillator: what it makes, drawn from the oscillator
//! itself.
//!
//! Each instrument plays its own oscillator code for two of its cycles at a
//! rate of [`PER_CYCLE`] samples a cycle — the same phase accumulator, the
//! same waveshape arithmetic, the same hard sync — and keeps the samples
//! here. So a picture is never a sketch of a saw: it is the saw the voice
//! runs, narrowed pulse, morph position, sub octave and sync included. The
//! panel's words for it come along, so the screen can name what it shows.
//!
//! Played off the audio thread, when a screen asks for it.

/// How many cycles of the oscillator a picture shows: two, so a pulse's
/// width and a sub octave's slower cycle both read at a glance.
pub const CYCLES: usize = 2;

/// Samples per cycle: fine enough that an edge a band-limited oscillator
/// smooths over a sample or two still stands straight at any screen size.
pub const PER_CYCLE: usize = 256;

/// Samples in a picture.
pub const SAMPLES: usize = CYCLES * PER_CYCLE;

/// The samples drawn: all but the last few. Oscillators differ by a sample
/// in where their output sits against their phase, so the third cycle's
/// first edge can land on the picture's last sample; ending a hair short of
/// two full cycles keeps that stray edge off every picture alike.
const SHOWN: usize = SAMPLES - 3;

/// The phase an oscillator advances each sample of a picture: one cycle in
/// [`PER_CYCLE`] samples, a hair over. Exactly on the grid, a phase lands
/// on a wave's corner to the last bit — an edge a real note never meets,
/// where a corner-correcting oscillator can count the same edge twice and
/// draw a spike that is not in the sound.
pub const STEP: f64 = 1.0 / RATE;

/// The sample rate at which an oscillator tuned to 1 Hz advances [`STEP`]
/// a sample, for the oscillators that are set by a frequency.
pub const RATE: f64 = PER_CYCLE as f64 + 1.0e-3;

/// One oscillator's picture: its samples, peak-normalised, and what the
/// panel calls it.
#[derive(Debug, Clone, PartialEq)]
pub struct OscPicture {
    samples: [f32; SAMPLES],
    /// The panel's words for the wave — `saw`, `pulse 30%`, `saw+pulse ·
    /// sub 60%` — for the picture's title.
    pub words: String,
    /// Whether it reaches the mixer at all: an oscillator switched off, or
    /// with its level at nothing, is still drawn, dimmed.
    pub heard: bool,
    /// Hard-synced to another oscillator. The picture is then two of the
    /// master's cycles, the pitch heard, and the wave restarts at each.
    pub synced: bool,
}

impl OscPicture {
    /// Play `tick` — one sample per call, the oscillator (or, synced, its
    /// master) advancing [`STEP`] of its cycle — for the whole picture. The
    /// first sample is dropped: the oscillators that hold a sample back for
    /// their corrections give their first one as silence.
    pub fn play(mut tick: impl FnMut() -> f64, words: String, heard: bool, synced: bool) -> Self {
        let _ = tick();
        let mut samples = [0.0f32; SAMPLES];
        for s in &mut samples {
            let v = tick();
            *s = if v.is_finite() { v as f32 } else { 0.0 };
        }
        let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak > 1e-6 {
            for s in &mut samples {
                *s /= peak;
            }
        }
        Self { samples, words, heard, synced }
    }

    /// The wave's height, −1..1, `x` of the way across the picture (0..1),
    /// between the samples a straight line: the function a plot and a
    /// smooth curve are both drawn from.
    #[must_use]
    pub fn level(&self, x: f64) -> f64 {
        let f = x.clamp(0.0, 1.0) * (SHOWN - 1) as f64;
        let i = (f as usize).min(SHOWN - 2);
        let (a, b) = (f64::from(self.samples[i]), f64::from(self.samples[i + 1]));
        a + (b - a) * (f - i as f64)
    }

    /// Where its master restarts it, across the picture (0..1), between the
    /// master's cycles: none unless it is hard-synced.
    pub fn restarts(&self) -> impl Iterator<Item = f64> {
        let n = if self.synced { CYCLES } else { 0 };
        (1..n).map(|k| (k * PER_CYCLE) as f64 / (SHOWN - 1) as f64)
    }
}

/// How fast a synced slave runs against its master in a picture: its real
/// ratio, held to where the shape still reads — under an eighth of the
/// master's pitch or over eight times it, a picture two cycles wide is a
/// blur or a flat line.
#[must_use]
pub fn sync_ratio(ratio: f64) -> f64 {
    if ratio.is_finite() { ratio.clamp(0.125, 8.0) } else { 1.0 }
}

/// A pulse width as the words a title shows: `pulse 30%`, or `square`.
#[must_use]
pub fn pulse_words(duty: f64) -> String {
    let pct = (duty.clamp(0.0, 1.0) * 100.0).round();
    if (pct - 50.0).abs() < 0.5 { "square".into() } else { format!("pulse {pct:.0}%") }
}

/// Noise for a picture: the same every time it is drawn, so a screen at
/// rest stays at rest. A hash of the sample's place, −1..1.
#[must_use]
pub fn noise(i: usize) -> f64 {
    let mut n = (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    f64::from(n) / f64::from(u32::MAX) * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A naive rising saw played through a picture: it rises across each
    /// cycle, drops at the cycle's end, and peaks at 1.
    fn saw() -> OscPicture {
        let mut phase = 0.0f64;
        OscPicture::play(
            || {
                let v = 2.0 * phase - 1.0;
                phase = (phase + STEP) % 1.0;
                v
            },
            "saw".into(),
            true,
            false,
        )
    }

    #[test]
    fn a_saw_ramps_up_and_drops_each_cycle() {
        let p = saw();
        let peak = (0..=200).map(|i| p.level(f64::from(i) / 200.0).abs()).fold(0.0, f64::max);
        assert!((peak - 1.0).abs() < 0.02, "normalised to its peak: {peak}");
        assert!(p.level(0.1) < p.level(0.4), "it rises through the first cycle");
        assert!(p.level(0.49) > 0.9 && p.level(0.51) < -0.9, "and drops at the cycle's end");
        assert!(p.level(0.9) > p.level(0.6), "and rises again");
    }

    /// Two cycles across: a pulse's high stretch is its duty of each cycle.
    #[test]
    fn a_pulse_is_high_for_its_duty() {
        let duty = 0.3;
        let mut phase = 0.0f64;
        let p = OscPicture::play(
            || {
                let v = if phase < duty { 1.0 } else { -1.0 };
                phase = (phase + STEP) % 1.0;
                v
            },
            pulse_words(duty),
            true,
            false,
        );
        let high = (0..1000).filter(|i| p.level(f64::from(*i) / 1000.0) > 0.0).count();
        assert!((high as f64 / 1000.0 - duty).abs() < 0.01, "{high} of 1000 high");
        assert_eq!(p.words, "pulse 30%");
        assert_eq!(pulse_words(0.5), "square");
    }

    /// Nothing at all is a flat line, not a division by nothing.
    #[test]
    fn silence_draws_flat() {
        let p = OscPicture::play(|| 0.0, String::new(), false, false);
        assert!((0..=10).all(|i| p.level(f64::from(i) / 10.0) == 0.0));
        let p = OscPicture::play(|| f64::NAN, String::new(), false, false);
        assert_eq!(p.level(0.5), 0.0);
    }

    /// The picture's noise is the same every time, spread over −1..1.
    #[test]
    fn noise_is_the_same_each_time() {
        let a: Vec<f64> = (0..256).map(noise).collect();
        let b: Vec<f64> = (0..256).map(noise).collect();
        assert_eq!(a, b);
        assert!(a.iter().all(|v| (-1.0..=1.0).contains(v)));
        assert!(a.iter().any(|v| *v > 0.5) && a.iter().any(|v| *v < -0.5), "it spreads");
    }

    /// A synced picture is two of its master's cycles, restarted between
    /// them; a free one has no restarts. The ratio a picture runs a slave at
    /// is its own, held to where the shape reads.
    #[test]
    fn a_synced_wave_marks_its_masters_restarts() {
        let mut p = saw();
        assert_eq!(p.restarts().count(), 0);
        p.synced = true;
        let marks: Vec<f64> = p.restarts().collect();
        assert!(marks.len() == 1 && (marks[0] - 0.5).abs() < 0.005, "{marks:?}");
        assert_eq!(sync_ratio(1.5), 1.5);
        assert_eq!(sync_ratio(40.0), 8.0);
        assert_eq!(sync_ratio(f64::NAN), 1.0);
    }
}
