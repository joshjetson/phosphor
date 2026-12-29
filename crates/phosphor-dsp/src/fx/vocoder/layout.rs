//! Where the bands sit: centres equally spaced on the ERB-number scale
//! between the lowest and highest centre, edges at the ERB midpoints.
//!
//! The equivalent-rectangular-bandwidth scale (Glasberg and Moore, 1990:
//! `ERBS = 21.4·log10(1 + 4.37·f/kHz)`) is near-linear in the lows and
//! near-logarithmic in the highs: no band is wasted below 200 Hz on a
//! resolution the ear does not have, and the 1–4 kHz region where the
//! consonants are told apart gets its share. At 20 bands from 100 Hz to
//! 8 kHz a band is 1.57 ERB, about a third of an octave at 1 kHz.

use super::params::MAX_BANDS;

/// The ERB number of `hz`.
#[must_use]
pub(super) fn erbs(hz: f64) -> f64 {
    21.4 * (1.0 + 4.37 * hz / 1000.0).log10()
}

/// The frequency of ERB number `erb`.
#[must_use]
pub(super) fn erbs_hz(erb: f64) -> f64 {
    (10f64.powf(erb / 21.4) - 1.0) * 1000.0 / 4.37
}

/// Where each of `bands` bands from `low` to `high` hertz is centred, in
/// hertz: what a face labels its bars with. The bank's own layout, so the
/// labels can never drift from the filters.
#[must_use]
pub fn centres(bands: usize, low: f64, high: f64) -> [f64; MAX_BANDS] {
    Layout::new(bands, low, high).centre
}

/// One band layout: its count, and each band's centre and edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Layout {
    pub(super) bands: usize,
    /// The lowest centre's ERB number and the spacing between centres.
    pub(super) first_erb: f64,
    pub(super) step_erb: f64,
    pub(super) centre: [f64; MAX_BANDS],
    pub(super) low_edge: [f64; MAX_BANDS],
    pub(super) high_edge: [f64; MAX_BANDS],
}

impl Layout {
    /// `bands` centres from `low` to `high` hertz, both included. The
    /// outer edges mirror the inner ones on the ERB scale, so the end bands
    /// are as wide as their neighbours.
    #[must_use]
    pub(super) fn new(bands: usize, low: f64, high: f64) -> Self {
        let bands = bands.clamp(2, MAX_BANDS);
        let (first, last) = (erbs(low), erbs(high.max(low * 1.5)));
        let step = (last - first) / (bands - 1) as f64;
        let mut layout =
            Self { bands, first_erb: first, step_erb: step, centre: [0.0; MAX_BANDS], low_edge: [0.0; MAX_BANDS], high_edge: [0.0; MAX_BANDS] };
        for b in 0..bands {
            let erb = first + step * b as f64;
            layout.centre[b] = erbs_hz(erb);
            layout.low_edge[b] = erbs_hz(erb - 0.5 * step);
            layout.high_edge[b] = erbs_hz(erb + 0.5 * step);
        }
        // A few wide bands reach below the bottom of the scale: the lowest
        // band's floor is then its top mirrored about its centre in octaves
        // rather than in ERB, so it stays a band-pass.
        layout.low_edge[0] = layout.low_edge[0].max(layout.centre[0] * layout.centre[0] / layout.high_edge[0]);
        layout
    }

    /// Where `hz` falls among the centres, as a fractional band number:
    /// 0 at the first centre, `bands − 1` at the last.
    #[must_use]
    pub(super) fn place_of(&self, hz: f64) -> f64 {
        (erbs(hz.max(0.0)) - self.first_erb) / self.step_erb
    }

    /// The top of the highest band: where the sibilance pass starts.
    #[must_use]
    pub(super) fn top(&self) -> f64 {
        self.high_edge[self.bands - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scale and its inverse agree, and a band at 1 kHz from the
    /// default twenty is about a third of an octave wide.
    #[test]
    fn the_erb_scale_round_trips() {
        for hz in [50.0, 100.0, 1_000.0, 8_000.0, 12_000.0] {
            assert!((erbs_hz(erbs(hz)) - hz).abs() < 1.0e-9 * hz);
        }
        let layout = Layout::new(20, 100.0, 8_000.0);
        assert!((layout.centre[0] - 100.0).abs() < 1.0e-9 && (layout.centre[19] - 8_000.0).abs() < 1.0e-6);
        let b = (0..20).min_by(|&a, &b| (layout.centre[a] - 1_000.0).abs().total_cmp(&(layout.centre[b] - 1_000.0).abs())).unwrap();
        let octaves = (layout.high_edge[b] / layout.low_edge[b]).log2();
        assert!((0.25..0.4).contains(&octaves), "a band at 1 kHz is {octaves:.2} octave");
        // Edges meet: one band's top is the next one's bottom.
        for b in 1..20 {
            assert!((layout.high_edge[b - 1] - layout.low_edge[b]).abs() < 1.0e-9);
        }
        assert!((layout.place_of(layout.centre[7]) - 7.0).abs() < 1.0e-9);
    }
}
