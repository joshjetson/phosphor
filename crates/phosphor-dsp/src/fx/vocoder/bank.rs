//! A bank of band-pass filters run side by side: every band a lane, every
//! state variable an array across the lanes.
//!
//! The same three state-variable sections as [`crate::filter::Svf`], in
//! `f32` and laid out structure-of-arrays, so the per-sample loop over the
//! bands is one straight run of arithmetic the compiler spreads over the
//! vector lanes (NEON on a Pi, SSE or AVX elsewhere). The coefficients are
//! designed in `f64` and handed over once per control step; lanes past the
//! band count hold zeros and give silence, so the loop length is a whole
//! number of vector lanes and never branches.

use super::design::{BandDesign, SECTIONS};
use super::params::MAX_BANDS;

/// Lanes the loop is rounded up to: a whole vector on every target.
const ROUND: usize = 4;

/// The bank's coefficients, a lane a band.
#[derive(Debug, Clone)]
pub(super) struct BankCoeffs {
    k: [[f32; MAX_BANDS]; SECTIONS],
    a1: [[f32; MAX_BANDS]; SECTIONS],
    a2: [[f32; MAX_BANDS]; SECTIONS],
    a3: [[f32; MAX_BANDS]; SECTIONS],
    gain: [f32; MAX_BANDS],
    /// How many lanes the loop runs: the band count, rounded up.
    lanes: usize,
}

impl BankCoeffs {
    pub(super) fn new() -> Self {
        Self {
            k: [[0.0; MAX_BANDS]; SECTIONS],
            a1: [[0.0; MAX_BANDS]; SECTIONS],
            a2: [[0.0; MAX_BANDS]; SECTIONS],
            a3: [[0.0; MAX_BANDS]; SECTIONS],
            gain: [0.0; MAX_BANDS],
            lanes: 0,
        }
    }

    /// Run `bands` lanes: the rest are silenced.
    pub(super) fn set_bands(&mut self, bands: usize) {
        let bands = bands.min(MAX_BANDS);
        self.lanes = bands.div_ceil(ROUND).saturating_mul(ROUND).min(MAX_BANDS);
        for lane in bands..MAX_BANDS {
            self.gain[lane] = 0.0;
            for s in 0..SECTIONS {
                (self.k[s][lane], self.a1[s][lane], self.a2[s][lane], self.a3[s][lane]) = (0.0, 0.0, 0.0, 0.0);
            }
        }
    }

    /// Band `lane` as `design` has it.
    pub(super) fn set(&mut self, lane: usize, design: &BandDesign) {
        if lane >= MAX_BANDS {
            return;
        }
        self.gain[lane] = design.gain as f32;
        for (s, c) in design.coefficients().iter().enumerate() {
            let [k, a1, a2, a3] = c.terms();
            (self.k[s][lane], self.a1[s][lane], self.a2[s][lane], self.a3[s][lane]) = (k as f32, a1 as f32, a2 as f32, a3 as f32);
        }
    }

    pub(super) fn lanes(&self) -> usize {
        self.lanes
    }
}

/// The bank's memory, a lane a band.
#[derive(Debug, Clone)]
pub(super) struct Bank {
    ic1: [[f32; MAX_BANDS]; SECTIONS],
    ic2: [[f32; MAX_BANDS]; SECTIONS],
}

impl Bank {
    pub(super) fn new() -> Self {
        Self { ic1: [[0.0; MAX_BANDS]; SECTIONS], ic2: [[0.0; MAX_BANDS]; SECTIONS] }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    /// One sample `x` through every band into `out`.
    #[cfg(test)]
    pub(super) fn run(&mut self, c: &BankCoeffs, x: f32, out: &mut [f32; MAX_BANDS]) {
        run_lanes(c, [self], [x], [out]);
    }

    /// One sample of a signal and its quadrature, `(i, q)`, through the
    /// same bands into `(out_i, out_q)`: the two banks a pair is analysed or
    /// shaped by, run together so every coefficient is read once for both.
    #[inline]
    pub(super) fn run_pair(
        c: &BankCoeffs,
        (bank_i, bank_q): (&mut Bank, &mut Bank),
        (i, q): (f32, f32),
        (out_i, out_q): (&mut [f32; MAX_BANDS], &mut [f32; MAX_BANDS]),
    ) {
        run_lanes(c, [bank_i, bank_q], [i, q], [out_i, out_q]);
    }

    /// Zero whatever has decayed below `floor`: the bank on silence never
    /// reaches subnormal arithmetic, on a processor that would slow for it
    /// and has no flush-to-zero mode. Called once a control step.
    pub(super) fn flush_below(&mut self, floor: f32) {
        for memory in self.ic1.iter_mut().chain(self.ic2.iter_mut()).flatten() {
            if memory.abs() < floor {
                *memory = 0.0;
            }
        }
    }

    /// Whether every lane is at rest.
    #[cfg(test)]
    pub(super) fn is_silent(&self) -> bool {
        self.ic1.iter().chain(self.ic2.iter()).flatten().all(|&m| m == 0.0)
    }
}

/// Four lanes of `row` from `base`.
#[inline(always)]
fn four(row: &[f32; MAX_BANDS], base: usize) -> [f32; ROUND] {
    [row[base], row[base + 1], row[base + 2], row[base + 3]]
}

/// `N` signals through the bank, four lanes at a time: each four lanes
/// carried through all three sections in registers, every coefficient read
/// once for all `N`. The lanes are independent, so the four go to one
/// vector register on every target.
#[inline(always)]
fn run_lanes<const N: usize>(c: &BankCoeffs, mut banks: [&mut Bank; N], x: [f32; N], mut outs: [&mut [f32; MAX_BANDS]; N]) {
    for base in (0..c.lanes).step_by(ROUND) {
        let gain = four(&c.gain, base);
        let mut y = [[0.0f32; ROUND]; N];
        for (y, x) in y.iter_mut().zip(x) {
            for l in 0..ROUND {
                y[l] = x * gain[l];
            }
        }
        for s in 0..SECTIONS {
            let (k, a1, a2, a3) = (four(&c.k[s], base), four(&c.a1[s], base), four(&c.a2[s], base), four(&c.a3[s], base));
            for (bank, y) in banks.iter_mut().zip(y.iter_mut()) {
                let (mut ic1, mut ic2) = (four(&bank.ic1[s], base), four(&bank.ic2[s], base));
                for l in 0..ROUND {
                    let v3 = y[l] - ic2[l];
                    let v1 = a1[l] * ic1[l] + a2[l] * v3;
                    let v2 = ic2[l] + a2[l] * ic1[l] + a3[l] * v3;
                    ic1[l] = 2.0 * v1 - ic1[l];
                    ic2[l] = 2.0 * v2 - ic2[l];
                    // The normalised band-pass: unity at the section's corner.
                    y[l] = k[l] * v1;
                }
                bank.ic1[s][base..base + ROUND].copy_from_slice(&ic1);
                bank.ic2[s][base..base + ROUND].copy_from_slice(&ic2);
            }
        }
        for (out, y) in outs.iter_mut().zip(&y) {
            out[base..base + ROUND].copy_from_slice(y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::design::{band, response};
    use super::super::layout::Layout;
    use super::*;

    /// **The running bank is the design.** A sine at each band's edges and
    /// centre, through the bank as it runs, comes out at the level the
    /// design says to within 0.2 dB, at every rate: the −3 dB edges are
    /// where they were put, and each centre is unity.
    #[test]
    fn the_running_bands_are_where_they_were_designed() {
        for fs in [44_100.0f64, 48_000.0, 96_000.0] {
            let layout = Layout::new(20, 100.0, 8_000.0);
            let mut coeffs = BankCoeffs::new();
            coeffs.set_bands(20);
            for b in 0..20 {
                coeffs.set(b, &band(layout.low_edge[b], layout.high_edge[b], 1.0, fs));
            }
            for b in [0usize, 5, 10, 19] {
                let design = band(layout.low_edge[b], layout.high_edge[b], 1.0, fs);
                for hz in [layout.low_edge[b], layout.centre[b], layout.high_edge[b]] {
                    let mut bank = Bank::new();
                    let mut out = [0.0f32; MAX_BANDS];
                    let frames = (fs * 0.6) as usize;
                    let mut band_out = Vec::with_capacity(frames / 2);
                    for i in 0..frames {
                        let x = (std::f64::consts::TAU * hz * i as f64 / fs).sin() as f32;
                        bank.run(&coeffs, x, &mut out);
                        if i >= frames / 2 {
                            band_out.push(out[b]);
                        }
                    }
                    // The tone's own amplitude, not a sample's: at 8 kHz
                    // and 48 kHz the samples miss the crest by 1.2 dB.
                    let measured = 20.0 * crate::testkit::tone_amplitude(&band_out, hz, fs).log10();
                    let designed = 20.0 * response(&design, hz, fs).abs().log10();
                    assert!((measured - designed).abs() < 0.2, "band {b} at {hz:.0} Hz, {fs}: {measured:.2} dB, designed {designed:.2}");
                    if hz != layout.centre[b] {
                        assert!((designed + 3.01).abs() < 0.2, "an edge of band {b} is {designed:.2} dB, not -3");
                    }
                }
            }
        }
    }

    /// The lanes past the count are silent, whatever went in.
    #[test]
    fn unused_lanes_are_silent() {
        let layout = Layout::new(8, 100.0, 8_000.0);
        let mut coeffs = BankCoeffs::new();
        coeffs.set_bands(8);
        for b in 0..8 {
            coeffs.set(b, &band(layout.low_edge[b], layout.high_edge[b], 1.2, 48_000.0));
        }
        let mut bank = Bank::new();
        let mut out = [1.0f32; MAX_BANDS];
        for i in 0..1000 {
            bank.run(&coeffs, (i as f32 * 0.3).sin(), &mut out);
        }
        assert_eq!(coeffs.lanes(), 8);
        assert!(out[8..].iter().all(|&y| y == 1.0), "a lane past the loop was written");
    }
}
