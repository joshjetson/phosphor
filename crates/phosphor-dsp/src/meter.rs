//! Measuring a stream of audio: how loud it is, its loudest sample, and when
//! it has gone quiet.
//!
//! Three questions an offline render asks of what it has just made — the
//! export's result card wants the first two, and both the export's tail and
//! the sampler's free take want the third. Each is constant work per sample
//! and needs nothing but the samples, so it runs while the audio streams to
//! disk rather than over a finished buffer. The master's panel asks the
//! same of the live mix, and two more: the loudness of the last moment and
//! the last few seconds, and the peak between the samples.

pub(crate) mod interpolate;
pub(crate) mod kweight;
mod range;
pub(crate) mod true_peak;
pub use true_peak::TruePeak;

use kweight::{lufs_of, Quarters, ABSOLUTE_GATE_LUFS, BLOCK_QUARTERS, SHORT_QUARTERS};


/// The loudest sample in `samples`, linear.
#[must_use]
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// A level being measured, in linear terms.
///
/// Deliberately not a fader's conversion: a control has to reach true
/// silence at the bottom of its travel, so it answers exactly zero below
/// its floor — and a threshold of zero is one that every sample, silent ones
/// included, sits on or above. A measurement has no floor.
#[must_use]
pub fn level_of(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

/// A level in decibels, or `None` for silence, where the answer is
/// negative infinity.
#[must_use]
pub fn db_of(level: f32) -> Option<f32> {
    (level > 0.0).then(|| 20.0 * level.log10())
}

// ── Silence ──

/// Whether a stream has stayed under a floor for long enough to call it
/// finished.
///
/// Fed one block at a time with the block's peak. Any block at or over the
/// floor starts the count again, so a delay's next repeat after a gap keeps
/// the stream alive — the gap has to outlast `hold` to end it.
#[derive(Debug, Clone)]
pub struct SilenceWatch {
    floor: f32,
    hold: u64,
    quiet: u64,
}

impl SilenceWatch {
    /// Silent once under `floor_db` for `hold_frames` frames running.
    #[must_use]
    pub fn new(floor_db: f32, hold_frames: u64) -> Self {
        Self { floor: level_of(floor_db), hold: hold_frames, quiet: 0 }
    }

    /// One block of `frames` frames whose loudest sample was `peak`.
    /// Answers whether the stream is now silent.
    pub fn feed(&mut self, peak: f32, frames: u64) -> bool {
        if peak < self.floor {
            self.quiet += frames;
        } else {
            self.quiet = 0;
        }
        self.is_silent()
    }

    /// Whether the stream has been under the floor for the whole hold.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.quiet >= self.hold
    }
}

// ── Loudness ──

/// Integrated loudness and sample peak of a stereo stream, per ITU-R
/// BS.1770-4 / EBU R 128.
///
/// Gated in the standard's 400 ms blocks overlapping by 75 %: the stream is
/// summed in 100 ms quarters, and every four consecutive quarters are one
/// block. A block under −70 LUFS is silence and does not count; of the
/// rest, a block more than 10 LU under their average is a quiet passage and
/// does not count either. What is left, averaged, is the answer.
///
/// Constant work per sample — two filters per channel and a sum. The blocks
/// are kept, ten a second, which is a few kilobytes for an hour of music:
/// the relative gate needs every one of them once the stream has ended.
#[derive(Debug, Clone)]
pub struct LoudnessMeter {
    /// The stream K-weighted and summed in quarters (`kweight`).
    quarters: Quarters,
    /// Every block's mean energy.
    blocks: Vec<f64>,
    /// The short-term window's mean energy at every quarter once three
    /// seconds are in — what the loudness range and the loudest short-term
    /// reading are read from. Ten a second, as the blocks are.
    shorts: Vec<f64>,
    peak: f32,
}

/// Blocks this far under the ungated average are a quiet passage.
const RELATIVE_GATE_LU: f64 = -10.0;

impl LoudnessMeter {
    #[must_use]
    pub fn new(sample_rate: u32) -> Self {
        Self { quarters: Quarters::new(sample_rate), blocks: Vec::new(), shorts: Vec::new(), peak: 0.0 }
    }

    /// Interleaved stereo frames, in order.
    pub fn feed(&mut self, interleaved: &[f32]) {
        // A trailing half frame cannot happen — the mixer writes whole
        // frames — and is skipped if it ever did.
        for frame in interleaved.chunks(2).filter(|f| f.len() == 2) {
            self.peak = self.peak.max(frame[0].abs()).max(frame[1].abs());
            if self.quarters.feed(frame[0], frame[1]) {
                if let Some(block) = self.quarters.window(BLOCK_QUARTERS) {
                    self.blocks.push(block);
                }
                if let Some(short) = self.quarters.window(SHORT_QUARTERS) {
                    self.shorts.push(short);
                }
            }
        }
    }

    /// A window's energy in LUFS, or `None` while it is silence.
    fn ungated(&self, quarters: usize) -> Option<f64> {
        let floor = 10f64.powf((ABSOLUTE_GATE_LUFS + 0.691) / 10.0);
        self.quarters.window(quarters).filter(|&e| e > floor).map(lufs_of)
    }

    /// Momentary loudness: the last 400 ms, ungated, in LUFS — `None`
    /// before the first 400 ms or while it is under −70.
    #[must_use]
    pub fn momentary(&self) -> Option<f64> {
        self.ungated(BLOCK_QUARTERS)
    }

    /// Short-term loudness: the last three seconds, ungated, in LUFS.
    #[must_use]
    pub fn short_term(&self) -> Option<f64> {
        self.ungated(SHORT_QUARTERS)
    }

    /// The loudest the short-term reading has been, in LUFS — `None`
    /// before the first three seconds, or when all of it was silence.
    #[must_use]
    pub fn short_term_max(&self) -> Option<f64> {
        let floor = 10f64.powf((ABSOLUTE_GATE_LUFS + 0.691) / 10.0);
        self.shorts.iter().copied().filter(|&e| e > floor).reduce(f64::max).map(lufs_of)
    }

    /// The loudness range in LU, after EBU Tech 3342 — `None`
    /// until three seconds loud enough to measure have been heard.
    #[must_use]
    pub fn range(&self) -> Option<f64> {
        range::loudness_range(&self.shorts)
    }

    /// How many 400 ms blocks have been measured: a new one every 100 ms,
    /// so a reader can tell when [`Self::integrated`] could have moved.
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// The loudest sample so far, linear.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Integrated loudness in LUFS, or `None` when nothing has been loud
    /// enough to measure — silence, or a stream shorter than one block.
    #[must_use]
    pub fn integrated(&self) -> Option<f64> {
        let floor = 10f64.powf((ABSOLUTE_GATE_LUFS + 0.691) / 10.0);
        let audible: Vec<f64> = self.blocks.iter().copied().filter(|&e| e > floor).collect();
        if audible.is_empty() {
            return None;
        }
        let ungated = lufs_of(audible.iter().sum::<f64>() / audible.len() as f64);
        let relative = 10f64.powf((ungated + RELATIVE_GATE_LU + 0.691) / 10.0);
        let kept: Vec<f64> = audible.into_iter().filter(|&e| e > relative).collect();
        (!kept.is_empty()).then(|| lufs_of(kept.iter().sum::<f64>() / kept.len() as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, seconds: f32, freq: f32, peak_db: f32) -> Vec<f32> {
        let amp = level_of(peak_db);
        let frames = (rate as f32 * seconds) as usize;
        (0..frames)
            .flat_map(|i| {
                let s = amp * (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin();
                [s, s]
            })
            .collect()
    }

    /// **The meter reads what it read before its K-weighting and its
    /// quarters were shared with the limiter**: the readings below were
    /// taken from the meter as it was, on noise that gets louder and
    /// quieter by turns. They hold to within a few units in the last
    /// place, because each platform's maths library rounds `log10` and the
    /// filter's `tan` its own way (Linux lands two units from macOS); any
    /// real change to the meter moves a reading by far more than that.
    #[test]
    fn its_readings_are_the_ones_it_always_gave() {
        fn near(reading: Option<f64>, pinned: u64) {
            let bits = reading.expect("loud enough to read").to_bits();
            assert!(bits.abs_diff(pinned) <= 4, "read {bits}, pinned {pinned}");
        }
        let mut seed = 99u64;
        let frames: Vec<f32> = (0..48_000 * 2 * 7)
            .map(|i| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let noise = ((seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0;
                noise * if (i / 96_000) % 2 == 0 { 0.5 } else { 0.05 }
            })
            .collect();
        let mut meter = LoudnessMeter::new(44_100);
        meter.feed(&frames);
        near(meter.integrated(), 13_841_524_318_728_531_655);
        near(meter.momentary(), 13_840_307_411_933_285_470);
        near(meter.short_term(), 13_842_473_372_876_422_351);
        assert_eq!(meter.blocks(), 73);
    }

    /// EBU Tech 3341's first case: a stereo 1 kHz sine at −23 dBFS reads
    /// −23 LUFS, at either of the rates an export renders at.
    #[test]
    fn a_minus_23_sine_reads_minus_23_lufs() {
        for rate in [44_100, 48_000] {
            let mut meter = LoudnessMeter::new(rate);
            meter.feed(&sine(rate, 20.0, 1000.0, -23.0));
            let lufs = meter.integrated().expect("a tone is loud enough to measure");
            assert!((lufs + 23.0).abs() < 0.1, "{rate} Hz read {lufs:.2} LUFS");
        }
    }

    /// The gates: silence does not drag the reading down, and neither does
    /// a passage 20 dB under the rest.
    #[test]
    fn silence_and_quiet_passages_are_gated_out() {
        let rate = 48_000;
        let mut meter = LoudnessMeter::new(rate);
        meter.feed(&sine(rate, 10.0, 1000.0, -23.0));
        meter.feed(&vec![0.0; rate as usize * 2 * 10]);
        meter.feed(&sine(rate, 10.0, 1000.0, -43.0));
        let lufs = meter.integrated().unwrap();
        assert!((lufs + 23.0).abs() < 0.2, "the gates let quiet in: {lufs:.2} LUFS");
    }

    /// Momentary and short-term follow the newest 400 ms and 3 s: a tone
    /// at −23 reads −23 on both, and four seconds of silence after it
    /// leaves the momentary silent while the integrated keeps the tone.
    #[test]
    fn momentary_and_short_term_follow_the_newest_sound() {
        let rate = 48_000;
        let mut meter = LoudnessMeter::new(rate);
        meter.feed(&sine(rate, 0.3, 1000.0, -23.0));
        assert_eq!(meter.momentary(), None, "under 400 ms read a loudness");
        meter.feed(&sine(rate, 4.0, 1000.0, -23.0));
        let (m, s) = (meter.momentary().unwrap(), meter.short_term().unwrap());
        assert!((m + 23.0).abs() < 0.1 && (s + 23.0).abs() < 0.1, "M {m:.2} S {s:.2}");
        meter.feed(&vec![0.0; rate as usize * 2 * 4]);
        assert_eq!(meter.momentary(), None);
        assert_eq!(meter.short_term(), None);
        assert!((meter.integrated().unwrap() + 23.0).abs() < 0.2);
    }

    /// EBU Tech 3342's first four cases: 1 kHz stereo sines in 20 s
    /// stretches at the levels given read the loudness range the document
    /// gives, within its ±1 LU. And the loudest short-term reading is the
    /// loudest stretch's.
    #[test]
    fn the_loudness_range_reads_tech_3342s_cases() {
        let rate = 48_000;
        let cases: [(&[f32], f64, f64); 4] = [
            (&[-20.0, -30.0], 10.0, -20.0),
            (&[-20.0, -15.0], 5.0, -15.0),
            (&[-40.0, -20.0], 20.0, -20.0),
            (&[-50.0, -35.0, -20.0, -35.0, -50.0], 15.0, -20.0),
        ];
        for (levels, range, loudest) in cases {
            let mut meter = LoudnessMeter::new(rate);
            for &level in levels {
                meter.feed(&sine(rate, 20.0, 1000.0, level));
            }
            let read = meter.range().expect("loud enough");
            assert!((read - range).abs() <= 1.0, "{levels:?} read LRA {read:.2}, the document says {range}");
            let max = meter.short_term_max().unwrap();
            assert!((max - loudest).abs() < 0.1, "{levels:?} read a short-term max of {max:.2}");
        }
        let mut quiet = LoudnessMeter::new(rate);
        quiet.feed(&vec![0.0; rate as usize * 2 * 5]);
        assert_eq!((quiet.range(), quiet.short_term_max()), (None, None));
    }

    #[test]
    fn silence_has_no_loudness_and_the_peak_is_the_loudest_sample() {
        let mut meter = LoudnessMeter::new(48_000);
        meter.feed(&vec![0.0; 48_000 * 2]);
        assert_eq!(meter.integrated(), None);
        meter.feed(&[0.25, -0.5]);
        assert_eq!(meter.peak(), 0.5);
    }

    #[test]
    fn levels_and_decibels_are_each_others_inverse() {
        assert_eq!(db_of(0.0), None);
        assert_eq!(db_of(1.0), Some(0.0));
        assert!((db_of(level_of(-23.0)).unwrap() + 23.0).abs() < 1e-4);
    }

    /// Silent once under the floor for the whole hold — and a sound in the
    /// middle of the wait starts it again.
    #[test]
    fn silence_has_to_last_the_whole_hold() {
        let mut watch = SilenceWatch::new(-80.0, 1000);
        assert!(!watch.feed(0.0, 600));
        assert!(!watch.feed(0.5, 100), "a loud block did not reset the wait");
        assert!(!watch.feed(level_of(-90.0), 600));
        assert!(watch.feed(0.0, 400));
    }
}
