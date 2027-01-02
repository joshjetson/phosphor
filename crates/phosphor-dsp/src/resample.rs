//! Sample-rate conversion, offline: a recording at one rate made into the
//! same sound at another, before it is ever played.
//!
//! An audio file imported into a song at another rate than the engine's is
//! converted once, here, so the mixer then reads it sample for sample. The
//! mixer's own reader (`SamplePcm::read_cubic`) can play any rate in real
//! time, and does for a song opened on a machine at another rate — but a
//! cubic is not a filter. Measured: going down from 96 kHz it folds a
//! 27 kHz tone back into the band at full level (every other sample, kept),
//! and going up from 44.1 kHz to 96 it leaves an image of a 15 kHz tone only
//! 14 dB under it. Done once and offline, the conversion can afford a real
//! filter: here the same two are 105 and 118 dB down.
//!
//! # The filter
//!
//! Band-limited interpolation, the way Julius Smith's resampler does it:
//! every output frame is the input under a windowed sinc centred on the
//! instant it falls at, the sinc cut at the lower of the two Nyquists. A
//! Kaiser window of β 10 over 40 zero crossings each side gives a stopband
//! 100 dB down and a transition 8 % of the lower rate wide, centred on its
//! Nyquist — flat to 20 kHz at 44.1 kHz, and nothing below 20 kHz aliased or
//! imaged by more than the stopband.
//!
//! Two rates whose ratio is a fraction of small terms — 44.1 to 48 is
//! 147 / 160, 96 to 48 is 2 / 1 — put every output frame at one of a few
//! hundred places between two input frames, so the weights of each place
//! are worked out once and every frame after that is multiplies and adds:
//! five minutes of stereo at 44.1 kHz goes to 48 in under a second on an
//! M-series Mac. A pair whose fraction has too many places for their
//! weights to fit in [`MOST_WEIGHTS`] — a 192 kHz file into a 47 999 Hz
//! song — reads the kernel from a table of [`RESOLUTION`] points per zero
//! crossing instead, between its points by a straight line: the same
//! filter, a few times slower.
//!
//! Each output frame is placed by exact integer arithmetic on the two
//! rates, so a long file does not drift: frame `n` of the output is the
//! instant `n · from / to` of the input, to the last frame of an hour.
//! Outside the recording is silence, so the head and tail ring no more than
//! the filter's own length into it.

use std::sync::OnceLock;

use phosphor_plugin::sample::SamplePcm;

/// Zero crossings of the sinc on each side of its centre, at the lower of
/// the two rates.
const ZERO_CROSSINGS: usize = 40;

/// The Kaiser window's β: 0.1102 · (100 − 8.7), a 100 dB stopband.
const BETA: f64 = 10.06;

/// Kernel points per zero crossing, for the table a pair of rates with
/// too many places reads. The straight line between two of them is off by
/// under a part in 10⁷ of the kernel's height — far under the stopband,
/// summed over every tap.
const RESOLUTION: usize = 4096;

/// The most weights worked out ahead for one conversion: 16 MB of them.
const MOST_WEIGHTS: usize = 1 << 22;

/// Output frames between two looks at `keep_going`.
const CHUNK: usize = 4096;

/// `pcm` at `to` frames a second. `keep_going` hears the fraction done now
/// and then; answering `false` abandons the conversion and the answer is
/// `None`. At its own rate already, the recording comes back as it is.
#[must_use]
pub fn convert(pcm: &SamplePcm, to: u32, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<SamplePcm> {
    let from = pcm.sample_rate.round().max(0.0) as u32;
    if from == to || from == 0 || to == 0 || pcm.frames() == 0 {
        return Some(SamplePcm { sample_rate: to as f32, ..pcm.clone() });
    }
    let mut data = Vec::with_capacity(frames_at(pcm.frames(), from, to) as usize * usize::from(pcm.channels.clamp(1, 2)));
    let done = convert_into(pcm, to, &mut |chunk, done| {
        data.extend_from_slice(chunk);
        keep_going(done)
    });
    done.then(|| SamplePcm { data, channels: pcm.channels.clamp(1, 2), sample_rate: to as f32 })
}

/// [`convert`], handed over a chunk at a time — interleaved, with the
/// fraction done — rather than held whole: what lets a long file be written
/// to disk as it converts, with nothing of the output in memory. `emit`
/// answering `false` abandons it. Answers whether it ran to the end. A
/// recording already at `to` is handed over as it is.
pub fn convert_into(pcm: &SamplePcm, to: u32, emit: &mut dyn FnMut(&[f32], f32) -> bool) -> bool {
    let from = pcm.sample_rate.round().max(0.0) as u32;
    if from == to || from == 0 || to == 0 || pcm.frames() == 0 {
        return emit(&pcm.data, 1.0);
    }
    let plan = Plan::new(from, to, MOST_WEIGHTS);
    match pcm.channels {
        1 => plan.run::<1>(&pcm.data, emit),
        _ => plan.run::<2>(&pcm.data, emit),
    }
}

/// How many frames `frames` at `from` become at `to`: what a conversion
/// will make, known before it is made.
#[must_use]
pub fn frames_at(frames: u64, from: u32, to: u32) -> u64 {
    if from == 0 || from == to {
        return frames;
    }
    ((u128::from(frames) * u128::from(to) + u128::from(from / 2)) / u128::from(from)) as u64
}

/// How one pair of rates is converted: where each output frame falls, and
/// the weights of its taps.
struct Plan {
    from: u64,
    to: u64,
    /// The two rates' greatest common divisor: output frame `n` falls
    /// `(n · from mod to) / gcd` places of `to / gcd` past an input frame.
    gcd: u64,
    /// The lower rate over the input's: the sinc is stretched over more
    /// input frames going down, so it cuts at the output's Nyquist; going
    /// up it is cut at the input's own.
    scale: f64,
    /// Taps either side of the instant an output frame falls at.
    reach: i64,
    /// Every place's weights, `2 · reach` a place, when they fit.
    weights: Option<Vec<f32>>,
}

impl Plan {
    fn new(from: u32, to: u32, most: usize) -> Self {
        let (from, to) = (u64::from(from), u64::from(to));
        let gcd = gcd(from, to);
        let scale = (to as f64 / from as f64).min(1.0);
        let reach = (ZERO_CROSSINGS as f64 / scale).ceil() as i64;
        let mut plan = Self { from, to, gcd, scale, reach, weights: None };
        let places = to / gcd;
        let width = plan.width();
        if (places as usize).saturating_mul(width) <= most {
            let mut weights = vec![0.0f32; places as usize * width];
            for (place, row) in weights.chunks_mut(width).enumerate() {
                plan.fill(place as f64 / places as f64, row, |x| kernel_at(x) as f32);
            }
            plan.weights = Some(weights);
        }
        plan
    }

    fn width(&self) -> usize {
        2 * self.reach as usize
    }

    /// The weights of the taps for an output frame `frac` of the way from
    /// one input frame to the next: tap `j` is input frame
    /// `whole − reach + 1 + j`, read through `kernel` at its distance in
    /// the lower rate's frames.
    fn fill(&self, frac: f64, row: &mut [f32], kernel: impl Fn(f64) -> f32) {
        for (j, weight) in row.iter_mut().enumerate() {
            let x = ((self.reach - 1 - j as i64) as f64 + frac) * self.scale;
            *weight = kernel(x.abs()) * self.scale as f32;
        }
    }

    /// The conversion of `C` interleaved channels, handed to `emit` a chunk
    /// at a time: one weight per tap, shared by every channel. Answers
    /// whether it ran to the end.
    fn run<const C: usize>(&self, input: &[f32], emit: &mut dyn FnMut(&[f32], f32) -> bool) -> bool {
        let frames = (input.len() / C) as u64;
        let out_frames = frames_at(frames, self.from as u32, self.to as u32) as usize;
        let width = self.width();
        let table = self.weights.is_none().then(table);
        let mut scratch = vec![0.0f32; width];
        let mut out = Vec::with_capacity(CHUNK * C);
        for n in 0..out_frames {
            if n % CHUNK == 0 && n > 0 {
                if !emit(&out, n as f32 / out_frames as f32) {
                    return false;
                }
                out.clear();
            }
            out.extend_from_slice(&self.frame::<C>(n as u64, input, 0, table, &mut scratch));
        }
        emit(&out, 1.0)
    }

    /// Where output frame `n` falls, in input frames: the input frame at
    /// or before it, and how many `to`ths of a frame past that. Exact
    /// integer arithmetic, so nothing drifts.
    fn instant(&self, n: u64) -> (i64, u64) {
        let num = n * self.from;
        ((num / self.to) as i64, num % self.to)
    }

    /// Output frame `n`, from `input` — `C` channels interleaved, its first
    /// frame input frame `base` of the whole stream. Taps off either end of
    /// `input` are silence. `scratch` holds the weights a pair without
    /// weights worked out ahead reads from `table`.
    fn frame<const C: usize>(&self, n: u64, input: &[f32], base: i64, table: Option<&[f32]>, scratch: &mut [f32]) -> [f32; C] {
        let width = self.width();
        let (whole, rem) = self.instant(n);
        let weights: &[f32] = match &self.weights {
            Some(all) => {
                let place = (rem / self.gcd) as usize;
                &all[place * width..(place + 1) * width]
            }
            None => {
                let table = table.unwrap_or_default();
                self.fill(rem as f64 / self.to as f64, scratch, |x| read_table(table, x));
                scratch
            }
        };
        let frames = (input.len() / C) as i64;
        let first = whole - self.reach + 1 - base;
        let lo = (-first).max(0) as usize;
        let hi = (frames - first).clamp(0, width as i64) as usize;
        let mut acc = [0.0f32; C];
        if lo < hi {
            let start = (first + lo as i64) as usize * C;
            let (taps, _) = input[start..start + (hi - lo) * C].as_chunks::<C>();
            for (&w, frame) in weights[lo..hi].iter().zip(taps) {
                for (sum, &s) in acc.iter_mut().zip(frame) {
                    *sum += w * s;
                }
            }
        }
        acc
    }
}

/// The same conversion, live: stereo arriving a block at a time — a
/// capture of the computer's sound at the rate the system gives it — made
/// into the engine's rate as it comes, with the same filter and the same
/// exact placing as [`convert`]. Output frame `n` is still the instant
/// `n · from / to` of everything pushed, however the blocks fall.
///
/// A frame is made once the input reaches the last tap it needs, so the
/// output trails the input by the filter's reach — about a millisecond —
/// and [`Streaming::push`] says by how much, for whoever stamps the time
/// the sound was captured. Work is bounded by what is pushed; the only
/// allocation after the first blocks is the history growing to the
/// longest block seen.
pub struct Streaming {
    plan: Plan,
    /// The input still needed, stereo interleaved: from the first tap of
    /// the next frame to be made onwards.
    history: Vec<f32>,
    /// The input frame `history` starts at.
    base: i64,
    /// Input frames pushed so far.
    received: u64,
    /// Output frames made so far.
    made: u64,
    scratch: Vec<f32>,
}

impl Streaming {
    /// A converter from `from` frames a second to `to`.
    #[must_use]
    pub fn new(from: u32, to: u32) -> Self {
        let plan = Plan::new(from.max(1), to.max(1), MOST_WEIGHTS);
        let scratch = vec![0.0; plan.width()];
        Self { plan, history: Vec::new(), base: 0, received: 0, made: 0, scratch }
    }

    /// Whether it converts at all: two equal rates pass straight through.
    #[must_use]
    pub fn converts(&self) -> bool {
        self.plan.from != self.plan.to
    }

    /// Take `input` — stereo, interleaved, at the rate converted from — and
    /// add every output frame it completes to `out`. Answers where the
    /// first of them falls, in input frames from the start of `input`:
    /// negative, by about the filter's reach, since it is made from input
    /// that came before. `None` when nothing was completed.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Option<f64> {
        let frames = (input.len() / 2) as u64;
        if !self.converts() {
            out.extend_from_slice(&input[..frames as usize * 2]);
            self.received += frames;
            return (frames > 0).then_some(0.0);
        }
        let start = self.received;
        self.history.extend_from_slice(&input[..frames as usize * 2]);
        self.received += frames;
        let table = self.plan.weights.is_none().then(table);
        let reach = self.plan.reach;
        let mut first = None;
        loop {
            let (whole, rem) = self.plan.instant(self.made);
            // Its last tap is input frame `whole + reach`.
            if whole + reach >= self.received as i64 {
                break;
            }
            if first.is_none() {
                first = Some(whole as f64 + rem as f64 / self.plan.to as f64 - start as f64);
            }
            out.extend_from_slice(&self.plan.frame::<2>(self.made, &self.history, self.base, table, &mut self.scratch));
            self.made += 1;
        }
        // Keep from the next frame's first tap on.
        let keep_from = self.plan.instant(self.made).0 - reach + 1;
        let drop = (keep_from - self.base).clamp(0, (self.history.len() / 2) as i64);
        self.history.drain(..drop as usize * 2);
        self.base += drop;
        first
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// The windowed sinc at `x` frames of the lower rate from its centre.
fn kernel_at(x: f64) -> f64 {
    if x >= ZERO_CROSSINGS as f64 {
        return 0.0;
    }
    let sinc = if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
    let r = x / ZERO_CROSSINGS as f64;
    sinc * bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(BETA)
}

/// The kernel from its centre out, [`RESOLUTION`] points per zero
/// crossing, with a zero past the end so the last point has a neighbour —
/// made the first time a pair of rates needs it.
fn table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..ZERO_CROSSINGS * RESOLUTION).map(|j| kernel_at(j as f64 / RESOLUTION as f64) as f32).chain([0.0]).collect()
    })
}

/// The table at `x`, between its points by a straight line.
fn read_table(table: &[f32], x: f64) -> f32 {
    let p = x * RESOLUTION as f64;
    let i = p as usize;
    if i + 1 >= table.len() {
        return 0.0;
    }
    let w = (p - i as f64) as f32;
    table[i] + w * (table[i + 1] - table[i])
}

/// Four-point Hermite between `x1` and `x2`, `f` of the way: the cheap
/// reader for a head that moves through audio in real time (Tune's
/// engine) or grain by grain (the take editor's), where a sinc would cost
/// too much and a straight line would dull the top.
#[inline]
pub(crate) fn hermite(x0: f64, x1: f64, x2: f64, x3: f64, f: f64) -> f64 {
    let c1 = 0.5 * (x2 - x0);
    let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
    let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
    ((c3 * f + c2) * f + c1) * f + x1
}

/// The modified Bessel function of the first kind, order zero, by its
/// series, which converges fast for the arguments a window uses. Shared
/// with the tests' Kaiser window.
pub(crate) fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0f64, 1.0f64);
    let quarter = x * x / 4.0;
    for k in 1..200 {
        term *= quarter / (k * k) as f64;
        sum += term;
        if term < sum * 1.0e-17 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{alias_db, rms, tone_amplitude};

    fn tone(hz: f64, rate: u32, frames: usize, channels: u16) -> SamplePcm {
        let data = (0..frames)
            .flat_map(|i| {
                let s = (0.5 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin()) as f32;
                std::iter::repeat_n(s, usize::from(channels))
            })
            .collect();
        SamplePcm { data, channels, sample_rate: rate as f32 }
    }

    fn convert_all(pcm: &SamplePcm, to: u32) -> SamplePcm {
        convert(pcm, to, &mut |_| true).unwrap()
    }

    /// The middle of a conversion, away from the head and tail the filter
    /// rings into: a power of two long, for the FFT.
    fn middle(pcm: &SamplePcm, channel: usize, len: usize) -> Vec<f32> {
        let c = usize::from(pcm.channels);
        let start = (pcm.frames() as usize - len) / 2;
        (start..start + len).map(|f| pcm.data[f * c + channel]).collect()
    }

    #[test]
    fn the_same_rate_is_the_recording_itself() {
        let pcm = tone(1_000.0, 48_000, 1_000, 2);
        assert_eq!(convert_all(&pcm, 48_000), pcm);
    }

    /// Every common pair keeps its length in time, to the frame.
    #[test]
    fn a_conversion_lasts_as_long_as_the_recording() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000), (22_050, 96_000), (44_056, 48_000)] {
            let pcm = tone(440.0, from, from as usize / 10, 1);
            let out = convert_all(&pcm, to);
            let seconds = pcm.frames() as f64 / f64::from(from);
            assert_eq!(out.frames(), (seconds * f64::from(to)).round() as u64, "{from} to {to}");
            assert_eq!(out.sample_rate, to as f32);
        }
    }

    /// A tone keeps its pitch and its level through the passband — 1 kHz
    /// and 20 kHz going 44.1 up to 48, and down again — within a hundredth
    /// of a decibel, both channels alike.
    #[test]
    fn the_passband_is_flat_to_twenty_kilohertz() {
        for hz in [1_000.0, 10_000.0, 20_000.0] {
            for (from, to) in [(44_100, 48_000), (48_000, 44_100)] {
                let out = convert_all(&tone(hz, from, 16_384, 2), to);
                for channel in 0..2 {
                    let mid = middle(&out, channel, 8_192);
                    let amp = tone_amplitude(&mid, hz, f64::from(to));
                    let db = 20.0 * (amp / 0.5).log10();
                    assert!(db.abs() < 0.01, "{hz} Hz {from} to {to}: {db:+.4} dB");
                }
            }
        }
    }

    /// Going down from 96 kHz, what is above the new Nyquist goes: a tone
    /// at 27 and at 40 kHz leaves under −100 dB of itself folded into the
    /// band.
    #[test]
    fn what_is_above_the_new_nyquist_does_not_fold_back() {
        for hz in [27_000.0, 40_000.0] {
            let out = convert_all(&tone(hz, 96_000, 32_768, 1), 48_000);
            let left = 20.0 * (rms(&middle(&out, 0, 8_192)) / (0.5 / 2f64.sqrt())).log10();
            assert!(left < -100.0, "{hz} Hz folded back at {left:.1} dB");
        }
    }

    /// Going up from 44.1 kHz to 96, a 15 kHz tone leaves no image at
    /// 29.1 kHz: everything that is not the tone is under −100 dB of it.
    #[test]
    fn going_up_leaves_no_image_of_the_band() {
        let out = convert_all(&tone(15_000.0, 44_100, 32_768, 1), 96_000);
        let alias = alias_db(&middle(&out, 0, 65_536), &[15_000.0], 96_000.0, 48_000.0);
        assert!(alias < -100.0, "image at {alias:.1} dB");
    }

    /// A click stays where it was in time: frame 4 410 at 44.1 kHz is a
    /// tenth of a second, frame 4 800 at 48.
    #[test]
    fn a_click_lands_at_the_same_instant() {
        let mut pcm = SamplePcm { data: vec![0.0; 8_820], channels: 1, sample_rate: 44_100.0 };
        pcm.data[4_410] = 1.0;
        let out = convert_all(&pcm, 48_000);
        let peak = out.data.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
        assert_eq!(peak, Some(4_800));
    }

    /// The table a pair with too many places reads gives what the weights
    /// worked out ahead give, to well under the stopband.
    #[test]
    fn the_table_and_the_weights_ahead_agree() {
        let pcm = tone(7_000.0, 44_100, 8_000, 2);
        for to in [48_000, 22_050] {
            let ahead = Plan::new(44_100, to, MOST_WEIGHTS);
            let read = Plan::new(44_100, to, 0);
            assert!(ahead.weights.is_some() && read.weights.is_none());
            let all = |plan: &Plan| {
                let mut out = Vec::new();
                assert!(plan.run::<2>(&pcm.data, &mut |chunk, _| {
                    out.extend_from_slice(chunk);
                    true
                }));
                out
            };
            let (a, b) = (all(&ahead), all(&read));
            assert_eq!(a.len(), b.len());
            let worst = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1.0e-5, "{to}: {worst}");
        }
    }

    /// Live, a block at a time in blocks of every size, the conversion is
    /// the offline one to the sample: the same frames, at the same
    /// instants, however the capture happens to hand its sound over.
    #[test]
    fn streaming_is_the_offline_conversion_a_block_at_a_time() {
        for (from, to) in [(48_000, 44_100), (44_100, 48_000), (48_000, 96_000), (48_000, 47_999)] {
            let pcm = tone(3_000.0, from, 9_000, 2);
            let whole = convert_all(&pcm, to);
            let mut live = Streaming::new(from, to);
            let mut out = Vec::new();
            let mut at = 0;
            for size in [1usize, 7, 480, 1024, 333].iter().cycle() {
                if at >= pcm.data.len() {
                    break;
                }
                let end = (at + size * 2).min(pcm.data.len());
                live.push(&pcm.data[at..end], &mut out);
                at = end;
            }
            // The live one stops short by the frames whose taps reach past
            // what was pushed; the offline one rings into silence there.
            let reach = Plan::new(from, to, MOST_WEIGHTS).reach as usize;
            let made = out.len() / 2;
            assert!(made + reach * to as usize / from as usize + 2 >= whole.frames() as usize, "{from} to {to}: {made}");
            let worst = out.iter().zip(&whole.data).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1.0e-6, "{from} to {to}: {worst}");
        }
    }

    /// The first frame each push completes is placed where it falls in the
    /// input, behind the block by the filter's reach; and equal rates pass
    /// straight through.
    #[test]
    fn a_push_says_where_its_first_frame_falls() {
        let mut live = Streaming::new(48_000, 44_100);
        let mut out = Vec::new();
        assert_eq!(live.push(&[0.0; 2 * 10], &mut out), None, "made a frame before its taps had arrived");
        let block = vec![0.0f32; 2 * 4_800];
        live.push(&block, &mut out);
        out.clear();
        let at = live.push(&block, &mut out).unwrap();
        let frames_before = out.len();
        assert!(frames_before > 0);
        let reach = Plan::new(48_000, 44_100, MOST_WEIGHTS).reach as f64;
        assert!((-reach - 2.0..0.0).contains(&at), "{at}");
        let mut same = Streaming::new(48_000, 48_000);
        assert!(!same.converts());
        out.clear();
        assert_eq!(same.push(&[0.5, -0.5], &mut out), Some(0.0));
        assert_eq!(out, [0.5, -0.5]);
    }

    #[test]
    fn a_conversion_stops_when_asked() {
        let pcm = tone(440.0, 44_100, 44_100, 2);
        let mut asked = 0;
        assert!(convert(&pcm, 48_000, &mut |_| {
            asked += 1;
            asked < 3
        })
        .is_none());
        assert_eq!(asked, 3);
    }
}
