//! The two lines together: how they are fed, how they are heard, and the
//! feedback that joins the two.
//!
//! ```text
//! L ─ input ─┬─ + fb · sing(side A) ─ line A ─ phase A ─┐            ┌─ expand ─ wet L
//!            │                                            ├─ balance ─ pan ─┤
//! R ─ input ─┴─ + fb · sing(side B) ─ line B ─ phase B ─┘            └─ expand ─ wet R
//! ```
//!
//! Each line is fed back from the side it is panned to, so the one spread
//! control covers both of the hardware's: at spread 0 both lines sit in the
//! middle and each is fed back the mix of the two, the mono unit's topology
//! exactly; at 100 each is hard to its own side and fed back its own
//! output, the stereo unit's. The phase switches sit before the feedback is
//! taken, so they set the loop's polarity — positive or negative flanging.
//!
//! # Why the feedback cannot run away
//!
//! What is fed back passes a soft ceiling first ([`SING_CEILING`]), so what
//! the feedback adds to a line's input is bounded whatever the setting:
//! `|input| ≤ |in| · gain + 1.05 · SING_CEILING`. Everything after it is
//! bounded in turn — the compressor's output by the stages' ceiling, the
//! filters by their gain, the expander by its detector — so the loop's
//! signal is bounded for any input and any knob, and 105% feedback settles
//! into a steady song about 6 dB under full scale rather than a climb. The
//! ceiling's knee sits where an ordinary repeat never reaches, so below the
//! song it is a wire. Every gain inside the loop moves linearly and stays
//! within ±1: the phase switches ramp through zero, a route change fades the
//! wet out and back, and nothing ever lifts the loop's gain mid-change.
//!
//! # Why a route change waits a whole transit
//!
//! A new route feeds the lines a different signal at once, and the join is
//! a step that comes out of the lines one delay later. So the wet fades
//! out, the route changes, and the wet stays silent until the longest
//! transit of the new route has passed and the compressors have settled on
//! what is now coming in — then fades back in, with the step long gone.

use crate::dc_block::DcBlock;
use crate::glide::Smoother;

use super::compander::Expander;
use super::filters::DENORMAL_FLOOR;
use super::line::{knee, Line, Voicing};
use super::params::Route;

/// The fed-back signal's soft ceiling: where its swing starts to give out,
/// and the most it can be — what sets a singing loop's level.
const SING_KNEE: f64 = 0.35;
const SING_CEILING: f64 = 0.5;

/// How long a phase switch takes to cross, and a route change to fade out
/// and back.
pub(super) const PHASE_SECONDS: f64 = 0.020;
pub(super) const ROUTE_SECONDS: f64 = 0.010;
/// How long, past the new route's longest transit, the wet stays silent
/// after a route change: four of the compressor's settling times.
const ROUTE_SETTLE_SECONDS: f64 = 0.020;

/// Below this everything is silence: −130 dBFS on the lines' inputs, and a
/// looser −100 dBFS on what is heard, under which the last of a tail can be
/// let go without anyone hearing it stop.
const QUIET_IN: f64 = 3.162_277_660_168_379e-7;
const QUIET_OUT: f64 = 1.0e-5;
/// How long the lines must be quiet, past the longest transit, before they
/// rest.
const REST_SECONDS: f64 = 0.050;

/// The controls the two lines read, settled for this sample.
#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub(super) input: f64,
    /// The loop's gain, 0 to 1.05.
    pub(super) feedback: f64,
    /// A against B, −1 (A alone) to 1 (B alone).
    pub(super) balance: f64,
    pub(super) spread: f64,
    /// Each line's delay, in samples.
    pub(super) delay: [f64; 2],
}

/// The two lines and everything after them.
pub(super) struct Pair {
    lines: [Line; 2],
    expanders: [Expander; 2],
    /// Each side's output coupling capacitor. The expander multiplies the
    /// signal by its own level, and on a chord whose notes carry harmonics
    /// some of those products land exactly on DC; the hardware's output
    /// stage was capacitor-coupled and took them off, and so does this.
    coupling: [DcBlock; 2],
    /// What each side heard last sample: the feedback's source.
    wet: [f64; 2],
    /// Each phase switch's gain, +1 to −1.
    pub(super) phase: [Smoother; 2],
    phase_step: f64,
    route: Route,
    pending: Route,
    route_gain: Smoother,
    route_step: f64,
    /// Samples the wet has still to stay silent after a route change.
    route_hold: f64,
    route_settle: f64,
    rest_after: f64,
    quiet_for: f64,
    /// Whether the lines are resting: everything at zero, nothing computed,
    /// until something comes in.
    resting: bool,
}

impl Pair {
    pub(super) fn new(stages: usize, rate: f64) -> Self {
        let mut pair = Self {
            lines: [Line::new(stages, rate, 0x2545_F491), Line::new(stages, rate, 0x9E37_79B9)],
            expanders: [Expander::default(); 2],
            coupling: [DcBlock::new(); 2],
            wet: [0.0; 2],
            phase: [Smoother::default(); 2],
            phase_step: 0.0,
            route: Route::Parallel,
            pending: Route::Parallel,
            route_gain: Smoother::default(),
            route_step: 0.0,
            route_hold: 0.0,
            route_settle: 0.0,
            rest_after: 0.0,
            quiet_for: 0.0,
            resting: true,
        };
        pair.set_rate(rate);
        pair
    }

    pub(super) fn set_rate(&mut self, rate: f64) {
        self.lines.iter_mut().for_each(|l| l.set_rate(rate));
        self.phase_step = 2.0 / (PHASE_SECONDS * rate);
        self.route_step = 1.0 / (ROUTE_SECONDS * rate);
        self.route_settle = ROUTE_SETTLE_SECONDS * rate;
        self.rest_after = REST_SECONDS * rate;
    }

    /// Every tail to silence, the clocks steady at `delay`, resting.
    pub(super) fn reset(&mut self, delay: [f64; 2]) {
        for (line, d) in self.lines.iter_mut().zip(delay) {
            line.reset(d);
        }
        self.expanders = [Expander::default(); 2];
        self.coupling = [DcBlock::new(); 2];
        self.wet = [0.0; 2];
        self.quiet_for = 0.0;
        self.resting = true;
    }

    /// Whether the lines are resting: every memory empty, and silence in
    /// leaves them so.
    pub(super) fn is_resting(&self) -> bool {
        self.resting
    }

    /// The route to take, faded to: out, switched at silence, back in.
    pub(super) fn set_route(&mut self, route: Route) {
        self.pending = route;
    }

    /// Take the route and the phase switches straight to where they are
    /// set, for a session load.
    pub(super) fn snap(&mut self) {
        self.route = self.pending;
        self.route_gain.snap(1.0);
        self.route_hold = 0.0;
        for p in &mut self.phase {
            p.snap(p.target);
        }
    }

    pub(super) fn flush(&mut self) {
        // A NaN or an infinity would ring in every memory from here on, and
        // no comparison catches it, so the whole pair starts again.
        if !(self.wet[0].is_finite() && self.wet[1].is_finite()) {
            self.reset([0.0; 2]);
            return;
        }
        self.lines.iter_mut().for_each(Line::flush);
        self.expanders.iter_mut().for_each(Expander::flush);
        self.coupling.iter_mut().for_each(|c| c.flush_below(DENORMAL_FLOOR));
    }

    /// One sample of each side in, one of each side's wet out.
    #[inline]
    pub(super) fn tick(&mut self, left: f64, right: f64, c: &Controls, v: &Voicing) -> (f64, f64) {
        let (left, right) = (left * c.input, right * c.input);
        if self.resting {
            if left.abs().max(right.abs()) <= QUIET_IN {
                return (0.0, 0.0);
            }
            self.resting = false;
            self.quiet_for = 0.0;
        }
        let pa = self.phase[0].advance_linear(self.phase_step);
        let pb = self.phase[1].advance_linear(self.phase_step);
        let route_gain = self.advance_route(c);

        // Each line's share of each side, and so the side it is fed back
        // from: a linear pan, so the two lines sum back to themselves and A
        // against an identical B nulls exactly.
        let near = 0.5 * (1.0 + c.spread);
        let far = 1.0 - near;
        let side_a = near.mul_add(self.wet[0], far * self.wet[1]);
        let side_b = far.mul_add(self.wet[0], near * self.wet[1]);
        let sing = |v: f64| c.feedback * knee(v, SING_KNEE, SING_CEILING);
        let (in_a, in_b) = match self.route {
            Route::Parallel => (left + sing(side_a), right + sing(side_b)),
            Route::Cross => (left + sing(side_b), right + sing(side_a)),
            Route::Series => (0.5 * (left + right) + sing(0.5 * (side_a + side_b)), 0.0),
        };
        let out_a = self.lines[0].tick(in_a, false, c.delay[0], v);
        let out_b = match self.route {
            Route::Series => self.lines[1].tick(out_a, true, c.delay[1], v),
            Route::Parallel | Route::Cross => self.lines[1].tick(in_b, false, c.delay[1], v),
        };

        let a = out_a * pa * (1.0 - c.balance).min(1.0);
        let b = out_b * pb * (1.0 + c.balance).min(1.0);
        let coupling = v.filters.coupling;
        let mut wet = [near.mul_add(a, far * b), far.mul_add(a, near * b)];
        for ((w, expander), cap) in wet.iter_mut().zip(&mut self.expanders).zip(&mut self.coupling) {
            *w = cap.tick(expander.tick(*w, v.detector), coupling) * route_gain;
        }
        self.wet = wet;
        self.rest_when_quiet(in_a.abs().max(in_b.abs()), c);
        (wet[0], wet[1])
    }

    /// How hard either line's stages have been driven since the last ask.
    pub(super) fn take_drive(&mut self) -> f64 {
        let [a, b] = &mut self.lines;
        a.take_drive().max(b.take_drive())
    }

    /// The route's fade: down to silence while a new route waits, switch,
    /// silent for the new route's longest transit and the compressors'
    /// settling, and up again.
    #[inline]
    fn advance_route(&mut self, c: &Controls) -> f64 {
        if self.pending != self.route {
            self.route_gain.target = 0.0;
            if self.route_gain.value <= 0.0 {
                self.route = self.pending;
                self.route_hold = transit(self.route, c) + self.route_settle;
            }
        } else if self.route_hold > 0.0 {
            self.route_hold -= 1.0;
        } else {
            self.route_gain.target = 1.0;
        }
        self.route_gain.advance_linear(self.route_step)
    }

    /// Rest once the lines' inputs, feedback included, have been silent for
    /// the longest transit and a little more, and what is heard — the
    /// output coupling capacitors' last charge included, which takes a
    /// tenth of a second or so to drain after a loud note — has fallen
    /// away. Resting clears every memory, so an idle track is exactly
    /// silent and a render of one ends; nothing is lost, since nothing above
    /// −100 dBFS was left to hear. The clearing is one pass over each line's
    /// history, bounded, and happens once each time the lines fall silent.
    #[inline]
    fn rest_when_quiet(&mut self, input: f64, c: &Controls) {
        self.quiet_for = if input <= QUIET_IN { self.quiet_for + 1.0 } else { 0.0 };
        if self.quiet_for > transit(self.route, c) + self.rest_after && self.wet[0].abs().max(self.wet[1].abs()) <= QUIET_OUT {
            self.reset(c.delay);
        }
    }
}

/// The longest time a sample spends in the lines on a route, in samples.
fn transit(route: Route, c: &Controls) -> f64 {
    match route {
        Route::Series => c.delay[0] + c.delay[1],
        Route::Parallel | Route::Cross => c.delay[0].max(c.delay[1]),
    }
}
