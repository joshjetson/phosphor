//! `smooth`: a spectral stretch, for loops that are not made of hits — pads,
//! chords, vocals, anything held.
//!
//! The stretcher is `audio-stretch`, a pure-Rust port of Signalsmith
//! Stretch (MIT, no C or C++ toolchain, deterministic under a fixed seed).
//! It is used here offline only: the whole recording in, the whole
//! stretched sound out, on whatever thread asked — never the audio thread.
//!
//! # Following a warp
//!
//! The stretcher's own `exact` handles one ratio. A warp can bend, so this
//! walks the output in short chunks and hands the stretcher, for each, the
//! input the warp says that chunk covers — the stretcher takes any input
//! length against any output length per call, which is what makes a bent
//! line no harder than a straight one. The bookkeeping is `exact`'s,
//! generalised: after the stretcher's output seek over the first stretch of
//! input, output frame `o` lines up with input frame `warp.source_at(o)`
//! once the input fed so far runs ahead of it by the stretcher's latency
//! (its input latency, plus its output latency at the local speed). At the
//! end, once the input is used up, a flush brings out the tail still inside
//! the stretcher. On a straight line this is `exact` itself.

use audio_stretch::{AudioInput, AudioOutput, Stretch};
use phosphor_plugin::sample::SamplePcm;

use super::Warp;

/// Output frames per call. Short enough that a tempo ramp is followed
/// within a hundredth of a second; long enough that the per-call overhead
/// is nothing.
const CHUNK: usize = 512;

/// The stretcher's random phases (used past twice as slow) are seeded, so
/// two renders of the same thing are the same render — what lets an export
/// equal what played. The pitch shifter's clean mode seeds its own with
/// the same.
pub(crate) const SEED: u64 = 0x7068_6f73;

/// `pcm` laid out along `warp`, pitch kept. `keep_going` hears the fraction
/// done after every chunk; answering `false` abandons the render and the
/// answer is `None`.
#[must_use]
pub fn render(pcm: &SamplePcm, warp: &Warp, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<SamplePcm> {
    let channels = usize::from(pcm.channels.max(1));
    let frames = pcm.frames() as usize;
    if warp.is_identity() || frames == 0 {
        return Some(pcm.clone());
    }
    let total = warp.output_frames();

    let mut stretch = Stretch::with_seed(SEED);
    stretch.preset_default(channels, pcm.sample_rate.max(1.0), false);
    let (in_latency, out_latency) = (stretch.input_latency() as f64, stretch.output_latency() as f64);

    // How far the input fed must run ahead of output frame `o`: the
    // recording's frame under `o`, plus the stretcher's latency at the
    // speed there.
    let fed_by = |o: f64| -> f64 {
        let speed = 1.0 / warp.stretch_at(o).max(1e-6);
        warp.source_at(o) + in_latency + speed * out_latency
    };

    let input = Planar::new(pcm, channels);
    let mut out = vec![vec![0.0f32; total]; channels];

    // The output seek: the stretcher primed over the first stretch of input
    // so that its first output frame is the recording's first.
    let seek = (fed_by(0.0).ceil() as usize).max(1);
    stretch.output_seek(&input.window(0), seek);
    let mut fed = seek;

    // Chunks until the input is used up, then the flush. The flush is as
    // long as the latency at the speed at the end, so the last chunk stops
    // that far before the end of the output.
    let end_speed = 1.0 / warp.stretch_at(total as f64).max(1e-6);
    let flush = (((in_latency + end_speed * out_latency) / end_speed).round() as usize).min(total);
    let body_end = total - flush;
    let mut done = 0usize;
    while done < body_end {
        let to = (done + CHUNK).min(body_end);
        // Never backwards: rounding and a speed that drops between chunks
        // can both ask for a little less than was already fed.
        let want = if to == body_end { frames } else { fed_by(to as f64).round() as usize }.clamp(fed, frames.max(fed));
        let window = input.window(fed);
        stretch.process(&window, want - fed, &mut Offset { out: &mut out, at: done }, to - done);
        fed = want;
        done = to;
        if !keep_going(done as f32 / total as f32) {
            return None;
        }
    }
    stretch.flush_with_rate(&mut Offset { out: &mut out, at: body_end }, flush, end_speed as f32);

    let mut data = Vec::with_capacity(total * channels);
    for o in 0..total {
        for channel in &out {
            data.push(channel[o]);
        }
    }
    Some(SamplePcm { data, channels: pcm.channels, sample_rate: pcm.sample_rate })
}

/// The recording, de-interleaved once, read as silence past its end — a
/// one-shot shorter than the stretcher's window still has a window to fill.
struct Planar {
    channels: Vec<Vec<f32>>,
}

impl Planar {
    fn new(pcm: &SamplePcm, channels: usize) -> Self {
        let frames = pcm.frames() as usize;
        let channels = (0..channels)
            .map(|c| (0..frames).map(|f| pcm.data[f * channels + c]).collect())
            .collect();
        Self { channels }
    }

    fn window(&self, from: usize) -> Window<'_> {
        Window { planar: self, from }
    }
}

/// The recording from frame `from` on, as the stretcher's input.
struct Window<'a> {
    planar: &'a Planar,
    from: usize,
}

impl AudioInput<f32> for Window<'_> {
    fn channels(&self) -> usize {
        self.planar.channels.len()
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.planar.channels[channel].get(self.from + index).copied().unwrap_or(0.0)
    }
}

/// The output from frame `at` on, as the stretcher's output.
struct Offset<'a> {
    out: &'a mut [Vec<f32>],
    at: usize,
}

impl AudioOutput<f32> for Offset<'_> {
    fn channels(&self) -> usize {
        self.out.len()
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.out[channel].get(self.at + index).copied().unwrap_or(0.0)
    }

    fn set_sample(&mut self, channel: usize, index: usize, value: f32) {
        if let Some(slot) = self.out[channel].get_mut(self.at + index) {
            *slot = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::*;
    use super::*;

    fn never_cancel() -> impl FnMut(f32) -> bool {
        |_| true
    }

    #[test]
    fn a_ratio_of_one_is_the_recording_bit_for_bit() {
        let pcm = mono(sine(440.0, 24_000));
        let out = render(&pcm, &Warp::constant(pcm.frames(), 1.0), &mut never_cancel()).unwrap();
        assert_eq!(out, pcm);
    }

    #[test]
    fn length_and_pitch_hold_at_every_ratio() {
        let pcm = mono(sine(440.0, 96_000));
        for ratio in [0.5, 0.8, 1.25, 2.0] {
            let out = render(&pcm, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
            let want = pcm.frames() as f64 * ratio;
            assert!((out.frames() as f64 - want).abs() <= 1.0, "ratio {ratio}: {} frames", out.frames());
            let f = dominant_hz(&out.data);
            assert!((f - 440.0).abs() < 440.0 * 0.005, "ratio {ratio}: {f} Hz");
            // The level holds too, over the middle where no edge is.
            let n = out.data.len();
            let (a, b) = (rms(&pcm.data[24_000..72_000]), rms(&out.data[n / 4..3 * n / 4]));
            assert!((a - b).abs() < a * 0.05, "ratio {ratio}: rms {b} against {a}");
        }
    }

    /// A saw keeps its fundamental, harmonics and all.
    #[test]
    fn a_saw_keeps_its_pitch() {
        let data: Vec<f32> = (0..96_000).map(|i| ((i as f32 * 110.0 / SR).fract() * 2.0 - 1.0) * 0.4).collect();
        let pcm = mono(data);
        let out = render(&pcm, &Warp::constant(pcm.frames(), 1.3), &mut never_cancel()).unwrap();
        let f = dominant_hz(&lowpass(&out.data));
        assert!((f - 110.0).abs() < 110.0 * 0.01, "{f} Hz");
    }

    /// Clicks a known distance apart come out the scaled distance apart.
    #[test]
    fn clicks_land_near_their_scaled_frames() {
        let mut data = vec![0.0f32; 96_000];
        for k in 0..8 {
            for i in 0..2_000 {
                data[k * 12_000 + i] = (-(i as f32) / 200.0).exp() * (i as f32 * 0.3).sin();
            }
        }
        let pcm = mono(data);
        let ratio = 1.2;
        let out = render(&pcm, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
        for k in 1..8 {
            let at = (k as f64 * 12_000.0 * ratio) as usize;
            let found = (at - 2_000..at + 2_000).find(|&i| out.data[i].abs() > 0.2).unwrap();
            // Within a millisecond: a spectral stretch smears an attack a
            // little, which is why hits have `beats`.
            assert!((found as i64 - at as i64).abs() < 48, "click {k} at {found}, wanted {at}");
        }
    }

    /// A bent warp: the first half slowed, the second sped up. The pitch
    /// holds through both and the length is the line's.
    #[test]
    fn a_bent_warp_keeps_pitch_through_the_bend() {
        let pcm = mono(sine(330.0, 96_000));
        let warp = Warp::new(vec![(48_000.0, 72_000.0), (96_000.0, 108_000.0)]);
        let out = render(&pcm, &warp, &mut never_cancel()).unwrap();
        assert_eq!(out.frames(), 108_000);
        let f = dominant_hz(&out.data);
        assert!((f - 330.0).abs() < 330.0 * 0.005, "{f} Hz");
    }

    #[test]
    fn a_short_one_shot_and_stereo_both_render() {
        let short = SamplePcm { data: vec![0.1; 2_000], channels: 2, sample_rate: SR };
        let out = render(&short, &Warp::constant(1_000, 1.5), &mut never_cancel()).unwrap();
        assert_eq!((out.channels, out.frames()), (2, 1_500));
        let long = mono(sine(200.0, 48_000));
        assert!(render(&long, &Warp::constant(48_000, 1.5), &mut |_| false).is_none(), "the cancel was ignored");
    }

    #[test]
    fn two_renders_are_identical() {
        let pcm = mono(sine(250.0, 48_000));
        let warp = Warp::constant(pcm.frames(), 1.7);
        let a = render(&pcm, &warp, &mut never_cancel()).unwrap();
        let b = render(&pcm, &warp, &mut never_cancel()).unwrap();
        assert_eq!(a, b);
    }
}
