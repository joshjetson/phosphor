//! The scanner vibrato and chorus.
//!
//! On the instrument (V: service manual §2-32 to 2-34): the vibrato signal
//! runs down a delay line of low-pass sections, the "line box", tapped
//! along its length. A capacitor scanner — a rotor of plates turned by the
//! synchronous motor at 412 rpm past sixteen sets of stationary plates — is
//! wired to the taps so that each turn of the rotor sweeps up the line and
//! back again, each plate fading into the next. Reading a delay that grows
//! and shrinks is a pitch that rises and falls: a triangle of delay at
//! 6.87 Hz. V3 sweeps the whole line, V2 about half of it, V1 about a
//! third; at V3 the pitch moves about 1.5 %. The chorus settings add the
//! signal from the start of the line, unvibrated, to the scanned one.
//!
//! Here the line is a delay line and its taps are reads from it. An LC line
//! terminated in its own impedance is a delay, flat in level up to its
//! cut-off, so it is a delay and one low-pass at that cut-off, rather than a
//! chain of filters (which would take 20 dB off the top of the last tap).
//! The line's length follows from the two V numbers: sweeping it all in half
//! a turn of the rotor moves the pitch 1.5 %, so it is 1.5 % of half a turn,
//! 1.09 ms.
//!
//! E: nine taps (sixteen plates wired up the line and back down: eight
//! steps each way); plates that cross-fade linearly into each other (their
//! overlap is an area); eighteen sections, which puts the cut-off at
//! 5.2 kHz; the chorus mixed one to one.

use crate::delay_line::Line;
use crate::filter::{Svf, SvfCoeffs};

/// The scanner's rotor: 412 rpm (V).
const SCANNER_HZ: f64 = 412.0 / 60.0;

/// The pitch swing of V3, as a fraction (V).
const V3_SWING: f64 = 0.015;

/// The whole line's delay: the swing over half a turn of the rotor.
const LINE_SECONDS: f64 = V3_SWING * 0.5 / SCANNER_HZ;

/// Taps on the line, ends included (E).
const TAPS: usize = 9;

/// Sections in the line box, and so its cut-off: each section delays by
/// √(LC) and cuts off at 2/√(LC) (E).
const SECTIONS: f64 = 18.0;
const CUT_OFF_HZ: f64 = SECTIONS / (std::f64::consts::PI * LINE_SECONDS);

/// How far each vibrato setting sweeps along the line (V: all, about half,
/// about a third).
const SWEEP: [f64; 3] = [1.0 / 3.0, 0.5, 1.0];

/// The shortest read the delay line allows, in samples, where the line
/// starts: the dry signal is read here too, so the chorus mixes two reads
/// of one line.
const START: f64 = 2.0;

/// The vibrato knob's six positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Setting {
    /// 0, 1, 2 for V1/C1, V2/C2, V3/C3.
    pub depth: usize,
    pub chorus: bool,
}

impl Setting {
    /// From the knob's position, V1 to C3.
    pub(crate) fn from_position(position: usize) -> Self {
        Self { depth: position % 3, chorus: position >= 3 }
    }
}

pub(crate) struct Scanner {
    line: Line,
    /// Each tap's delay, in samples.
    taps: [f64; TAPS],
    /// The rotor's position, in turns, and its turn a sample.
    phase: f64,
    step: f64,
    top: Svf,
    top_coeffs: SvfCoeffs,
}

impl Scanner {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let spacing = LINE_SECONDS * sample_rate / (TAPS - 1) as f64;
        Self {
            line: Line::new((LINE_SECONDS * sample_rate) as usize + 8),
            taps: std::array::from_fn(|i| START + spacing * i as f64),
            phase: 0.0,
            step: SCANNER_HZ / sample_rate,
            top: Svf::new(),
            top_coeffs: SvfCoeffs::new(CUT_OFF_HZ, std::f64::consts::FRAC_1_SQRT_2, sample_rate),
        }
    }

    /// Back to the rotor's starting place, the line empty.
    pub(crate) fn reset(&mut self) {
        self.line.clear();
        self.phase = 0.0;
        self.top = Svf::new();
    }

    /// One sample through the vibrato.
    /// One sample of the scanner's turn.
    #[inline]
    fn turn(&mut self) {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
    }

    /// Whether its line and filter are empty: silence in is silence out.
    pub(crate) fn is_silent(&self) -> bool {
        self.line.is_silent() && self.top.is_silent()
    }

    /// `frames` samples of silence: the scanner turns on, exactly as
    /// [`Self::play`] turns it.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.turn();
        }
    }

    #[inline]
    pub(crate) fn play(&mut self, x: f32, setting: Setting) -> f32 {
        self.line.write(f64::from(x));
        self.turn();
        // Up the line over half a turn, back down over the other half.
        let along = 1.0 - (2.0 * self.phase - 1.0).abs();
        let plate = along * SWEEP[setting.depth] * (TAPS - 1) as f64;
        let below = (plate as usize).min(TAPS - 2);
        let overlap = plate - below as f64;
        let scanned = (1.0 - overlap) * self.line.tap_cubic(self.taps[below])
            + overlap * self.line.tap_cubic(self.taps[below + 1]);
        let wet = self.top.tick_with(scanned, self.top_coeffs).0;
        self.top.let_go(scanned);
        let out = if setting.chorus { 0.5 * (wet + self.line.tap_cubic(START)) } else { wet };
        out as f32
    }
}
