//! Where each source goes, and how the two filters are joined.
//!
//! Every source — the two oscillators, the sub, the noise — picks a filter,
//! both, or neither. In series the second filter takes what the first lets
//! through as well as what is sent to it alone, so a source sent to "both"
//! goes through the two in turn, as one sent to the first does. Side by
//! side, each filter takes what is sent to it and the two are added, the
//! balance leaning from one to the other; a source sent to both is split
//! half to each, so through two open filters it is as loud as through
//! one, and changing how the filters are joined never jumps the level.
//!
//! A filter that is off is a wire, in either arrangement: whatever is sent
//! to it passes as it came, so nothing goes silent because a filter is off.

use super::tick::Fade;

/// A source's destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    First,
    Second,
    Both,
    Direct,
}

impl Route {
    pub const ALL: [Self; 4] = [Self::First, Self::Second, Self::Both, Self::Direct];
    pub const LABELS: [&'static str; 4] = ["f1", "f2", "both", "direct"];
}

/// How the two filters are joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Serial,
    Parallel,
}

impl Mode {
    pub const ALL: [Self; 2] = [Self::Serial, Self::Parallel];
    pub const LABELS: [&'static str; 2] = ["serial", "parallel"];
}

/// A stereo sample through the filters.
pub type Pair = (f64, f64);

/// A stereo sample of the sources, as they are made.
type Sources = (f32, f32);

/// One sample's sources, gathered by where they go.
///
/// Gathered as the sources are made, in single precision, and widened for
/// the filters once gathered — so a patch whose every source goes to the
/// first filter adds them in exactly the order, and to exactly the sum, a
/// voice with one filter did.
#[derive(Debug, Clone, Copy, Default)]
pub struct Buses {
    first: Sources,
    second: Sources,
    direct: Sources,
}

impl Buses {
    /// Send `(left, right)` where `route` says, the filters joined by
    /// `mode`: in series "both" is the first filter's road, which the
    /// second follows.
    #[inline]
    pub fn send(&mut self, route: Route, mode: Mode, (left, right): Sources) {
        let add = |bus: &mut Sources, share: f32| {
            bus.0 += left * share;
            bus.1 += right * share;
        };
        match (route, mode) {
            (Route::First, _) | (Route::Both, Mode::Serial) => add(&mut self.first, 1.0),
            (Route::Second, _) => add(&mut self.second, 1.0),
            (Route::Both, Mode::Parallel) => {
                add(&mut self.first, 0.5);
                add(&mut self.second, 0.5);
            }
            (Route::Direct, _) => add(&mut self.direct, 1.0),
        }
    }

    /// These sources and `other`'s together, bus by bus.
    #[inline]
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        let sum = |a: Sources, b: Sources| (a.0 + b.0, a.1 + b.1);
        Self { first: sum(self.first, other.first), second: sum(self.second, other.second), direct: sum(self.direct, other.direct) }
    }

    /// The sample out, the filters `first` and `second` run as `mode` joins
    /// them, `gains` the parallel balance's (see [`balance`]).
    #[inline]
    pub fn finish(
        self,
        mode: Mode,
        gains: (f64, f64),
        first: impl FnOnce(Pair) -> Pair,
        second: impl FnOnce(Pair) -> Pair,
    ) -> Pair {
        let wide = |s: Sources| (f64::from(s.0), f64::from(s.1));
        let (l, r) = match mode {
            Mode::Serial => {
                let through = first(wide(self.first));
                let alone = wide(self.second);
                second((through.0 + alone.0, through.1 + alone.1))
            }
            Mode::Parallel => {
                let (a, b) = (first(wide(self.first)), second(wide(self.second)));
                (a.0 * gains.0 + b.0 * gains.1, a.1 * gains.0 + b.1 * gains.1)
            }
        };
        let direct = wide(self.direct);
        (l + direct.0, r + direct.1)
    }
}

/// A source's road, as a tick sets it: where it goes, and while it moves
/// to another filter under a sounding note, where it came from — faded
/// across from one to the other ([`Fade`]), never switched in a sample.
#[derive(Debug, Clone, Copy)]
pub struct Road {
    to: Route,
    from: Option<Route>,
    toward: Fade,
}

impl Road {
    #[must_use]
    pub fn new(route: Route) -> Self {
        let mut toward = Fade::default();
        toward.set(1.0, true);
        Self { to: route, from: None, toward }
    }

    /// The tick's road, `samples` long: a change mid-note starts the fade
    /// across from the old road; on a note's first tick (`snap`) the road
    /// is simply taken.
    pub fn set(&mut self, route: Route, samples: usize, snap: bool) {
        if route != self.to {
            if snap {
                self.from = None;
            } else {
                self.from = Some(self.to);
                self.toward.set(0.0, true);
                self.toward.set(1.0, false);
            }
            self.to = route;
        }
        self.toward.tick(samples);
        if !self.toward.fading() {
            self.from = None;
        }
    }

    /// Send one sample of the source along the road — and while it moves,
    /// along both.
    #[inline]
    pub fn send(&mut self, buses: &mut Buses, mode: Mode, (left, right): Sources) {
        match self.from {
            None => buses.send(self.to, mode, (left, right)),
            Some(from) => {
                let toward = self.toward.next();
                buses.send(from, mode, (left * (1.0 - toward), right * (1.0 - toward)));
                buses.send(self.to, mode, (left * toward, right * toward));
            }
        }
    }
}

/// The two filters' gains side by side at a balance of `b` (0 the first
/// alone, 1 the second): both whole at the centre, each fading out as the
/// balance leans away from it, in straight lines.
#[must_use]
pub fn balance(b: f64) -> (f64, f64) {
    let b = b.clamp(0.0, 1.0);
    ((2.0 * (1.0 - b)).min(1.0), (2.0 * b).min(1.0))
}
