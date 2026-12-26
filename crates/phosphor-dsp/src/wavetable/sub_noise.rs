//! The sub and the noise: the two sources beside the oscillators.
//!
//! The sub is a plain shape one or two octaves under oscillator A. It reads
//! the factory "Basic Shapes" table — a sine, a triangle, a saw and a
//! square, one frame each — through the same pyramid the oscillators read,
//! so it is band-limited exactly as they are with no edge correction of its
//! own.
//!
//! The noise is a per-voice stream (its own seed, so a chord's voices never
//! move together) in five colours, then a tilt: below the centre of its
//! knob a low-pass, above it a high-pass, cornered at a multiple of the
//! note so the tilt follows the keyboard.

use phosphor_plugin::wavetable::Wavetable;

use super::table::read::{read, Frames, Lanes};
use crate::filter::OnePole;
use crate::noise::Noise;

/// The sub's shapes: the frames of "Basic Shapes", in order.
pub const SUB_LABELS: [&str; 4] = ["sine", "triangle", "saw", "square"];

/// One voice's sub: its phase.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sub {
    phase: u32,
}

impl Sub {
    pub fn start(&mut self) {
        self.phase = 0;
    }

    /// One sample of shape `frame` of `shapes`, read through `lanes`, the
    /// phase then moved on by `step`.
    #[inline]
    pub fn tick(&mut self, shapes: &Wavetable, lanes: &Lanes, frame: usize, step: u32) -> f32 {
        let y = read(shapes, lanes, Frames { below: frame, toward: 0.0 }, self.phase);
        self.phase = self.phase.wrapping_add(step);
        y
    }
}

/// The noise colours, in the order of the panel's selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseKind {
    White,
    Pink,
    Brown,
    /// Sparse clicks of random height: vinyl, fire.
    Crackle,
    /// A 15-bit shift register clocked at eight times the note: the pitched
    /// hiss of an old game console.
    Digital,
}

impl NoiseKind {
    pub const ALL: [Self; 5] = [Self::White, Self::Pink, Self::Brown, Self::Crackle, Self::Digital];
    pub const LABELS: [&'static str; 5] = ["white", "pink", "brown", "crackle", "digital"];
}

/// How often the crackle clicks, a chance a sample.
const CRACKLE_CHANCE: f64 = 0.002;

/// Where the colour knob's tilt is cornered: this many times the note.
const TILT_RATIO: f64 = 8.0;

/// One voice's noise: its stream, the pink and brown filters' memory, the
/// shift register and the tilt.
#[derive(Debug, Clone)]
pub struct NoiseSource {
    stream: Noise,
    pink: [f64; 7],
    brown: f64,
    register: u16,
    clock: f64,
    held: f64,
    tilt: OnePole,
}

impl NoiseSource {
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self { stream: Noise::new(seed), pink: [0.0; 7], brown: 0.0, register: 1, clock: 0.0, held: 1.0, tilt: OnePole::default() }
    }

    /// One sample of `kind`, tilted by `colour` (−1..1) through the tilt's
    /// coefficient `tilt` and — the digital kind — the register clocked on
    /// by `clock` registers' worth a sample: both worked once a tick from
    /// the note by [`NoiseSource::tilt`] and [`NoiseSource::clock`].
    #[inline]
    pub fn tick(&mut self, kind: NoiseKind, colour: f64, tilt: f64, clock: f64) -> f64 {
        let white = self.stream.tick();
        let raw = match kind {
            NoiseKind::White => white * 0.5,
            NoiseKind::Pink => self.pink(white),
            NoiseKind::Brown => {
                // A leaky integrator: −6 dB an octave, held from wandering.
                self.brown = (self.brown + 0.02 * white) / 1.02;
                self.brown * 3.5
            }
            NoiseKind::Crackle => {
                if self.stream.tick().abs() < CRACKLE_CHANCE {
                    white
                } else {
                    0.0
                }
            }
            NoiseKind::Digital => {
                // At most a step a sample: the clock never runs past the
                // rate (see `clock`).
                self.clock += clock;
                if self.clock >= 1.0 {
                    self.clock -= 1.0;
                    let bit = (self.register ^ (self.register >> 1)) & 1;
                    self.register = (self.register >> 1) | (bit << 14);
                    self.held = if self.register & 1 == 1 { 0.5 } else { -0.5 };
                }
                self.held
            }
        };
        let low = self.tilt.low(raw, tilt);
        let toward = if colour < 0.0 { low } else { raw - low };
        raw + (toward - raw) * colour.abs()
    }

    /// The tilt's coefficient for a note at `hz`, at `sr`.
    #[must_use]
    pub fn tilt(hz: f64, sr: f64) -> f64 {
        OnePole::coefficient((hz * TILT_RATIO).min(sr * 0.45), sr)
    }

    /// The digital kind's register steps a sample for a note at `hz`: eight
    /// times the note, held to one a sample.
    #[must_use]
    pub fn clock(hz: f64, sr: f64) -> f64 {
        (TILT_RATIO * hz / sr).min(1.0)
    }

    /// Kellet's published pinking filter, the refined one: white through
    /// seven one-poles summed, designed at 44.1 kHz.
    fn pink(&mut self, white: f64) -> f64 {
        let b = &mut self.pink;
        b[0] = 0.998_86 * b[0] + white * 0.055_517_9;
        b[1] = 0.993_32 * b[1] + white * 0.075_075_9;
        b[2] = 0.969_00 * b[2] + white * 0.153_852;
        b[3] = 0.866_50 * b[3] + white * 0.310_485_6;
        b[4] = 0.550_00 * b[4] + white * 0.532_952_2;
        b[5] = -0.761_6 * b[5] - white * 0.016_898;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.536_2;
        b[6] = white * 0.115_926;
        out * 0.11
    }
}
