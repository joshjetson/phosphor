//! Vintage Sampler 1: the converter path of a late-80s twelve-bit sampler,
//! as an insert.
//!
//! # What it is
//!
//! A sampler of that era was a sound in its own right before a note was
//! played, because of the path every sound took in and out: an anti-alias
//! filter, a clock at 2.5 times the bandwidth, a twelve-bit word with no
//! dither, a staircase out of the converter and a reconstruction filter
//! after it. This is that path, and only that path — the grain, the buzz on
//! a quiet tail, the dark top, and real aliasing of anything above half the
//! clock.
//!
//! ```text
//! in ─ input ─ low cut ─ ↑2 ─ clip ─ +hiss ─ 6-pole ─ clock ─ 12-bit ─ hold ─ 6-pole ─ filter
//!      gain   17 Hz          (full   (when   at bw    2.5×   word     (BLEP)  at bw    knob
//!             12 dB/oct       scale)  on)                                              6-pole
//!   ─ brilliance ─ ↓2 ─ output ─ mono ─ mix
//!     (shelf)           gain
//! ```
//!
//! # What it is not
//!
//! The study this was built from measured a commercial plugin of the same
//! machine and found three faults, and this build is shaped around not
//! having them:
//!
//! * **Stray tones in tune with nothing.** The plugin holds each word on the
//!   host's grid, which moves every edge of the staircase by up to a sample.
//!   Here the clock is a phase accumulator and both the sampling and the
//!   hold happen at the exact fractional instant it ticks — see
//!   [`crate::sample_clock`]. A tone's non-harmonic content measures below −60 dBc at
//!   every bandwidth, at 48 and at 192 kHz, against the plugin's −30 dBc.
//! * **A sound that changes with the host rate.** Everything runs at twice
//!   the host's rate with every corner pre-warped, so the response is the
//!   same at 44.1, 48, 96 and 192 kHz — within 3% at the very top of the
//!   widest bandwidth, where the plugin's moved by 6% between 48 and 96.
//! * **Clicks and zipper when a knob moves.** Every control glides, per
//!   sample, and the filters are the topology-preserving kind, whose corner
//!   can move every sample without a click.
//!
//! And one thing the plugin does that the hardware never did: cut a fading
//! tail to dead digital silence below the twelve-bit floor. The hardware's
//! analog input stage had a little hiss ahead of the converter, which is
//! what made its tails fade into noise; `hiss` puts it back, at −80 dBFS by
//! default. It rests a second after the input falls silent, so an idle
//! track is silent and an export ends.
//!
//! # The numbers it was fitted to
//!
//! The low cut, the filter knob's curve and the brilliance shelf are fitted
//! to measurements of the plugin; the bandwidth's corners follow from the
//! two 6-pole filters and the hold's own sin(x)/x droop, which the plugin's
//! host-grid hold partly hides. The tests hold both to the measurements.

//!
//! # The dry side of `mix`
//!
//! A bare dry against the wet combs: the wet is late by the oversampler,
//! the converter's kernels, half a clock period of hold and the two 6-pole
//! filters' phase, and at the factory setting a half mix notched 12 dB at
//! 3 kHz. So the dry is given the same timing and none of the sound — the
//! same oversampler, an all-pass made from the 6-pole's own sections (whose
//! phase is exactly that of two of them), and a delay read between samples
//! for the kernels and the hold — all gliding with the bandwidth as the wet
//! does. A half mix is then flat to within the wet's own droop.
//!
//! The filter knob's 6-pole is left out on purpose. A single low-pass has
//! no all-pass with its phase — only a pair does — and matching it would
//! mean changing the knob's measured shape. Turned down, it dips a half mix
//! around its corner the way any blend with a steep low-pass does, which is
//! the knob being a tone control rather than a fault in the timing.

#[cfg(test)]
mod latency;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use crate::filter::{Svf, SvfCoeffs};
use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::held_bypass::HeldBypass;
use crate::level::{db_to_gain, finite_or_silent};
use crate::noise::white_noise;
use crate::oversample::Oversampler;

use super::eq::HighShelf;
use super::tape::NaturalParam;
use crate::clock_kernel::{Kernel, KERNEL, REACH};
use crate::sample_clock::{Converter, Line};

/// The machine stores twelve bits: a word of 2¹¹ levels either side.
const WORD_STEPS: f64 = 2048.0;

/// Samples the sampler holds its sound back at every setting and rate,
/// which it declares so the mix keeps the other paths in time with it: the
/// house halfband's pair (2.4 samples where the band's energy is) and the
/// converter's two kernel reaches at twice the rate (6). The two 6-pole
/// filters' phase and the hold's half period come on top and move with
/// the bandwidth, as any low-pass's phase moves with its corner: that is
/// the tone, and the dry side of `mix` takes it too. Measured at three
/// rates and three bandwidths in `latency`.
pub const LATENCY: usize = 8;

// ---------------------------------------------------------------------------
// The controls
// ---------------------------------------------------------------------------

pub const PARAM_INPUT_DB: usize = 0;
pub const PARAM_BANDWIDTH_HZ: usize = 1;
pub const PARAM_FILTER: usize = 2;
pub const PARAM_BRILLIANCE: usize = 3;
pub const PARAM_HISS_DBFS: usize = 4;
pub const PARAM_MONO: usize = 5;
pub const PARAM_OUTPUT_DB: usize = 6;
pub const PARAM_MIX: usize = 7;

/// How many controls the sampler has.
pub const PARAM_COUNT: usize = 8;

/// The bottom of the hiss control, which is "off" rather than a level.
pub const HISS_OFF_DBFS: f32 = -90.0;

/// The table every other view of the parameters is generated from, in the
/// units a session stores: decibels, hertz, the machine's own 0–99 and
/// ±50, percent.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "input", unit: "dB", min: -24.0, max: 20.0, default: 0.0 },
    NaturalParam { name: "bw", unit: "Hz", min: 3_000.0, max: 19_200.0, default: 10_000.0 },
    NaturalParam { name: "filter", unit: "", min: 0.0, max: 99.0, default: 99.0 },
    NaturalParam { name: "brill", unit: "", min: -50.0, max: 50.0, default: 0.0 },
    NaturalParam { name: "hiss", unit: "dBFS", min: HISS_OFF_DBFS, max: -50.0, default: -80.0 },
    NaturalParam { name: "mono", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "output", unit: "dB", min: -24.0, max: 12.0, default: 0.0 },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
];

/// What control `index` is, or `None` past the end of the space.
#[must_use]
pub fn natural_param(index: usize) -> Option<NaturalParam> {
    PARAMS.get(index).copied()
}

/// The factory settings as a flat natural-unit vector.
#[must_use]
pub fn default_natural_params() -> [f32; PARAM_COUNT] {
    PARAMS.map(|p| p.default)
}

/// The sample clock a bandwidth runs at, in hertz: two and a half times it,
/// as the hardware's was.
#[must_use]
pub fn clock_hz(bandwidth_hz: f64) -> f64 {
    CLOCK_PER_BANDWIDTH * bandwidth_hz
}

/// Where the filter knob puts its 6-pole low-pass, in hertz.
///
/// Fitted to the plugin's measured −3 dB points, within 2.2% from 0 to 65:
/// a floor of 341 Hz the knob cannot go below, and above it an exponential
/// of an octave every 7.83 steps through 1096 Hz at 40, the two blended so
/// the knee is as soft as the measurements.
#[must_use]
pub fn filter_hz(knob: f64) -> f64 {
    let rising = FILTER_HZ_AT_40 * ((knob - 40.0) / FILTER_STEPS_PER_OCTAVE).exp2();
    (rising.powf(FILTER_KNEE) + FILTER_FLOOR_HZ.powf(FILTER_KNEE)).powf(1.0 / FILTER_KNEE)
}

/// Whether the filter knob is past the bandwidth far enough to do nothing
/// audible: its corner a quarter above it, where it takes less than 0.2 dB
/// off the top of the band.
#[must_use]
pub fn filter_is_open(knob: f64, bandwidth_hz: f64) -> bool {
    filter_hz(knob) >= 1.25 * bandwidth_hz
}

/// What the brilliance knob does to `hz`, in decibels.
///
/// A one-pole shelf whose middle sits at 20 kHz, so across the band it is a
/// tilt rising towards the top: ±50 reaches ±9.9 dB at 18 kHz and ±1.9 dB
/// at 5 kHz, which is what was measured. The analog curve the matched
/// design follows, for a readout that has no shelf to ask.
#[must_use]
pub fn brilliance_db(knob: f64, hz: f64) -> f64 {
    let g = db_to_gain(brilliance_gain_db(knob));
    let root = g.sqrt();
    let w = hz / BRILLIANCE_HZ;
    let num = 1.0 + (w * root).powi(2);
    let den = 1.0 + (w / root).powi(2);
    10.0 * (num / den).log10()
}

/// The hiss a control position asks for, in dBFS, or `None` at the bottom
/// of its travel, which is off.
#[must_use]
pub fn hiss_dbfs(value: f32) -> Option<f64> {
    (value > HISS_OFF_DBFS).then(|| f64::from(value))
}

/// The wet path's level at `hz`, in decibels, for a signal too small to
/// clip: the input and output gains, the low cut, the two 6-pole filters at
/// the bandwidth, the hold's sin(x)/x droop at the clock, the filter knob's
/// 6-pole and the brilliance shelf — the analog curves the matched design
/// follows, for a picture that has no processor to ask.
#[must_use]
pub fn response_db(params: &[f32], hz: f64) -> f64 {
    let at = |index: usize| f64::from(params.get(index).copied().unwrap_or(PARAMS[index].default));
    let bandwidth = at(PARAM_BANDWIDTH_HZ);
    let butterworth_6 = |corner: f64| -10.0 * (1.0 + (hz / corner).powi(12)).log10();
    let x = hz / LOW_CUT_HZ;
    let low_cut = 10.0 * (x.powi(4) / ((1.0 - x * x).powi(2) + (x / LOW_CUT_Q).powi(2))).max(1e-30).log10();
    let phase = std::f64::consts::PI * hz / clock_hz(bandwidth);
    let hold = if phase > 0.0 { 20.0 * (phase.sin() / phase).abs().max(1e-9).log10() } else { 0.0 };
    at(PARAM_INPUT_DB)
        + at(PARAM_OUTPUT_DB)
        + low_cut
        + 2.0 * butterworth_6(bandwidth)
        + hold
        + butterworth_6(filter_hz(at(PARAM_FILTER)))
        + brilliance_db(at(PARAM_BRILLIANCE), hz)
}

// ---------------------------------------------------------------------------
// The shape of the thing
// ---------------------------------------------------------------------------

/// The clock runs at this many times the bandwidth.
const CLOCK_PER_BANDWIDTH: f64 = 2.5;

/// The 6-pole Butterworth's three sections' Qs: `1/(2·sin θ)` at 15°, 45°
/// and 75°.
const BUTTERWORTH_6: [f64; 3] =
    [1.931_851_652_578_136_6, std::f64::consts::FRAC_1_SQRT_2, 0.517_638_090_205_041_5];

/// The low cut: the input's coupling capacitors, fitted to the measured
/// response at 10–100 Hz within 0.04 dB as one second-order section.
const LOW_CUT_HZ: f64 = 17.3;
const LOW_CUT_Q: f64 = 0.58;

/// The filter knob's curve. See [`filter_hz`].
const FILTER_FLOOR_HZ: f64 = 341.0;
const FILTER_HZ_AT_40: f64 = 1_096.0;
const FILTER_STEPS_PER_OCTAVE: f64 = 7.83;
const FILTER_KNEE: f64 = 2.66;

/// The brilliance shelf's middle, and the gain ±50 asks of it there. The
/// shelf's own plateau is far above the band; what is heard is its rising
/// side, fitted to the measured curve from 1 to 18 kHz.
const BRILLIANCE_HZ: f64 = 20_000.0;
const BRILLIANCE_DB_AT_50: f64 = 20.0;

/// The noise bandwidth of a 6-pole Butterworth, in units of its corner:
/// `(π/12)/sin(π/12)`. White hiss through the pre-filter carries this much
/// band, which is what lets the hiss knob read the level it makes.
const BUTTERWORTH_6_NOISE_BAND: f64 = 1.011_5;

/// How quiet the input has to be, and for how long, before the hiss rests,
/// and how long it takes to fade out and back.
const HISS_GATE_FLOOR: f64 = 1.0e-5;
const HISS_HOLD_SECONDS: f64 = 1.0;
const HISS_FADE_SECONDS: f64 = 0.25;

/// How long the mono switch takes to cross over.
const MONO_SECONDS: f64 = 0.020;

/// A corner can sit no closer to the doubled rate's Nyquist than this.
const CORNER_CEILING: f64 = 0.45;

/// Anything smaller than this is zero, and zero is faster.
const DENORMAL_FLOOR: f64 = 1.0e-30;
/// How many frames pass between flushes of the filters' memories.
const FLUSH_EVERY: u32 = 1024;


fn brilliance_gain_db(knob: f64) -> f64 {
    BRILLIANCE_DB_AT_50 * knob.clamp(-50.0, 50.0) / 50.0
}

// ---------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------

/// Three two-pole sections: one 6-pole Butterworth low-pass.
#[derive(Clone, Copy, Default)]
struct SixPole {
    sections: [Svf; 3],
}

impl SixPole {
    #[inline]
    fn tick(&mut self, x: f64, c: &[SvfCoeffs; 3]) -> f64 {
        let a = self.sections[0].tick_with(x, c[0]).0;
        let b = self.sections[1].tick_with(a, c[1]).0;
        self.sections[2].tick_with(b, c[2]).0
    }

    /// The all-pass the same coefficients make: the phase of two of these
    /// low-passes, at an even level.
    #[inline]
    fn pass(&mut self, x: f64, c: &[SvfCoeffs; 3]) -> f64 {
        let a = self.sections[0].allpass_with(x, c[0]);
        let b = self.sections[1].allpass_with(a, c[1]);
        self.sections[2].allpass_with(b, c[2])
    }

    fn flush(&mut self) {
        self.sections.iter_mut().for_each(|s| s.flush_below(DENORMAL_FLOOR));
    }

    fn is_silent(&self) -> bool {
        self.sections.iter().all(Svf::is_silent)
    }
}

/// A 6-pole's coefficients for a corner at a rate.
fn six_pole(hz: f64, rate: f64) -> [SvfCoeffs; 3] {
    let hz = hz.min(CORNER_CEILING * rate);
    BUTTERWORTH_6.map(|q| SvfCoeffs::new(hz, q, rate))
}

/// The input stage's clip at full scale, with the part it cuts off
/// antiderivative-antialiased.
///
/// Only the *excess* — what the clip removes — goes through the
/// antiderivative, so a signal below full scale passes untouched rather than
/// through the half-sample average a whole-signal antiderivative is, which
/// would take 1.8 dB off the top of the widest bandwidth at 48 kHz.
#[derive(Clone, Copy, Default)]
struct Clip {
    x1: f64,
    g1: f64,
}

impl Clip {
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let over = x.abs() - 1.0;
        let g = if over > 0.0 { 0.5 * over * over } else { 0.0 };
        let dx = x - self.x1;
        let excess = if g == 0.0 && self.g1 == 0.0 {
            0.0
        } else if dx.abs() > 1.0e-9 {
            (g - self.g1) / dx
        } else {
            let mid = 0.5 * (x + self.x1);
            mid - mid.clamp(-1.0, 1.0)
        };
        self.x1 = x;
        self.g1 = g;
        x - excess
    }

    fn is_silent(&self) -> bool {
        self.x1 == 0.0 && self.g1 == 0.0
    }
}

/// Everything per channel.
struct Channel {
    low_cut: Svf,
    os: Oversampler,
    clip: Clip,
    pre: SixPole,
    converter: Converter,
    post: SixPole,
    knob: SixPole,
    shelf: HighShelf,
    /// The hiss generator's counter, and the seed that keeps the two
    /// channels' hiss apart.
    noise: u64,
    seed: u64,
    /// The dry side of `mix`, given everything the wet path does to the
    /// timing and nothing it does to the sound: the same oversampler, an
    /// all-pass with the two 6-pole filters' phase, and a delay the length
    /// of the converter's kernels and its hold.
    dry_os: Oversampler,
    dry_pass: SixPole,
    dry_line: Line,
    /// The wet path's latest output, watched for a NaN or an infinity that
    /// would otherwise live on in the filters' memories for good.
    last: f64,
}

impl Channel {
    fn new(seed: u64) -> Self {
        Self {
            low_cut: Svf::new(),
            os: Oversampler::new(),
            clip: Clip::default(),
            pre: SixPole::default(),
            converter: Converter::new(),
            post: SixPole::default(),
            knob: SixPole::default(),
            shelf: HighShelf::new(),
            noise: 0,
            seed,
            dry_os: Oversampler::new(),
            dry_pass: SixPole::default(),
            dry_line: Line::new(),
            last: 0.0,
        }
    }

    fn clear(&mut self) {
        self.low_cut = Svf::new();
        self.os.clear();
        self.clip = Clip::default();
        self.pre = SixPole::default();
        self.converter.clear();
        self.post = SixPole::default();
        self.knob = SixPole::default();
        self.shelf.clear();
        self.noise = 0;
        self.dry_os.clear();
        self.dry_pass = SixPole::default();
        self.dry_line.clear();
        self.last = 0.0;
    }

    /// Whether every filter, converter and line in the channel is empty,
    /// wet and dry: silence in is silence out.
    fn is_silent(&self) -> bool {
        self.low_cut.is_silent()
            && self.os.is_silent()
            && self.clip.is_silent()
            && [&self.pre, &self.post, &self.knob, &self.dry_pass].iter().all(|s| s.is_silent())
            && self.converter.is_silent()
            && self.shelf.is_silent()
            && self.dry_os.is_silent()
            && self.dry_line.is_silent()
            && self.last == 0.0
    }

    fn flush(&mut self) {
        // A NaN or an infinity fed in (or made) would ring in every memory
        // from here on — the denormal floor cannot catch it, since no
        // comparison with a NaN is true — so the whole path starts again.
        if !self.last.is_finite() {
            self.clear();
            return;
        }
        self.low_cut.flush_below(DENORMAL_FLOOR);
        self.pre.flush();
        self.post.flush();
        self.knob.flush();
        self.dry_pass.flush();
        self.shelf.guard();
    }
}

/// The coefficients that follow the gliding controls, recomputed only on a
/// sample where the control moved.
#[derive(Clone, Copy)]
struct Design {
    bandwidth_hz: f64,
    filter_hz: f64,
    brilliance_db: f64,
    band: [SvfCoeffs; 3],
    knob: [SvfCoeffs; 3],
    /// The clock's advance per sample at the doubled rate, in periods.
    clock_step: f64,
    /// White hiss's scale at the doubled rate, per unit of the knob's level.
    hiss_scale: f64,
    hiss_level: f64,
}

// ---------------------------------------------------------------------------
// The sampler
// ---------------------------------------------------------------------------

/// A stereo pair of twelve-bit converters, dual mono.
pub struct VintageSampler {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    channel: [Channel; 2],
    low_cut: SvfCoeffs,
    design: Design,

    smooth_a: f64,
    mono_step: f64,
    hiss_fade_step: f64,
    hiss_hold: usize,
    hiss_quiet_for: usize,
    until_flush: u32,

    input: Smoother,
    /// The bandwidth and the filter's corner glide in octaves, so a sweep
    /// covers each octave in the same time.
    bandwidth: Smoother,
    filter: Smoother,
    brilliance: Smoother,
    hiss: Smoother,
    hiss_gate: Smoother,
    output: Smoother,
    mono: Smoother,
    mix: Smoother,
    /// The input held back by [`LATENCY`]: what a bypassed sampler plays.
    bypass: HeldBypass,
}

impl VintageSampler {
    /// Build one at a sample rate, with every table and buffer it will ever
    /// need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        // The converter's tables, built here the first time any sampler is
        // made, so the audio thread only ever reads them.
        LazyLock::force(&KERNEL);
        let mut sampler = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            channel: [Channel::new(0x9E37_79B9_7F4A_7C15), Channel::new(0xD1B5_4A32_D192_ED03)],
            low_cut: SvfCoeffs::new(LOW_CUT_HZ, LOW_CUT_Q, 48_000.0),
            design: Design {
                bandwidth_hz: f64::NAN,
                filter_hz: f64::NAN,
                brilliance_db: f64::NAN,
                band: six_pole(10_000.0, 96_000.0),
                knob: six_pole(20_000.0, 96_000.0),
                clock_step: 0.0,
                hiss_scale: 0.0,
                hiss_level: 0.0,
            },
            smooth_a: 1.0,
            mono_step: 1.0,
            hiss_fade_step: 1.0,
            hiss_hold: 0,
            hiss_quiet_for: 0,
            until_flush: FLUSH_EVERY,
            input: Smoother::default(),
            bandwidth: Smoother::default(),
            filter: Smoother::default(),
            brilliance: Smoother::default(),
            hiss: Smoother::default(),
            hiss_gate: Smoother::default(),
            output: Smoother::default(),
            mono: Smoother::default(),
            mix: Smoother::default(),
            bypass: HeldBypass::new(LATENCY),
        };
        sampler.build(sample_rate);
        sampler
    }

    /// Redesign for a new rate. Real-time safe — the mixer reaches it
    /// through `init` — since nothing here allocates: the tables are shared
    /// and every buffer is a fixed array.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        if sample_rate.is_finite() && sample_rate > 0.0 && (sample_rate - self.sample_rate).abs() >= 1.0 {
            self.build(sample_rate);
        }
    }

    fn build(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        self.sample_rate = fs;
        self.smooth_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.mono_step = 1.0 / (MONO_SECONDS * fs);
        self.hiss_fade_step = 1.0 / (HISS_FADE_SECONDS * fs);
        self.hiss_hold = (HISS_HOLD_SECONDS * fs) as usize;
        self.low_cut = SvfCoeffs::new(LOW_CUT_HZ, LOW_CUT_Q, fs);
        self.bypass.set_rate(fs);
        // Every cached design was made for the old rate. Redesign only
        // recomputes what moved, and a control that has not moved would
        // keep the old rate's corners and clock for good.
        self.design.bandwidth_hz = f64::NAN;
        self.design.filter_hz = f64::NAN;
        self.design.brilliance_db = f64::NAN;
        self.reset();
        self.snap();
    }

    /// Drop every tail: filters to rest, converters to silence, hiss asleep.
    pub fn reset(&mut self) {
        for channel in &mut self.channel {
            channel.clear();
        }
        self.hiss_quiet_for = self.hiss_hold;
        self.hiss_gate.snap(0.0);
        self.until_flush = FLUSH_EVERY;
        self.bypass.clear();
    }

    /// Bypassed, the sampler passes its input held back by [`LATENCY`],
    /// crossing over in the mixer's own fade, so the mix never moves.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.bypass.set_bypassed(bypassed);
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the sampler that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve();
        for s in [
            &mut self.input,
            &mut self.bandwidth,
            &mut self.filter,
            &mut self.brilliance,
            &mut self.hiss,
            &mut self.output,
            &mut self.mono,
            &mut self.mix,
        ] {
            s.snap(s.target);
        }
        self.bypass.snap();
        self.redesign();
    }

    /// One control, in its own unit. Real-time safe.
    pub fn set_param_natural(&mut self, index: usize, value: f32) {
        let Some(info) = natural_param(index) else { return };
        if value.is_finite() {
            self.params[index] = value.clamp(info.min, info.max);
        }
    }

    /// A control's current value, in its own unit.
    #[must_use]
    pub fn param_natural(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// The controls' targets, settled once a block.
    fn resolve(&mut self) {
        let p = self.params.map(f64::from);
        // The clock may run no faster than the doubled rate, so one sample
        // holds at most one tick. Never reached at 44.1 kHz and above.
        let widest = 0.4 * 2.0 * self.sample_rate;
        self.input.target = db_to_gain(p[PARAM_INPUT_DB]);
        self.bandwidth.target = p[PARAM_BANDWIDTH_HZ].min(widest).log2();
        self.filter.target = filter_hz(p[PARAM_FILTER]).log2();
        self.brilliance.target = brilliance_gain_db(p[PARAM_BRILLIANCE]);
        self.hiss.target = hiss_dbfs(self.params[PARAM_HISS_DBFS]).map_or(0.0, db_to_gain);
        self.output.target = db_to_gain(p[PARAM_OUTPUT_DB]);
        self.mono.target = if p[PARAM_MONO] >= 0.5 { 1.0 } else { 0.0 };
        self.mix.target = p[PARAM_MIX] / 100.0;
    }

    /// Recompute whatever follows a control that moved this sample. Every
    /// branch is a comparison when nothing has moved.
    #[inline]
    fn redesign(&mut self) {
        let rate = 2.0 * self.sample_rate;
        let d = &mut self.design;
        let bandwidth = self.bandwidth.value.exp2();
        if bandwidth != d.bandwidth_hz {
            d.bandwidth_hz = bandwidth;
            d.band = six_pole(bandwidth, rate);
            d.clock_step = (clock_hz(bandwidth) / rate).min(1.0);
            d.hiss_scale =
                3f64.sqrt() * (rate / (2.0 * BUTTERWORTH_6_NOISE_BAND * bandwidth)).sqrt();
        }
        let filter = self.filter.value.exp2();
        if filter != d.filter_hz {
            d.filter_hz = filter;
            d.knob = six_pole(filter, rate);
        }
        let brilliance = self.brilliance.value;
        if brilliance != d.brilliance_db {
            d.brilliance_db = brilliance;
            // At the doubled rate, where a corner at 20 kHz is far enough
            // under Nyquist for the matched design to land on the analog
            // curve at every host rate.
            for channel in &mut self.channel {
                channel.shelf.design(BRILLIANCE_HZ, brilliance, rate);
            }
        }
        d.hiss_level = self.hiss.value * self.hiss_gate.value * d.hiss_scale;
    }

    /// Rewrite one block in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.resolve();
        let frames = left.len().min(right.len());
        for i in 0..frames {
            // A bad sample is silence at the door: a NaN in the converter's
            // filters would stay there for good.
            let input = [finite_or_silent(left[i]), finite_or_silent(right[i])];
            let (l, r) = self.process_sample(input[0], input[1]);
            let [l, r] = self.bypass.tick(input, [f64::from(l), f64::from(r)]);
            left[i] = l as f32;
            right[i] = r as f32;
        }
    }

    /// One frame.
    ///
    /// At `mix == 0` the converters still run — so that bringing the mix up
    /// joins a path already in motion rather than one starting cold — and
    /// what comes out is the dry side alone: the input at its own level,
    /// timed like the wet — delayed and phase-shifted, so no longer the
    /// input bit for bit.
    #[inline]
    pub fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        let (input, output, mono, mix) = self.controls(left, right);

        // Mono is the left machine fed the sum, and the right one crossfaded
        // onto it: one converter, one hiss, heard on both sides.
        let (l, r) = (f64::from(left), f64::from(right));
        let mid = 0.5 * (l + r);
        let wet_l = self.run(0, (mid - l).mul_add(mono, l) * input) * output;
        let wet_r = self.run(1, r * input) * output;
        let wet_r = (wet_l - wet_r).mul_add(mono, wet_r);

        // The dry side takes the wet path's timing at every mix, zero
        // included, so a partial mix lines up instead of combing and
        // bringing the mix up from zero does not jump.
        let left = self.run_dry(0, left);
        let right = self.run_dry(1, right);
        if mix == 0.0 {
            return (left, right);
        }
        let dry = 1.0 - mix as f32;
        ((wet_l as f32).mul_add(mix as f32, left * dry), (wet_r as f32).mul_add(mix as f32, right * dry))
    }

    /// One frame of everything that moves whether or not anything is heard
    /// — the flush count, every glide, the hiss's gate and the designs that
    /// follow them — for a frame of `left` and `right`: the input, output,
    /// mono and mix gains it plays at.
    #[inline]
    fn controls(&mut self, left: f32, right: f32) -> (f64, f64, f64, f64) {
        // Flushed on a count of samples rather than at the end of a block,
        // so a render cut into different blocks is the same render, bit for
        // bit, even on a tail fading into nothing.
        self.until_flush = self.until_flush.wrapping_sub(1);
        if self.until_flush == 0 {
            self.until_flush = FLUSH_EVERY;
            for channel in &mut self.channel {
                channel.flush();
            }
        }
        let a = self.smooth_a;
        let input = self.input.advance(a);
        for s in [&mut self.bandwidth, &mut self.filter, &mut self.brilliance] {
            glide(s, a);
        }
        self.hiss.advance(a);
        self.gate_hiss(left, right, input);
        self.redesign();
        let output = self.output.advance(a);
        let mono = self.mono.advance_linear(self.mono_step);
        let mix = self.mix.advance(a);
        (input, output, mono, mix)
    }

    /// Whether a block of silence would put out zeros and change nothing
    /// but what [`Self::rest`] moves: no hiss to come — its gate shut for
    /// good, or the knob off and its glide at nothing — and every filter,
    /// converter and line empty, the bypass's held input too. The clocks
    /// and the glides may still be moving.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        let hiss_asleep = self.hiss_gate.value == 0.0 && self.hiss_quiet_for >= self.hiss_hold;
        let hiss_off = self.hiss.value == 0.0 && hiss_dbfs(self.params[PARAM_HISS_DBFS]).is_none();
        (hiss_asleep || hiss_off) && self.bypass.is_silent() && self.channel.iter().all(Channel::is_silent)
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::at_rest`] says so: the block's targets read, and frame by
    /// frame every glide, the hiss's gate and both converters' clocks moved
    /// exactly as the frames would have moved them, and the bypass's switch.
    pub fn rest(&mut self, frames: usize) {
        self.resolve();
        for _ in 0..frames {
            self.controls(0.0, 0.0);
            let step = self.design.clock_step;
            for channel in &mut self.channel {
                // Twice: the converter runs at twice the rate.
                channel.converter.idle(step);
                channel.converter.idle(step);
            }
        }
        self.bypass.idle(frames);
    }

    /// The hiss rests a second after both inputs fall silent and wakes with
    /// the first sample that is not, fading either way.
    #[inline]
    fn gate_hiss(&mut self, left: f32, right: f32, input: f64) {
        let level = f64::from(left.abs().max(right.abs())) * input;
        if level > HISS_GATE_FLOOR {
            self.hiss_quiet_for = 0;
        } else if self.hiss_quiet_for < self.hiss_hold {
            self.hiss_quiet_for += 1;
        }
        self.hiss_gate.target = if self.hiss_quiet_for < self.hiss_hold { 1.0 } else { 0.0 };
        self.hiss_gate.advance_linear(self.hiss_fade_step);
    }

    /// One channel, end to end.
    #[inline]
    fn run(&mut self, index: usize, x: f64) -> f64 {
        let d = self.design;
        let kernel: &Kernel = &KERNEL;
        let low_cut = self.low_cut;
        let channel = &mut self.channel[index];

        let x = channel.low_cut.tick_with(x, low_cut).2;
        let (first, second) = channel.os.upsample(x);
        let mut out = [0.0; 2];
        for (slot, u) in out.iter_mut().zip([first, second]) {
            let mut v = channel.clip.tick(u);
            if d.hiss_level > 0.0 {
                channel.noise = channel.noise.wrapping_add(1);
                v += white_noise(channel.noise ^ channel.seed) * d.hiss_level;
            }
            let held = channel.converter.tick(channel.pre.tick(v, &d.band), d.clock_step, Some(WORD_STEPS), kernel);
            *slot = channel.shelf.tick(channel.knob.tick(channel.post.tick(held, &d.band), &d.knob));
        }
        channel.last = channel.os.downsample(out[0], out[1]);
        channel.last
    }

    /// One channel's dry, timed like its wet: up through the same
    /// oversampler, through the all-pass that has the anti-alias and
    /// reconstruction filters' phase, held back by the converter's two
    /// kernel reaches and half a clock period — the hold's own delay — and
    /// down again. Every part of it glides with the bandwidth exactly as the
    /// wet path's does.
    #[inline]
    fn run_dry(&mut self, index: usize, x: f32) -> f32 {
        let d = self.design;
        let kernel: &Kernel = &KERNEL;
        let channel = &mut self.channel[index];
        let delay = (2 * REACH) as f64 + 0.5 / d.clock_step;
        let (first, second) = channel.dry_os.upsample(f64::from(x));
        let mut out = [0.0; 2];
        for (slot, u) in out.iter_mut().zip([first, second]) {
            *slot = channel.dry_line.tick(channel.dry_pass.pass(u, &d.band), delay, kernel);
        }
        channel.dry_os.downsample(out[0], out[1]) as f32
    }
}

/// Advance a glide and land it exactly once it is within a hair, so the
/// designs that follow it stop being recomputed.
#[inline]
fn glide(s: &mut Smoother, a: f64) {
    let v = s.advance(a);
    if (s.target - v).abs() < 1.0e-9 {
        s.value = s.target;
    }
}
