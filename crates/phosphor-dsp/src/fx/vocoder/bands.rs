//! One whole bank: the analysis of the voice and the synthesis of the
//! carrier for one band layout, and everything that keeps a level a band.
//!
//! ```text
//! voice  I ─ analysis bank ─┐
//!        Q ─ analysis bank ─┴─ √(I²+Q²) ─ follow ─ hold ─ formant ─┐
//! carrier I ─ synthesis bank ──────────────────────────────────────┼─ × ─ ± ─ pan ─ Σ ─ L R
//!         Q ─ synthesis bank ─ √(I²+Q²) ─ even ───────────────────┘
//! ```
//!
//! The vocoder keeps two of these, so a change in the band count is a
//! 20 ms crossfade from one bank to the other rather than a bank torn
//! down under the sound.

use super::bank::{Bank, BankCoeffs};
use super::design::band;
use super::even::Evenness;
use super::follow::Followers;
use super::formant::FormantMap;
use super::layout::Layout;
use super::params::MAX_BANDS;

/// How much wider than its layout an analysis band is: the measured best
/// sum (0.67 dB ripple, crosstalk −31.5 dB two bands away). Fixed, so the
/// measurement never changes with the tone; `width` moves only the
/// synthesis bands.
pub(super) const ANALYSIS_WIDEN: f64 = 1.2;

/// The output's level: what one band's level times its carrier is
/// multiplied by, before the square root of the band count that keeps the
/// level the same at every count. Calibrated so the default sound, a
/// −18 dBFS RMS voice and a −12 dBFS saw, comes out within 3 LU of the
/// saw (see the tests); measured on the carrier as `even` leaves it, its
/// power kept (see `even`).
pub(super) const OUTPUT_REFERENCE: f32 = 2.4;

/// How close two band designs have to be to count as the same, as a
/// fraction: a glide's last steps redesign nothing.
const SAME: f64 = 1.0e-6;

/// A pan position's pair of gains, centre exactly unity, the ends 3 dB up:
/// the mixer's own law, so a band panned by `spread` sits where a track
/// panned the same would.
fn pan_pair(pan: f64) -> (f32, f32) {
    if pan == 0.0 {
        return (1.0, 1.0);
    }
    let theta = (pan.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
    let norm = std::f64::consts::SQRT_2;
    ((norm * theta.cos()) as f32, (norm * theta.sin()) as f32)
}

/// One bank, for one layout.
#[derive(Debug, Clone)]
pub(super) struct BandSet {
    layout: Layout,
    /// What the coefficients were designed for: low, high, width.
    designed: (f64, f64, f64),
    shift: f64,
    spread: f64,
    analysis: BankCoeffs,
    synthesis: BankCoeffs,
    voice_i: Bank,
    voice_q: Bank,
    carrier_i: Bank,
    carrier_q: Bank,
    followers: Followers,
    pub(super) even: Evenness,
    formant: FormantMap,
    /// Each band's output gain into the left and right, its polarity, its
    /// pan and the output reference folded in.
    to_left: [f32; MAX_BANDS],
    to_right: [f32; MAX_BANDS],
    // This sample's working arrays.
    ai: [f32; MAX_BANDS],
    aq: [f32; MAX_BANDS],
    ci: [f32; MAX_BANDS],
    cq: [f32; MAX_BANDS],
    heard: [f32; MAX_BANDS],
    applied: [f32; MAX_BANDS],
    /// The loudest level each band applied since the meter last read it.
    peak: [f32; MAX_BANDS],
}

impl BandSet {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            layout: Layout::new(20, 100.0, 8_000.0),
            designed: (f64::NAN, f64::NAN, f64::NAN),
            shift: f64::NAN,
            spread: f64::NAN,
            analysis: BankCoeffs::new(),
            synthesis: BankCoeffs::new(),
            voice_i: Bank::new(),
            voice_q: Bank::new(),
            carrier_i: Bank::new(),
            carrier_q: Bank::new(),
            followers: Followers::new(),
            even: Evenness::new(fs),
            formant: FormantMap::new(),
            to_left: [0.0; MAX_BANDS],
            to_right: [0.0; MAX_BANDS],
            ai: [0.0; MAX_BANDS],
            aq: [0.0; MAX_BANDS],
            ci: [0.0; MAX_BANDS],
            cq: [0.0; MAX_BANDS],
            heard: [0.0; MAX_BANDS],
            applied: [0.0; MAX_BANDS],
            peak: [0.0; MAX_BANDS],
        }
    }

    pub(super) fn bands(&self) -> usize {
        self.layout.bands
    }

    pub(super) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// A fresh bank of `bands` for these settings, from rest.
    pub(super) fn configure(&mut self, bands: usize, (low, high, width): (f64, f64, f64), (shift, spread): (f64, f64), fs: f64) {
        self.layout = Layout::new(bands, low, high);
        self.analysis.set_bands(bands);
        self.synthesis.set_bands(bands);
        self.designed = (f64::NAN, f64::NAN, f64::NAN);
        (self.shift, self.spread) = (f64::NAN, f64::NAN);
        self.retune((low, high, width), (shift, spread), fs);
        self.reset();
    }

    /// The bands moved to these settings, redesigning only what changed:
    /// once a control step, and nothing at all once a glide has landed.
    pub(super) fn retune(&mut self, (low, high, width): (f64, f64, f64), (shift, spread): (f64, f64), fs: f64) {
        // A NaN anywhere counts as moved, so a bad value is redesigned
        // away rather than kept.
        let moved = |a: f64, b: f64| {
            !matches!((a - b).abs().partial_cmp(&(SAME * b.abs())), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal))
        };
        let (l0, h0, w0) = self.designed;
        let range = moved(low, l0) || moved(high, h0);
        if range {
            self.layout = Layout::new(self.layout.bands, low, high);
        }
        if range || moved(width, w0) {
            for b in 0..self.layout.bands {
                let (lo, hi) = (self.layout.low_edge[b], self.layout.high_edge[b]);
                if range {
                    self.analysis.set(b, &band(lo, hi, ANALYSIS_WIDEN, fs));
                }
                self.synthesis.set(b, &band(lo, hi, width, fs));
            }
            self.designed = (low, high, width);
        }
        if range || moved(shift, self.shift) {
            self.formant.build(&self.layout, shift);
            self.shift = shift;
        }
        if range || moved(spread, self.spread) {
            self.set_spread(spread);
        }
    }

    /// Bands panned alternately left and right by `spread` (0 to 1), and
    /// summed in alternating polarity — adjacent bands are near antiphase
    /// where they cross, and one polarity would notch the sum between them.
    fn set_spread(&mut self, spread: f64) {
        let n = self.layout.bands;
        let reference = OUTPUT_REFERENCE * (n as f32).sqrt();
        for b in 0..MAX_BANDS {
            if b >= n {
                (self.to_left[b], self.to_right[b]) = (0.0, 0.0);
                continue;
            }
            let side = if b % 2 == 0 { -1.0 } else { 1.0 };
            let (l, r) = pan_pair(side * spread);
            let polarity = side as f32;
            (self.to_left[b], self.to_right[b]) = (polarity * l * reference, polarity * r * reference);
        }
        self.spread = spread;
    }

    /// Every memory to rest: what idling and a crossfade's end leave, so a
    /// bank starts again from silence rather than from a stale tail.
    pub(super) fn reset(&mut self) {
        for bank in [&mut self.voice_i, &mut self.voice_q, &mut self.carrier_i, &mut self.carrier_q] {
            bank.reset();
        }
        self.even.reset();
        self.followers.reset();
        self.peak = [0.0; MAX_BANDS];
    }

    /// One sample of the voice's quadrature pair through the analysis, its
    /// levels followed: `gate` the voice gate's gain, `times` the follower's
    /// rise and fall, the hold steered by `hold` a `hold_step` a sample.
    #[inline]
    pub(super) fn analyse(&mut self, (vi, vq): (f32, f32), gate: f32, times: (f32, f32), (hold, hold_step): (bool, f32)) {
        let lanes = self.analysis.lanes();
        Bank::run_pair(&self.analysis, (&mut self.voice_i, &mut self.voice_q), (vi, vq), (&mut self.ai, &mut self.aq));
        self.followers.run(&self.ai, &self.aq, gate, times, lanes);
        self.followers.steer_hold(hold, hold_step);
    }

    /// One sample of the carrier's quadrature pair through the synthesis,
    /// shaped by the levels [`BandSet::analyse`] left: the left and right
    /// output.
    #[inline]
    pub(super) fn synthesise(&mut self, (ci, cq): (f32, f32)) -> (f32, f32) {
        let (bands, lanes) = (self.layout.bands, self.synthesis.lanes());
        self.followers.levels(&mut self.heard, lanes);
        self.formant.apply(&self.heard, &mut self.applied, bands, lanes);
        Bank::run_pair(&self.synthesis, (&mut self.carrier_i, &mut self.carrier_q), (ci, cq), (&mut self.ci, &mut self.cq));
        self.even.follow(&self.ci, &self.cq, lanes);
        let gains = self.even.gains();
        let (mut left, mut right) = (0.0f32, 0.0f32);
        let lanes = self.applied[..lanes].iter().zip(gains).zip(&self.ci).zip(self.to_left.iter().zip(&self.to_right));
        for ((((&applied, &gain), &carrier), (&to_left, &to_right)), peak) in lanes.zip(self.peak.iter_mut()) {
            let y = applied * gain * carrier;
            left += y * to_left;
            right += y * to_right;
            *peak = peak.max(applied);
        }
        (left, right)
    }

    /// Work out `even`'s gains (0 to 1) for the next `steps` samples.
    pub(super) fn plan_even(&mut self, even: f32, steps: usize) {
        self.even.plan(even, self.layout.bands, steps);
    }

    /// Whether the levels, followed and held, are all below `floor`.
    pub(super) fn quiet(&self, floor: f32) -> bool {
        self.followers.below(floor)
    }

    pub(super) fn holding(&self) -> (bool, bool) {
        self.followers.holding()
    }

    /// The loudest levels since the last read, then forget them.
    pub(super) fn take_peaks(&mut self, out: &mut [f32; MAX_BANDS]) {
        *out = self.peak;
        self.peak = [0.0; MAX_BANDS];
    }

    /// Zero whatever has decayed below `floor`, once a control step.
    pub(super) fn flush_below(&mut self, floor: f32) {
        for bank in [&mut self.voice_i, &mut self.voice_q, &mut self.carrier_i, &mut self.carrier_q] {
            bank.flush_below(floor);
        }
        self.followers.flush_below(floor);
        self.even.flush_below(floor);
    }

    /// Whether the synthesis side is exactly at rest.
    #[cfg(test)]
    pub(super) fn synthesis_silent(&self) -> bool {
        self.carrier_i.is_silent() && self.carrier_q.is_silent()
    }
}
