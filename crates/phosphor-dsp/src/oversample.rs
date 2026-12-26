//! Two times, and the filter that gets us there.
//!
//! Shared by the effects that have to run something at twice the session's
//! rate — the tape's hysteresis, the vintage sampler's converter — so there
//! is one halfband in the crate and not one per effect. Moved here out of the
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

/// How many taps the halfband has, and how long each polyphase branch is.
const TAPS: usize = HALFBAND.len();
const BRANCH: usize = TAPS.div_ceil(2);

/// The two polyphase branches of the interpolator, already doubled for the
/// gain a zero-stuffed upsampler loses.
const UP_EVEN: [f64; BRANCH] = up_branch(0);
const UP_ODD: [f64; BRANCH] = up_branch(1);

const fn up_branch(phase: usize) -> [f64; BRANCH] {
    let mut out = [0.0; BRANCH];
    let mut i = 0;
    while i < BRANCH {
        let tap = 2 * i + phase;
        out[i] = if tap < TAPS { 2.0 * HALFBAND[tap] } else { 0.0 };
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
pub(crate) struct Oversampler {
    up: [f64; BRANCH * 2],
    up_pos: usize,
    down: Decimator,
}

impl Oversampler {
    pub(crate) fn new() -> Self {
        Self { up: [0.0; BRANCH * 2], up_pos: 0, down: Decimator::new() }
    }

    pub(crate) fn clear(&mut self) {
        self.up = [0.0; BRANCH * 2];
        self.up_pos = 0;
        self.down.clear();
    }

    /// One input sample in, two oversampled samples out, in time order.
    #[inline]
    pub(crate) fn upsample(&mut self, x: f64) -> (f64, f64) {
        self.up_pos = if self.up_pos == 0 { BRANCH - 1 } else { self.up_pos - 1 };
        self.up[self.up_pos] = x;
        self.up[self.up_pos + BRANCH] = x;
        let window = &self.up[self.up_pos..self.up_pos + BRANCH];
        (dot(&UP_EVEN, window), dot(&UP_ODD, window))
    }

    /// Two oversampled samples in, one output sample out.
    #[inline]
    pub(crate) fn downsample(&mut self, first: f64, second: f64) -> f64 {
        self.down.downsample(first, second)
    }
}

/// The decimating half on its own, for a source that is made at twice the
/// rate in the first place — an oscillator — and so has nothing to
/// interpolate.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Decimator {
    history: [f64; TAPS * 2],
    pos: usize,
}

impl Decimator {
    pub(crate) const fn new() -> Self {
        Self { history: [0.0; TAPS * 2], pos: 0 }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// Two samples at twice the rate in, one out.
    #[inline]
    pub(crate) fn downsample(&mut self, first: f64, second: f64) -> f64 {
        for value in [first, second] {
            self.pos = if self.pos == 0 { TAPS - 1 } else { self.pos - 1 };
            self.history[self.pos] = value;
            self.history[self.pos + TAPS] = value;
        }
        dot(&HALFBAND, &self.history[self.pos..self.pos + TAPS])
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
