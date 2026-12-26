//! The non-resonant high-pass: one topology-preserving one-pole, which each
//! Juno sets at its own corners.

/// A one-pole low-pass state; the high-pass is the input minus it.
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

    pub(super) fn reset(&mut self) { self.state = 0.0; }
}

/// `g` and `1 + g` for a one-pole at `hz`: the `tan` the filter needs, worked
/// out once per corner rather than per sample.
pub(super) fn one_pole_gain(hz: f64, sr: f64) -> (f64, f64) {
    let g = (std::f64::consts::PI * hz / sr).tan();
    (g, 1.0 + g)
}
