//! The non-resonant high-pass: one topology-preserving one-pole, which each
//! Juno sets at its own corners.

/// A one-pole low-pass state; the high-pass is the input minus it.
///
/// Not the crate's `filter::OnePole`, which is the impulse-invariant pole:
/// this one is trapezoidal, with a prewarped `tan` gain, so its corner sits
/// exactly where the Juno's is at any rate and the shelf below can be split
/// at its pole. A different filter, not a second copy of the same one.
#[derive(Debug, Clone, Default)]
pub(super) struct OnePole {
    state: f64,
}

impl OnePole {
    /// One sample of the low-pass, for the prewarped gain `g` and `1 + g`.
    #[inline]
    pub(super) fn lowpass(&mut self, input: f64, g: f64, one_plus_g: f64) -> f64 {
        let v = (input - self.state) * g / one_plus_g;
        let lp = v + self.state;
        self.state = lp + v;
        if self.state.abs() < 1e-18 { self.state = 0.0; }
        lp
    }

    /// One sample of the high-pass: the input less the low-pass.
    #[inline]
    pub(super) fn highpass(&mut self, input: f64, g: f64, one_plus_g: f64) -> f64 {
        input - self.lowpass(input, g, one_plus_g)
    }

    pub(super) fn reset(&mut self) { self.state = 0.0; }

    /// Whether the memory is empty: silence in is silence out.
    pub(super) fn is_silent(&self) -> bool { self.state == 0.0 }
}

/// `g` and `1 + g` for a one-pole at `hz`: the `tan` the filter needs, worked
/// out once per corner rather than per sample.
pub(super) fn one_pole_gain(hz: f64, sr: f64) -> (f64, f64) {
    let g = (std::f64::consts::PI * hz / sr).tan();
    (g, 1.0 + g)
}

/// A first-order shelf, `hf · (s + zero) / (s + pole)`: `hf` at the top,
/// `hf · zero / pole` at the bottom. Built from the same one-pole as the
/// high-pass, split at the pole and its low half lifted, so its two corners
/// land where they are asked to.
#[derive(Debug, Clone)]
pub(super) struct BassShelf {
    pole: OnePole,
    g: (f64, f64),
    /// The gain above the corners, and how much more below them.
    hf: f64,
    lift: f64,
}

impl BassShelf {
    pub(super) fn new(pole_hz: f64, zero_hz: f64, hf_db: f64, sr: f64) -> Self {
        Self {
            pole: OnePole::default(),
            g: one_pole_gain(pole_hz, sr),
            hf: 10f64.powf(hf_db / 20.0),
            lift: zero_hz / pole_hz,
        }
    }

    #[inline]
    pub(super) fn process(&mut self, input: f64) -> f64 {
        let low = self.pole.lowpass(input, self.g.0, self.g.1);
        self.hf * (input - low + self.lift * low)
    }

    pub(super) fn reset(&mut self) {
        self.pole.reset();
    }

    pub(super) fn is_silent(&self) -> bool {
        self.pole.is_silent()
    }
}
