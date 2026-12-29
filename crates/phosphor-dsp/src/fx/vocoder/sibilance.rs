//! `sibil`: the voice above the bank, passed straight to the output.
//!
//! A carrier has little up where an "s" lives, so the consonants a voice
//! is understood by vanish in a vocoder. Bode's answer was to pass "the
//! part which is above 5000 Hz … directly"; the VP-330 has a gated High
//! Consonant Circuit, the Korgs an HPF level. Here the voice is high-passed
//! by a fourth-order Butterworth **at the bank's own top edge** — where the
//! bank stops, this starts, so no band is doubled and none is missing — and
//! the corner follows the bank when its range moves.
//!
//! The pass is gated twice by its caller: by the voice gate, so the room
//! does not hiss through it, and — with `sgate` on — by the carrier gate,
//! so the consonants speak only while something is being played.

use std::f64::consts::PI;

use crate::filter::{Svf, SvfCoeffs};

/// The two sections' damping: a fourth-order Butterworth.
const DAMPING: [f64; 2] = [1.0 / 0.541_196_100, 1.0 / 1.306_562_965];

/// The high-pass at one corner.
#[derive(Debug, Clone)]
pub(super) struct Sibilance {
    sections: [Svf; 2],
    coefficients: [SvfCoeffs; 2],
    corner: f64,
}

impl Sibilance {
    pub(super) fn new() -> Self {
        Self { sections: [Svf::new(); 2], coefficients: [SvfCoeffs::from_g(1.0, 1.0); 2], corner: 0.0 }
    }

    /// Put the corner at `hz`. The sections are topology-preserving, so a
    /// corner that moves between steps moves without a zipper.
    pub(super) fn set_corner(&mut self, hz: f64, fs: f64) {
        let hz = hz.clamp(1_000.0, 0.45 * fs);
        if hz != self.corner {
            self.corner = hz;
            let g = (PI * hz / fs).tan();
            self.coefficients = DAMPING.map(|k| SvfCoeffs::from_g(g, k));
        }
    }

    pub(super) fn reset(&mut self) {
        self.sections = [Svf::new(); 2];
    }

    #[inline]
    pub(super) fn tick(&mut self, x: f64) -> f64 {
        let mut y = x;
        for (section, c) in self.sections.iter_mut().zip(self.coefficients) {
            y = section.tick_with(y, c).2;
        }
        y
    }

    pub(super) fn flush_below(&mut self, floor: f64) {
        for section in &mut self.sections {
            section.flush_below(floor);
        }
    }
}
