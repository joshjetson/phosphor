//! Formant shift: each synthesis band takes the level the analysis bank
//! measured somewhere else.
//!
//! Shifted up by `st` semitones, synthesis band `b` (centre `f_b`) reads
//! the level at `f_b / 2^(st/12)`: the voice's formants land higher —
//! chipmunk, "feminine" — and shifted down, lower. The level is read by
//! linear interpolation between the two nearest analysis bands on the ERB
//! axis, a lane at a time; off either end of the analysis range it fades
//! to nothing over one band. Nothing in the filters moves, so the shift
//! is click-free however fast it is turned or modulated, and at no shift
//! each band reads exactly its own level.

use super::layout::Layout;
use super::params::MAX_BANDS;

/// Where each synthesis band reads from.
#[derive(Debug, Clone)]
pub(super) struct FormantMap {
    /// The lower analysis band, offset by one so band −1 (silence) is 0.
    from: [u8; MAX_BANDS],
    weight: [f32; MAX_BANDS],
    /// The levels with a silent band either side: `[0, L₀ … Lₙ₋₁, 0]`.
    padded: [f32; MAX_BANDS + 2],
}

impl FormantMap {
    pub(super) fn new() -> Self {
        let mut map = Self { from: [0; MAX_BANDS], weight: [0.0; MAX_BANDS], padded: [0.0; MAX_BANDS + 2] };
        for (b, from) in map.from.iter_mut().enumerate() {
            *from = (b + 1) as u8;
        }
        map
    }

    /// Point every band at its source for a shift of `semitones` on
    /// `layout`. O(bands), once a control step while the shift moves.
    pub(super) fn build(&mut self, layout: &Layout, semitones: f64) {
        let ratio = 2f64.powf(semitones / 12.0);
        let n = layout.bands;
        for b in 0..n {
            let place = if semitones == 0.0 { b as f64 } else { layout.place_of(layout.centre[b] / ratio) };
            // Clamped to the silent bands either side.
            let place = place.clamp(-1.0, n as f64);
            let lower = place.floor();
            self.from[b] = (lower + 1.0) as u8;
            self.weight[b] = (place - lower) as f32;
        }
    }

    /// The synthesis bands' levels from the analysis bands' `levels`.
    #[inline]
    pub(super) fn apply(&mut self, levels: &[f32; MAX_BANDS], out: &mut [f32; MAX_BANDS], bands: usize, lanes: usize) {
        self.padded[1..=bands].copy_from_slice(&levels[..bands]);
        self.padded[bands + 1] = 0.0;
        for ((out, &from), &w) in out[..bands].iter_mut().zip(&self.from).zip(&self.weight) {
            let at = usize::from(from);
            let low = self.padded[at];
            *out = if w == 0.0 { low } else { low + w * (self.padded[(at + 1).min(bands + 1)] - low) };
        }
        for o in &mut out[bands..lanes] {
            *o = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No shift reads every band its own level exactly; a shift up moves a
    /// peak up, by the shift's worth of bands.
    #[test]
    fn a_shift_moves_the_peaks() {
        let layout = Layout::new(20, 100.0, 8_000.0);
        let mut map = FormantMap::new();
        let mut levels = [0.0f32; MAX_BANDS];
        levels[8] = 1.0;
        let mut out = [0.0f32; MAX_BANDS];
        map.build(&layout, 0.0);
        map.apply(&levels, &mut out, 20, 20);
        assert_eq!(out[..20], levels[..20], "no shift changed a level");
        map.build(&layout, 12.0);
        map.apply(&levels, &mut out, 20, 20);
        let peak = (0..20).max_by(|&a, &b| out[a].total_cmp(&out[b])).unwrap();
        // An octave up from band 8's centre is around band 11 or 12.
        let expected = layout.place_of(layout.centre[8] * 2.0);
        assert!((peak as f64 - expected).abs() <= 1.0, "the peak went to band {peak}, not near {expected:.1}");
        assert!(out[8] < 0.5, "the peak stayed where it was");
    }
}
