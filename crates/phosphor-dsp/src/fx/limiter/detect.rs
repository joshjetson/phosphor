//! The detector: how high the waveform reaches between two samples.
//!
//! Measured, a true-peak limiter's overshoot is almost all detector error —
//! the gain it applies adds hundredths of a decibel at most — so this is
//! where the care goes. Two filters read the same history:
//!
//! * **The house meter's own** (BS.1770's 12 × 4, `meter::true_peak`), so
//!   the limiter can never let the meter on the master panel and the export
//!   card read over the line. It under-reads bright material by up to
//!   4 dB, so it cannot be the only one.
//! * **A long one**: 128 × 4 taps under a Kaiser window, flat to within a
//!   whisker of Nyquist. Its four phases still sit up to an eighth of a
//!   sample from a crest, so the largest of the interval's six points is
//!   refined by a parabola through it and its neighbours (EBU Tech 3341's
//!   worst case goes from 0.2 dB under to 0.005), and wherever that crest
//!   comes near the line, the same filter cut 32 ways is read at three
//!   points around it, a 32nd of a sample apart, for a parabola that is
//!   exact to a ten-thousandth of a decibel.
//!
//! Both describe the interval that starts [`DETECT_DELAY`] samples back:
//! the long filter's phases sit 63⅞ samples behind the newest, and the
//! meter's are read 58 samples into the same history, where theirs sit too.
//!
//! # What it costs, and what it skips
//!
//! **The idle gate** makes a quiet track nearly free. No phase can come out
//! louder than its taps' summed magnitudes times the loudest sample it
//! reads, so while that bound is under the ceiling the interval provably
//! asks for nothing, and no multiply is done. The answer is the same either
//! way — the limiter's tests run it with the gate held off and compare to
//! the bit — so a render and a playback agree whether the gate opened or not.
//! A mono signal in both channels is read once, and of two different
//! channels the one that cannot reach the other is never looked at finely;
//! the long filter's mirror-image phases share their multiplies.

use crate::meter::interpolate::{dot, kaiser, largest_gain, phases, History};
use crate::meter::true_peak::{meter_phases, PHASES, TAPS as METER_TAPS};

use super::params::DETECT_DELAY;
use crate::min_deque::MinDeque;

/// The long filter's taps a phase.
const LONG: usize = 128;
/// Its Kaiser window's shape: stopband about 90 dB down.
const BETA: f64 = 9.0;
/// The meter's twelve taps, padded to sixteen.
const METER_PADDED: usize = 16;
/// Where in the history the meter's filter is read, so its phases land on
/// the long filter's interval.
const METER_AT: usize = DETECT_DELAY - METER_TAPS / 2;
/// How far a refined crest may rise over the point it was refined from. A
/// crest is never more than an eighth of a sample from one of the six
/// points, and a wave band-limited to Nyquist cannot fall further than
/// cos(π/8) in that distance; the cap also bounds what the idle gate must
/// allow for.
const FIT_CAP: f32 = 1.082_392_2;
/// Room for rounding between the gate's bound and the filters' sums.
const GATE_MARGIN: f32 = 1.000_01;
/// Points a sample the fine table reads: the same long filter, cut into 32
/// phases.
const FINE: usize = 32;
/// How near the line a crest must come for the fine look: well inside
/// what the coarse estimate can be wrong by, so no crest that matters is
/// left to it.
const NEAR: f32 = 0.97;

/// Half the long filter: its phases come in mirror-image pairs, phase `k`
/// being phase `3 − k` backwards, so each pair is read with half the
/// multiplies — the window folded on itself, summed for the part the two
/// share and differenced for the part where they differ.
const HALF: usize = LONG / 2;

/// One mirrored pair of the long filter's phases, folded: the half-sum
/// and the half-difference of a phase and its mirror, tap by tap.
type Folded = ([f32; HALF], [f32; HALF]);

/// The long filter's phases as mirrored pairs (0 with 3, 1 with 2).
fn fold(long: &[[f32; LONG]; PHASES]) -> [Folded; PHASES / 2] {
    std::array::from_fn(|k| {
        let phase = &long[k];
        let even = std::array::from_fn(|j| (phase[j] + phase[LONG - 1 - j]) / 2.0);
        let odd = std::array::from_fn(|j| (phase[j] - phase[LONG - 1 - j]) / 2.0);
        (even, odd)
    })
}

pub(super) struct Detector {
    folded: Box<[Folded; PHASES / 2]>,
    fine: Box<[[f32; LONG]; FINE]>,
    /// The meter's phases, each padded with zeros to a whole vector's
    /// worth of taps so its dot product runs on the vector path.
    meter: [[f32; METER_PADDED]; PHASES],
    history: [History<LONG>; 2],
    /// The loudest sample in the history, as a window minimum of its
    /// negative.
    loudest: MinDeque,
    clock: u64,
    /// Frames running in which the two channels have been the same sample:
    /// a whole history of them is a mono signal, read once.
    twins: usize,
    /// The most any phase can make of a sample, times [`FIT_CAP`] for the
    /// long one.
    gate_gain: f32,
    /// Off in the tests that prove the gate changes nothing.
    gate: bool,
}

impl Detector {
    pub(super) fn new() -> Self {
        let long = phases::<LONG, PHASES>(kaiser(BETA));
        let unpadded = meter_phases();
        let gate_gain = (largest_gain(&long) * FIT_CAP).max(largest_gain(&unpadded)) * GATE_MARGIN;
        let meter = unpadded.map(|p| std::array::from_fn(|j| p.get(j).copied().unwrap_or(0.0)));
        let fine = Box::new(phases::<LONG, FINE>(kaiser(BETA)));
        Self {
            folded: Box::new(fold(&long)),
            fine,
            meter,
            history: [History::new(), History::new()],
            loudest: MinDeque::new(LONG),
            clock: 0,
            twins: LONG,
            gate_gain,
            gate: true,
        }
    }

    pub(super) fn clear(&mut self) {
        self.history.iter_mut().for_each(History::clear);
        self.loudest.clear();
        self.clock = 0;
        // Two empty histories are the same history.
        self.twins = LONG;
    }

    #[cfg(test)]
    pub(super) fn hold_gate_off(&mut self) {
        self.gate = false;
    }

    /// One frame in; out, the highest the waveform reaches over the
    /// interval [`DETECT_DELAY`] samples back, in either channel — or zero
    /// when the gate proves it under `ceiling`.
    #[inline]
    pub(super) fn push(&mut self, left: f32, right: f32, ceiling: f32) -> f32 {
        self.history[0].push(left);
        self.history[1].push(right);
        self.twins = if left.to_bits() == right.to_bits() { self.twins.saturating_add(1) } else { 0 };
        self.clock += 1;
        let oldest = self.clock.saturating_sub(LONG as u64 - 1);
        self.loudest.push(self.clock, -left.abs().max(right.abs()), oldest);
        if self.gate && -self.loudest.min() * self.gate_gain < ceiling {
            return 0.0;
        }
        // A mono signal in both channels is read once.
        if self.twins >= LONG {
            return self.finish(&self.coarse(0), ceiling);
        }
        // The channel that reaches higher first; the other is only looked at
        // more finely if its coarse reading could still beat it.
        let (a, b) = (self.coarse(0), self.coarse(1));
        let (first, second) = if a.upper() >= b.upper() { (a, b) } else { (b, a) };
        let high = self.finish(&first, ceiling);
        if second.upper() / NEAR > high { high.max(self.finish(&second, ceiling)) } else { high }
    }

    /// One channel's reading at the long filter's quarter points and the
    /// meter's, and the coarse crest between them.
    #[inline]
    fn coarse(&self, channel: usize) -> Coarse {
        let window = self.history[channel].window();
        // The six points across the interval, a sample's eighths apart at
        // the ends and quarters inside, with the long filter's phases.
        const X: [f32; 6] = [0.0, 0.125, 0.375, 0.625, 0.875, 1.0];
        let mut y = [window[DETECT_DELAY], 0.0, 0.0, 0.0, 0.0, window[DETECT_DELAY - 1]];
        // The window folded on itself, for the mirrored pairs of phases.
        let (mut sum, mut difference) = ([0.0f32; HALF], [0.0f32; HALF]);
        for j in 0..HALF {
            sum[j] = window[j] + window[LONG - 1 - j];
            difference[j] = window[j] - window[LONG - 1 - j];
        }
        for (pair, (even, odd)) in self.folded.iter().enumerate() {
            let (s, d) = (dot(even, &sum), dot(odd, &difference));
            y[pair + 1] = s + d;
            y[PHASES - pair] = s - d;
        }
        let meter = self.meter.iter().map(|p| dot(p, &window[METER_AT..METER_AT + METER_PADDED]).abs()).fold(0.0f32, f32::max);
        let top = (0..6).max_by(|&i, &j| y[i].abs().total_cmp(&y[j].abs())).unwrap_or(0);
        let point = y[top].abs();
        let fitted = if (1..5).contains(&top) { crest(&X[top - 1..=top + 1], &y[top - 1..=top + 1]) } else { None };
        let (estimate, at) = fitted.unwrap_or((point, X[top]));
        Coarse { channel, point, estimate: estimate.min(point * FIT_CAP), at, meter }
    }

    /// A channel's reach: near the line, from a second, finer look where
    /// the crest is; elsewhere the coarse crest is close enough.
    #[inline]
    fn finish(&self, coarse: &Coarse, ceiling: f32) -> f32 {
        let crest_top = if coarse.upper() > ceiling * NEAR {
            self.fine_crest(self.history[coarse.channel].window(), coarse.at).min(coarse.point * FIT_CAP)
        } else {
            coarse.estimate
        };
        coarse.point.max(crest_top).max(coarse.meter)
    }

    /// The crest near `at` (a fraction of the interval), read from the fine
    /// table: three points a 32nd of a sample apart around it, and the
    /// parabola through them — at that spacing a parabola is exact to a few
    /// millionths of a decibel for anything under Nyquist.
    #[inline]
    fn fine_crest(&self, window: &[f32], at: f32) -> f32 {
        let centre = ((at * FINE as f32 - 0.5).round() as usize).clamp(1, FINE - 2);
        let mut x = [0.0f32; 3];
        let mut y = [0.0f32; 3];
        for (i, k) in (centre - 1..=centre + 1).enumerate() {
            x[i] = (k as f32 + 0.5) / FINE as f32;
            y[i] = dot(&self.fine[k], window);
        }
        let point = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        crest(&x, &y).map_or(point, |(top, _)| top.max(point))
    }
}

/// One channel's coarse reading of the interval.
struct Coarse {
    channel: usize,
    /// The loudest of the six points.
    point: f32,
    /// The crest the parabola through it and its neighbours finds, capped,
    /// and where in the interval it lies.
    estimate: f32,
    at: f32,
    /// The meter's own filter's loudest phase.
    meter: f32,
}

impl Coarse {
    /// The most this reading can stand for before the fine look.
    fn upper(&self) -> f32 {
        self.point.max(self.estimate).max(self.meter)
    }
}

/// The top of the parabola through three points and where it is, when it
/// is a crest that lies between the outer two. Worked on the points'
/// magnitudes on the side of the middle one's sign.
fn crest(x: &[f32], y: &[f32]) -> Option<(f32, f32)> {
    let sign = y[1].signum();
    let (x0, x1, x2) = (f64::from(x[0]), f64::from(x[1]), f64::from(x[2]));
    let (y0, y1, y2) = (f64::from(y[0] * sign), f64::from(y[1] * sign), f64::from(y[2] * sign));
    let d = (x0 - x1) * (x0 - x2) * (x1 - x2);
    let a = (x2 * (y1 - y0) + x1 * (y0 - y2) + x0 * (y2 - y1)) / d;
    let b = (x2 * x2 * (y0 - y1) + x1 * x1 * (y2 - y0) + x0 * x0 * (y1 - y2)) / d;
    if a >= 0.0 {
        return None;
    }
    let vertex = -b / (2.0 * a);
    if !(x0..=x2).contains(&vertex) {
        return None;
    }
    let c = y0 - a * x0 * x0 - b * x0;
    Some(((c - b * b / (4.0 * a)) as f32, vertex as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parabola finds the top of a parabola exactly, wherever it sits.
    #[test]
    fn the_crest_of_a_parabola_is_its_top() {
        let f = |x: f32| 1.0 - 4.0 * (x - 0.3) * (x - 0.3);
        let x = [0.125, 0.375, 0.625];
        let y = x.map(f);
        let (top, at) = crest(&x, &y).expect("a crest");
        assert!((top - 1.0).abs() < 1e-6 && (at - 0.3).abs() < 1e-6);
        let neg = y.map(|v| -v);
        assert!((crest(&x, &neg).expect("a crest").0 - 1.0).abs() < 1e-6, "a trough is a crest of the magnitude");
        assert_eq!(crest(&x, &[0.1, 0.2, 0.3]), None, "a slope has no crest between its points");
    }

    /// The cap is one over the cosine of an eighth of a turn's half.
    #[test]
    fn the_fit_cap_is_an_eighth_of_a_sample() {
        let exact = 1.0 / (std::f64::consts::PI / 8.0).cos();
        assert!((f64::from(FIT_CAP) - exact).abs() < 1e-6);
        assert_eq!(METER_AT + 6, DETECT_DELAY);
    }
}
