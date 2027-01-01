//! Two times, and the filter that gets us there.
//!
//! Shared by the effects that have to run something at twice the session's
//! rate — the tape's hysteresis, the vintage sampler's converter, the
//! limiter's clipper — so there is one oversampler in the crate and not one
//! per effect, with a choice of two halfbands: the short minimum-phase one
//! everything used first, and a linear-phase one for a stage that must stay
//! flat to 20 kHz and line up with a plain delay. Moved here out of the
//! tape unchanged, coefficient for coefficient and in the same summation
//! order, which is why the tape renders bit for bit as it did before.

/// The oversampling filter, minimum phase.
///
/// A 31-tap Kaiser halfband — passband to 0.38 of the base rate flat within
/// 0.006 dB, stopband from 0.62 of it down 67.7 dB — factored into its
/// minimum-phase form. The linear-phase original carries 15 samples of delay
/// at the doubled rate; this carries 2.4 at the base rate for the
/// interpolator and decimator *together*, and no effect that uses it reports
/// latency because there is none in it worth reporting.
///
/// Two times and not sixteen. The tape's paper asks for 16× to host a real
/// 55 kHz bias tone and we do not have one, so the requirement collapses to
/// alias rejection: measured on two tones at 5.5 and 7.1 kHz at −6 dBFS each
/// with the tape's drive at maximum, the worst non-harmonic product is
/// −63.8 dBc at 2× against −45.6 dBc at 1×.
const HALFBAND: [f64; 31] = [
    1.722_128_518_035_795e-2,
    1.031_713_265_776_887e-1,
    2.802_271_107_654_785e-1,
    4.254_891_154_434_087e-1,
    3.355_661_815_319_846e-1,
    2.138_983_797_885_064e-2,
    -2.015_341_864_008_128e-1,
    -1.074_905_527_224_605e-1,
    1.019_466_484_434_758e-1,
    1.057_979_381_183_314e-1,
    -4.899_980_165_754_101e-2,
    -8.518_021_939_915_828e-2,
    2.247_233_790_419_471e-2,
    6.308_862_430_681_114e-2,
    -9.808_305_096_766_16e-3,
    -4.404_752_713_683_208e-2,
    4.253_780_722_500_224e-3,
    2.903_634_892_482_064e-2,
    -2.158_439_817_612_334e-3,
    -1.794_315_313_340_966e-2,
    1.544_559_997_153_264e-3,
    1.026_676_736_013_755e-2,
    -1.369_931_879_800_565e-3,
    -5.291_189_639_242_592e-3,
    1.274_511_352_487_694e-3,
    2.443_846_156_775_288e-3,
    -9.863_837_090_284_282e-4,
    -9.395_974_451_021_351e-4,
    6.208_499_520_409_597e-4,
    2.424_183_024_190_434e-4,
    -3.042_009_811_501_558e-4,
];

/// The limiter's clip stage's filter, linear phase.
///
/// A 63-tap Kaiser halfband (β 7.86): flat within 0.001 dB to 0.42 of the
/// base rate (20.1 kHz at 48 kHz), down 78.7 dB from 0.58 of it. A mastering
/// stage must not dull the top octave the way the minimum-phase filter's
/// 0.38 would, and it must not smear phase either, since its dry twin is a
/// plain delay it crossfades with: the pair carries exactly 31 samples of
/// delay at the base rate, so the dry is held back 31 samples and the two
/// line up. Its centre tap is exactly a half and every other even tap
/// exactly zero, so the interpolator passes the input's own samples
/// through untouched at the even points.
const LINEAR: [f64; 63] = [
    -2.744_267_472_108_361e-5, 0.0, 1.197_051_821_386_163e-4, 0.0,
    -3.158_352_207_053_954e-4, 0.0, 6.766_592_920_799_049e-4, 0.0,
    -1.281_212_528_167_017e-3, 0.0, 2.228_789_824_478_838e-3, 0.0,
    -3.642_289_596_773_477e-3, 0.0, 5.675_232_386_604_234e-3, 0.0,
    -8.527_338_908_055_654e-3, 0.0, 1.247_922_112_094_588e-2, 0.0,
    -1.797_137_307_651_137e-2, 0.0, 2.579_628_939_849_855e-2, 0.0,
    -3.762_829_861_757_986e-2, 0.0, 5.783_241_723_091_181e-2, 0.0,
    -1.025_115_160_313_414e-1, 0.0, 3.170_969_922_181_974e-1, 0.5,
    3.170_969_922_181_974e-1, 0.0, -1.025_115_160_313_414e-1, 0.0,
    5.783_241_723_091_181e-2, 0.0, -3.762_829_861_757_986e-2, 0.0,
    2.579_628_939_849_855e-2, 0.0, -1.797_137_307_651_137e-2, 0.0,
    1.247_922_112_094_588e-2, 0.0, -8.527_338_908_055_654e-3, 0.0,
    5.675_232_386_604_234e-3, 0.0, -3.642_289_596_773_477e-3, 0.0,
    2.228_789_824_478_838e-3, 0.0, -1.281_212_528_167_017e-3, 0.0,
    6.766_592_920_799_049e-4, 0.0, -3.158_352_207_053_954e-4, 0.0,
    1.197_051_821_386_163e-4, 0.0, -2.744_267_472_108_361e-5,
];

/// The second of two 2× stages, from twice the rate to four times: a
/// 25-tap Kaiser halfband (β 8.96, its end taps zero). What it is given has
/// already been band-limited to the base rate's band by the first stage, so
/// its transition can be wide — flat within 0.0006 dB to an eighth of its
/// rate, down 83.5 dB from three eighths — and it is short: 12 samples of
/// delay at four times the rate each way, 6 at the base rate for the pair.
const LINEAR_WIDE: [f64; 25] = [
    0.0, -2.171_299_418_771_675e-4, 0.0, 2.112_001_329_630_832e-3,
    0.0, -9.417_128_389_448_392e-3, 0.0, 2.960_806_856_451_565e-2,
    0.0, -8.116_818_977_811_711e-2, 0.0, 3.090_823_782_152_962e-1,
    0.5, 3.090_823_782_152_962e-1, 0.0, -8.116_818_977_811_711e-2,
    0.0, 2.960_806_856_451_565e-2, 0.0, -9.417_128_389_448_392e-3,
    0.0, 2.112_001_329_630_832e-3, 0.0, -2.171_299_418_771_675e-4,
    0.0,
];

/// The longest filter here, which every history is sized for: a shorter
/// one reads the front of the same arrays, the same values in the same
/// order, so the tape and the others render as they always did.
const MOST_TAPS: usize = LINEAR.len();
const MOST_BRANCH: usize = MOST_TAPS.div_ceil(2);

/// One of the halfbands: its taps, zero-padded, and the two polyphase
/// branches of its interpolator.
pub(crate) trait Halfband: Copy + std::fmt::Debug + 'static {
    /// How many taps it has, and how long each polyphase branch is.
    const TAPS: usize;
    const BRANCH: usize = Self::TAPS.div_ceil(2);
    const KERNEL: [f64; MOST_TAPS];
    /// The interpolator's two branches, already doubled for the gain a
    /// zero-stuffed upsampler loses.
    const UP_EVEN: [f64; MOST_BRANCH] = up_branch(&Self::KERNEL, Self::TAPS, 0);
    const UP_ODD: [f64; MOST_BRANCH] = up_branch(&Self::KERNEL, Self::TAPS, 1);
}

/// The house's 2× filter (above): short, minimum phase, no delay to report.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MinimumPhase;

impl Halfband for MinimumPhase {
    const TAPS: usize = HALFBAND.len();
    const KERNEL: [f64; MOST_TAPS] = pad(&HALFBAND);
}

/// The limiter's clip stage's filter (above): flat to 20 kHz, linear
/// phase, 31 samples of delay for the pair.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LinearPhase;

impl Halfband for LinearPhase {
    const TAPS: usize = LINEAR.len();
    const KERNEL: [f64; MOST_TAPS] = pad(&LINEAR);
}

/// The second stage of four times (above): short and wide, linear phase.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LinearPhaseWide;

impl Halfband for LinearPhaseWide {
    const TAPS: usize = LINEAR_WIDE.len();
    const KERNEL: [f64; MOST_TAPS] = pad(&LINEAR_WIDE);
}

/// Samples of delay the two linear-phase stages carry, up and down, at the
/// base rate: the first's pair, and the second's at half its own rate.
pub(crate) const LINEAR_PAIR_DELAY: usize = (LINEAR.len() - 1) / 2 + (LINEAR_WIDE.len() - 1) / 4;

const fn pad<const N: usize>(taps: &[f64; N]) -> [f64; MOST_TAPS] {
    let mut out = [0.0; MOST_TAPS];
    let mut i = 0;
    while i < N {
        out[i] = taps[i];
        i += 1;
    }
    out
}

const fn up_branch(kernel: &[f64; MOST_TAPS], taps: usize, phase: usize) -> [f64; MOST_BRANCH] {
    let mut out = [0.0; MOST_BRANCH];
    let mut i = 0;
    while i < taps.div_ceil(2) {
        let tap = 2 * i + phase;
        out[i] = if tap < taps { 2.0 * kernel[tap] } else { 0.0 };
        i += 1;
    }
    out
}

/// The interpolator and decimator for one channel.
///
/// Both histories are written twice — once at the head and once a window
/// later — so the dot product is over a contiguous slice and the compiler can
/// vectorise it, rather than a wrapping index it cannot.
#[derive(Debug, Clone)]
pub(crate) struct Oversampler<K: Halfband = MinimumPhase> {
    up: [f64; MOST_BRANCH * 2],
    up_pos: usize,
    down: Decimator<K>,
}

impl<K: Halfband> Oversampler<K> {
    pub(crate) fn new() -> Self {
        Self { up: [0.0; MOST_BRANCH * 2], up_pos: 0, down: Decimator::new() }
    }

    pub(crate) fn clear(&mut self) {
        self.up = [0.0; MOST_BRANCH * 2];
        self.up_pos = 0;
        self.down.clear();
    }

    /// Whether both histories are empty: silence in is silence out, and a
    /// history of zeros is the same wherever its head is.
    pub(crate) fn is_silent(&self) -> bool {
        self.up.iter().all(|&s| s == 0.0) && self.down.is_silent()
    }

    /// With the input side empty, the one level the output side holds
    /// throughout, as bits: silence in and that level back from the stage
    /// between give the same history and the same output wherever the
    /// heads are — what a stage left holding a level, as the tape's medium
    /// holds its remanence, rests on.
    pub(crate) fn held_level(&self) -> Option<u64> {
        self.up.iter().all(|&s| s == 0.0).then(|| self.down.level()).flatten()
    }

    /// One input sample in, two oversampled samples out, in time order.
    #[inline]
    pub(crate) fn upsample(&mut self, x: f64) -> (f64, f64) {
        let branch = K::BRANCH;
        self.up_pos = if self.up_pos == 0 { branch - 1 } else { self.up_pos - 1 };
        self.up[self.up_pos] = x;
        self.up[self.up_pos + branch] = x;
        let window = &self.up[self.up_pos..self.up_pos + branch];
        (dot(&K::UP_EVEN[..branch], window), dot(&K::UP_ODD[..branch], window))
    }

    /// Two oversampled samples in, one output sample out.
    #[inline]
    pub(crate) fn downsample(&mut self, first: f64, second: f64) -> f64 {
        self.down.downsample(first, second)
    }
}

/// Four times, for a curve driven hard enough that twice leaves its folds
/// audible: the house minimum-phase halfband to twice the rate, then the
/// short wide one ([`LinearPhaseWide`]) from twice to four times, whose
/// wide transition is all a band already limited by the first stage needs.
/// About 8½ samples of delay at the base rate for the pair of pairs: the
/// first's 2.4 and the second's 6.
#[derive(Debug, Clone)]
pub(crate) struct Fourfold {
    outer: Oversampler<MinimumPhase>,
    inner: Oversampler<LinearPhaseWide>,
}

impl Fourfold {
    pub(crate) fn new() -> Self {
        Self { outer: Oversampler::new(), inner: Oversampler::new() }
    }

    pub(crate) fn clear(&mut self) {
        self.outer.clear();
        self.inner.clear();
    }

    /// Whether both stages are empty.
    pub(crate) fn is_silent(&self) -> bool {
        self.outer.is_silent() && self.inner.is_silent()
    }

    /// One input sample in, four at four times the rate out, in time order.
    #[inline]
    pub(crate) fn upsample(&mut self, x: f64) -> [f64; 4] {
        let (a, b) = self.outer.upsample(x);
        let (a0, a1) = self.inner.upsample(a);
        let (b0, b1) = self.inner.upsample(b);
        [a0, a1, b0, b1]
    }

    /// Four samples at four times the rate in, one out.
    #[inline]
    pub(crate) fn downsample(&mut self, y: [f64; 4]) -> f64 {
        let a = self.inner.downsample(y[0], y[1]);
        let b = self.inner.downsample(y[2], y[3]);
        self.outer.downsample(a, b)
    }
}

/// The decimating half on its own, for a source that is made at twice the
/// rate in the first place — an oscillator — and so has nothing to
/// interpolate.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Decimator<K: Halfband = MinimumPhase> {
    history: [f64; MOST_TAPS * 2],
    pos: usize,
    kernel: std::marker::PhantomData<K>,
}

impl<K: Halfband> Decimator<K> {
    pub(crate) const fn new() -> Self {
        Self { history: [0.0; MOST_TAPS * 2], pos: 0, kernel: std::marker::PhantomData }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// Whether the history is empty.
    pub(crate) fn is_silent(&self) -> bool {
        self.history.iter().all(|&s| s == 0.0)
    }

    /// The one value every sample of the history holds, as bits, if they
    /// all hold the same: the filter's window is then the same wherever
    /// its head is. Only the front of the history is its own (see
    /// [`MOST_TAPS`]), and the second copy follows the first.
    pub(crate) fn level(&self) -> Option<u64> {
        let first = self.history[0].to_bits();
        self.history[..K::TAPS].iter().all(|s| s.to_bits() == first).then_some(first)
    }

    /// Two samples at twice the rate in, one out.
    #[inline]
    pub(crate) fn downsample(&mut self, first: f64, second: f64) -> f64 {
        let taps = K::TAPS;
        for value in [first, second] {
            self.pos = if self.pos == 0 { taps - 1 } else { self.pos - 1 };
            self.history[self.pos] = value;
            self.history[self.pos + taps] = value;
        }
        dot(&K::KERNEL[..taps], &self.history[self.pos..self.pos + taps])
    }
}

/// The dot product at the heart of both filters, on four accumulators.
///
/// The obvious single-accumulator loop is *latency* bound rather than
/// throughput bound: every multiply-add waits for the one before it, and at
/// four cycles apiece a 31-tap filter is 124 cycles of a processor that could
/// have issued four of them per cycle. Four partial sums break the chain and
/// measured 40% off the tape's cost. The summation order changes, which is
/// why this is one function and not four hand-unrolled copies.
#[inline]
fn dot(h: &[f64], window: &[f64]) -> f64 {
    let n = h.len().min(window.len());
    let mut acc = [0.0f64; 4];
    let mut i = 0;
    while i + 4 <= n {
        acc[0] = h[i].mul_add(window[i], acc[0]);
        acc[1] = h[i + 1].mul_add(window[i + 1], acc[1]);
        acc[2] = h[i + 2].mul_add(window[i + 2], acc[2]);
        acc[3] = h[i + 3].mul_add(window[i + 3], acc[3]);
        i += 4;
    }
    let mut tail = 0.0;
    while i < n {
        tail = h[i].mul_add(window[i], tail);
        i += 1;
    }
    (acc[0] + acc[1]) + (acc[2] + acc[3]) + tail
}
