//! The non-resonant high-pass ahead of the ladder.

use crate::memo::Memo;

// ── HPF ──
//
// Four positions, non-resonant, 6 dB/octave. The three corners are the
// measured ones for a Juno-60; a Juno-106 is not the same instrument here —
// its second position sits at 225 Hz and its first is a bass *boost*.

pub(super) const HPF_CORNERS: [f64; 3] = [154.0, 339.0, 720.0];

#[derive(Debug, Clone)]
pub(super) struct JunoHpf {
    state: f64,
    /// `g` and `1 + g` for the switch position and rate last asked for: a
    /// `tan` that only changes when the switch does.
    coefficients: Memo<(u8, u64), (f64, f64)>,
}

impl JunoHpf {
    pub(super) fn new() -> Self { Self { state: 0.0, coefficients: Memo::new() } }

    pub(super) fn process(&mut self, input: f64, position: u8, sr: f64) -> f64 {
        if position == 0 { return input; }
        let (g, one_plus_g) = self.coefficients.get((position, sr.to_bits()), || {
            let freq = HPF_CORNERS[(position as usize - 1).min(2)];
            let g = (std::f64::consts::PI * freq / sr).tan();
            (g, 1.0 + g)
        });
        let v = (input - self.state) * g / one_plus_g;
        let lp = v + self.state;
        self.state = lp + v;
        if self.state.abs() < 1e-18 { self.state = 0.0; }
        input - lp
    }

    pub(super) fn reset(&mut self) { self.state = 0.0; }
}
