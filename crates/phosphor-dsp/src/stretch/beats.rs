//! `beats`: a loop cut at its hits, each hit moved to where the new tempo
//! puts it and played at its own speed.
//!
//! The model drum machines and Ableton's Beats mode share. A hit is never
//! touched — its attack is the original samples, so it sounds exactly as
//! recorded and lands on the very frame the warp sends it to. Only the
//! space between hits changes:
//!
//! - **faster**, the slice is cut short and crossfaded into the next hit;
//! - **slower**, the slice runs out before the next hit is due, so the
//!   back half of it is looped forward, with a crossfade at every turn,
//!   until the next hit takes over.
//!
//! Every join is a short linear crossfade that *ends* on the next hit's
//! first frame: the next slice fades in over the few milliseconds of its
//! own lead-in, so its attack arrives at full level on time, and the slice
//! before fades out under it. Linear rather than equal-power because the
//! two sides are usually the same recording a moment apart — correlated
//! material, where linear gains sum to the original and equal-power would
//! swell. At a ratio of one every crossfade is between identical samples,
//! which is why the joins vanish when nothing is stretched.

use phosphor_plugin::sample::SamplePcm;

use super::Warp;

/// The crossfade at every join, in milliseconds. Long enough that a cut in
/// the middle of a cymbal's wash does not click; short enough that the
/// lead-in it borrows from before a hit is still silence on a drum loop.
const JOIN_MS: f64 = 3.0;

/// The crossfade where a slice's loop turns round, in milliseconds. Longer
/// than a join: the two sides of a loop turn are not the same moment of
/// the recording, so the fade has more to hide.
const TURN_MS: f64 = 8.0;

/// `pcm` cut at `onsets` (source frames) and laid out along `warp`.
///
/// `onsets` need not be tidy: frame 0 is always a slice start, and
/// anything past the end or out of order is ignored. `keep_going` hears the
/// fraction done after every slice; answering `false` abandons the render
/// and the answer is `None`.
#[must_use]
pub fn render(
    pcm: &SamplePcm,
    onsets: &[u64],
    warp: &Warp,
    keep_going: &mut dyn FnMut(f32) -> bool,
) -> Option<SamplePcm> {
    let channels = usize::from(pcm.channels.max(1));
    let frames = pcm.frames() as usize;
    if warp.is_identity() || frames == 0 {
        return Some(pcm.clone());
    }
    let total = warp.output_frames();
    let mut out = vec![0.0f32; total * channels];
    let (bounds, landed) = table(frames, onsets, warp);
    let slices = bounds.len() - 1;

    let rate = f64::from(pcm.sample_rate.max(1.0));
    let join = (JOIN_MS * 1e-3 * rate).round() as usize;
    let turn = (TURN_MS * 1e-3 * rate).round() as usize;

    // The crossfade into slice `i`: none before the first, and never more
    // than half of either side, so a short slice keeps a moment at full
    // level and its two fades never overlap.
    let xfade = |i: usize| -> usize {
        if i == 0 || i >= slices {
            return 0;
        }
        let before_out = landed[i] - landed[i - 1];
        let after_out = landed[i + 1] - landed[i];
        let before_src = bounds[i] - bounds[i - 1];
        join.min(before_out / 2).min(after_out / 2).min(before_src / 2)
    };

    for i in 0..slices {
        let (src_start, src_end) = (bounds[i], bounds[i + 1]);
        let (out_start, out_end) = (landed[i], landed[i + 1]);
        let (fade_in, fade_out) = (xfade(i), xfade(i + 1));
        let slice = Slice::new(src_start, src_end, out_end - out_start, turn);
        for o in out_start - fade_in..out_end {
            // Relative to the hit: negative in the lead-in.
            let q = o as i64 - out_start as i64;
            let mut gain = 1.0f32;
            if q < 0 {
                gain = (q + fade_in as i64) as f32 / fade_in as f32;
            }
            if o + fade_out >= out_end && fade_out > 0 {
                gain = gain.min((out_end - o) as f32 / fade_out as f32);
            }
            for c in 0..channels {
                out[o * channels + c] += gain * slice.read(pcm, channels, q, c);
            }
        }
        if !keep_going((i + 1) as f32 / slices as f32) {
            return None;
        }
    }

    // A last slice that was cut or looped no longer ends the way the
    // recording does, so it is faded out: a loop that wraps starts from
    // the recording's own first frame, and ending on silence is the one
    // ending that joins cleanly to anything.
    let last_native = landed[slices] - landed[slices - 1] == bounds[slices] - bounds[slices - 1];
    if !last_native {
        let fade = join.min((landed[slices] - landed[slices - 1]) / 2);
        for k in 0..fade {
            let gain = (k + 1) as f32 / (fade + 1) as f32;
            let o = total - 1 - k;
            for c in 0..channels {
                out[o * channels + c] *= gain;
            }
        }
    }

    Some(SamplePcm { data: out, channels: pcm.channels, sample_rate: pcm.sample_rate })
}

/// Slice boundaries in the source, and where each lands in the output:
/// frame 0 always, the onsets inside the recording in order, and the end
/// of the recording, which lands on the last frame.
fn table(frames: usize, onsets: &[u64], warp: &Warp) -> (Vec<usize>, Vec<usize>) {
    let total = warp.output_frames();
    let mut bounds: Vec<usize> = vec![0];
    let mut sorted: Vec<u64> = onsets.to_vec();
    sorted.sort_unstable();
    bounds.extend(sorted.into_iter().map(|f| f as usize).filter(|&f| f > 0 && f < frames));
    bounds.dedup();
    bounds.push(frames);
    let landed = bounds
        .iter()
        .enumerate()
        .map(|(i, &f)| if i + 1 == bounds.len() { total } else { (warp.output_at(f as f64).round() as usize).min(total) })
        .collect();
    (bounds, landed)
}

/// Where every frame of the recording is in [`render`]'s output — not
/// `warp` itself: inside a slice the sound plays at its own speed, so a
/// frame a little after a hit is that little after the hit's new place.
/// What a trim point or a slice's edge between hits is moved by. Past
/// what a slice plays natively (a slice cut short), the line runs on to
/// the next hit.
#[must_use]
pub fn slice_warp(frames: u64, onsets: &[u64], warp: &Warp) -> Warp {
    let (bounds, landed) = table(frames as usize, onsets, warp);
    let mut corners = Vec::with_capacity(bounds.len() * 2);
    for i in 0..bounds.len() - 1 {
        let (s, o) = (bounds[i], landed[i]);
        if i > 0 {
            corners.push((s as f64, o as f64));
        }
        // Slope one for as long as the slice plays its own frames, short
        // of the next corner so the line keeps rising.
        let native = (bounds[i + 1] - s).min(landed[i + 1].saturating_sub(o)).saturating_sub(1);
        if native > 0 {
            corners.push(((s + native) as f64, (o + native) as f64));
        }
    }
    corners.push((frames as f64, warp.output_frames() as f64));
    Warp::new(corners)
}

/// One slice as it plays: straight through from its hit, and — when the
/// output wants more of it than the recording has before the next hit —
/// its back half looped with a crossfade at each turn.
struct Slice {
    start: usize,
    /// One past the last frame the slice may read: the next hit's frame.
    end: usize,
    /// The loop, when one is needed: it runs `loop_from..end`, turning with
    /// a `turn`-frame crossfade, so each pass adds `loop_len - turn` frames.
    looped: Option<(usize, usize)>,
}

impl Slice {
    fn new(start: usize, end: usize, wanted: usize, turn: usize) -> Self {
        let own = end - start;
        let looped = (wanted > own && own >= 4).then(|| {
            let loop_len = (own / 2).max(2);
            let turn = turn.min(loop_len / 2).max(1);
            (end - loop_len, turn)
        });
        Self { start, end, looped }
    }

    /// Channel `c` of the slice, `q` frames after its hit (negative is the
    /// lead-in before it).
    fn read(&self, pcm: &SamplePcm, channels: usize, q: i64, c: usize) -> f32 {
        let tap = |frame: usize| pcm.data.get(frame * channels + c).copied().unwrap_or(0.0);
        let t = self.start as i64 + q;
        if t < 0 {
            return 0.0;
        }
        let t = t as usize;
        let Some((loop_from, turn)) = self.looped else {
            // Past the next hit with no loop is the slice having run out:
            // a slice of a frame or two, silent until the next hit.
            return if t < self.end { tap(t) } else { 0.0 };
        };
        let fade_at = self.end - turn;
        if t < fade_at {
            return tap(t);
        }
        // `d` frames into the turns. Each pass of the loop is `period`
        // long; inside a pass's first `turn` frames the pass before is
        // still fading out over the end of the loop.
        let period = self.end - loop_from - turn;
        let d = t - fade_at;
        let r = d % period;
        let next = tap(loop_from + r);
        if r < turn {
            let g = r as f32 / turn as f32;
            tap(fade_at + r) * (1.0 - g) + next * g
        } else {
            next
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::*;
    use super::*;

    /// A hit every `every` frames: a decaying 1 kHz burst from silence, so
    /// the recording's own biggest step is the burst's and not a cliff.
    fn hits(count: usize, every: usize) -> (SamplePcm, Vec<u64>) {
        let mut data = vec![0.0f32; count * every];
        for k in 0..count {
            for i in 0..every.min(4_000) {
                let env = (-(i as f32) / 600.0).exp();
                data[k * every + i] = env * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
            }
        }
        let onsets = (1..count).map(|k| (k * every) as u64).collect();
        (mono(data), onsets)
    }

    fn never_cancel() -> impl FnMut(f32) -> bool {
        |_| true
    }

    #[test]
    fn a_ratio_of_one_is_the_recording_bit_for_bit() {
        let (pcm, onsets) = hits(4, 9_000);
        let out = render(&pcm, &onsets, &Warp::constant(pcm.frames(), 1.0), &mut never_cancel()).unwrap();
        assert_eq!(out, pcm);
    }

    #[test]
    fn the_length_is_the_recording_times_the_ratio() {
        let (pcm, onsets) = hits(8, 6_000);
        for ratio in [0.5, 0.8, 1.25, 2.0] {
            let out = render(&pcm, &onsets, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
            let want = pcm.frames() as f64 * ratio;
            assert!((out.frames() as f64 - want).abs() <= 1.0, "ratio {ratio}: {} frames", out.frames());
        }
    }

    /// The first `n` samples of the hit at source frame `from` are the
    /// output's from `at` on: the attack is the recording's, sample-exact.
    fn hit_at(out: &SamplePcm, at: usize, pcm: &SamplePcm, from: usize) -> bool {
        out.data[at..at + 32] == pcm.data[from..from + 32]
    }

    /// Every hit arrives at its scaled frame, sample-exact, at full level.
    #[test]
    fn every_hit_lands_on_its_scaled_frame() {
        let (pcm, onsets) = hits(8, 6_000);
        for ratio in [0.75, 1.2, 1.6] {
            let out = render(&pcm, &onsets, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
            for k in 1..8usize {
                let at = (k as f64 * 6_000.0 * ratio).round() as usize;
                assert!(hit_at(&out, at, &pcm, k * 6_000), "ratio {ratio}: hit {k} is not at {at}");
            }
        }
    }

    /// A bent warp moves hits the same way: each to where the line says.
    #[test]
    fn hits_follow_a_bent_warp() {
        let (pcm, onsets) = hits(4, 8_000);
        let warp = Warp::new(vec![(16_000.0, 20_000.0), (32_000.0, 30_000.0)]);
        let out = render(&pcm, &onsets, &warp, &mut never_cancel()).unwrap();
        for (k, at) in [(1usize, 10_000usize), (2, 20_000), (3, 25_000)] {
            assert!(hit_at(&out, at, &pcm, k * 8_000), "hit {k} is not at {at}");
        }
        assert_eq!(out.frames(), 30_000);
    }

    /// Pitch is the recording's: a held sine cut into slices and slowed
    /// down keeps its frequency.
    #[test]
    fn a_slowed_sine_keeps_its_pitch() {
        let pcm = mono(sine(440.0, 48_000));
        let onsets: Vec<u64> = (1..8).map(|k| k * 6_000).collect();
        for ratio in [0.8, 1.3] {
            let out = render(&pcm, &onsets, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
            let f = dominant_hz(&out.data);
            assert!((f - 440.0).abs() < 440.0 * 0.01, "ratio {ratio}: {f} Hz");
        }
    }

    /// No join clicks: the biggest step between neighbouring samples is no
    /// bigger than the recording's own, give or take.
    #[test]
    fn joins_do_not_click() {
        let (pcm, onsets) = hits(8, 6_000);
        let own = max_step(&pcm.data);
        for ratio in [0.6, 0.9, 1.1, 1.7] {
            let out = render(&pcm, &onsets, &Warp::constant(pcm.frames(), ratio), &mut never_cancel()).unwrap();
            let step = max_step(&out.data);
            assert!(step <= own * 1.25, "ratio {ratio}: step {step} against the recording's {own}");
        }
        // A held tone cut anywhere is the harder case: nothing decays
        // before a join.
        let tone = mono(sine(220.0, 48_000));
        let cuts: Vec<u64> = vec![7_001, 19_333, 30_017];
        let own = max_step(&tone.data);
        for ratio in [0.7, 1.4] {
            let out = render(&tone, &cuts, &Warp::constant(tone.frames(), ratio), &mut never_cancel()).unwrap();
            assert!(max_step(&out.data) <= own * 1.5, "ratio {ratio}: a held tone clicked");
        }
    }

    #[test]
    fn stereo_stays_stereo_and_a_render_can_be_abandoned() {
        let pcm = SamplePcm { data: vec![0.25; 20_000], channels: 2, sample_rate: SR };
        let out = render(&pcm, &[5_000], &Warp::constant(10_000, 1.5), &mut never_cancel()).unwrap();
        assert_eq!((out.channels, out.frames()), (2, 15_000));
        assert!(render(&pcm, &[5_000], &Warp::constant(10_000, 1.5), &mut |_| false).is_none());
    }

    /// The render's own line: a frame just after a hit is just after the
    /// hit's new place, not scaled with the gap.
    #[test]
    fn the_slice_warp_keeps_frames_beside_their_hit() {
        let warp = Warp::constant(24_000, 1.25);
        let line = slice_warp(24_000, &[6_000, 12_000, 18_000], &warp);
        assert_eq!(line.output_at(6_000.0), 7_500.0);
        assert_eq!(line.output_at(6_100.0), 7_600.0, "a frame after a hit was scaled");
        assert_eq!(line.output_at(24_000.0), 30_000.0);
        // Faster: a slice cut short still lands its next hit exactly.
        let fast = slice_warp(24_000, &[6_000, 12_000], &Warp::constant(24_000, 0.5));
        assert_eq!(fast.output_at(12_000.0), 6_000.0);
        assert_eq!(fast.output_at(6_500.0), 3_500.0);
    }

    #[test]
    fn two_renders_are_identical() {
        let (pcm, onsets) = hits(6, 5_000);
        let warp = Warp::constant(pcm.frames(), 1.37);
        let a = render(&pcm, &onsets, &warp, &mut never_cancel()).unwrap();
        let b = render(&pcm, &onsets, &warp, &mut never_cancel()).unwrap();
        assert_eq!(a, b);
    }
}
