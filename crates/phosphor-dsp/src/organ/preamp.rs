//! The preamp: the expression pedal, the VOLUME tablet and the drive.
//!
//! The expression pedal (V: service manual) turns the whole organ down as it
//! closes, and the bass less than the rest — a capacitor in series with the
//! control keeps the low end up, because the ear loses the bass first as a
//! sound gets quieter. Here that is a gain with a first-order low shelf
//! under it turning at 150 Hz (E), the gains above and below it from
//! `curves::expression_gains` — the shelf's two asymptotes, so a tone near
//! the turn falls by something between the two. They glide over a few
//! milliseconds, so a pedal sent as steps does not zipper.
//!
//! The drive is the preamp's tubes pushed hard, as players push them on
//! purpose: a tanh curve with a little bias, so it bends one side of the
//! wave a little more than the other and adds even harmonics, run at twice
//! the rate so its harmonics do not fold back (E: no measurement of the
//! AO-28's transfer curve was found). Its knob is the gain into the curve,
//! and the level out is put back by the same amount, so the knob changes
//! the grit and not the loudness of a quiet passage. At the bottom of its
//! travel it is out of the circuit.

use crate::dc_block::DcBlock;
use crate::filter::OnePole;
use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::level::tanh_bounded;
use crate::oversample::Oversampler;

/// Where the bass compensation's shelf turns (E).
const BASS_SHELF_HZ: f64 = 150.0;

/// The tubes' bias, which makes the curve lopsided (E).
const BIAS: f64 = 0.2;

/// Where the coupling after the drive turns: low, because the pedals'
/// C1 is 32.7 Hz, and it loses 0.1 dB here.
const COUPLING_HZ: f64 = 5.0;

pub(crate) struct Preamp {
    treble: Smoother,
    bass: Smoother,
    glide: f64,
    shelf: OnePole,
    shelf_a: f64,
    oversampler: Oversampler,
    /// The curve's slope where the bias sits, so a quiet signal comes out
    /// of the drive at the level it went in.
    slope: f64,
    /// The coupling the driven tubes leave through. A lopsided curve leaves
    /// an offset — 7% of Hard Rock's level, held — that the stage after a
    /// real tube never passes on; with the drive out of the circuit there is
    /// none, and the organ is untouched.
    coupling: DcBlock,
    coupling_pole: f64,
}

impl Preamp {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let h = 1.0e-6;
        let mut preamp = Self {
            treble: Smoother::default(),
            bass: Smoother::default(),
            glide: 1.0 - (-1.0 / (SMOOTH_SECONDS * sample_rate)).exp(),
            shelf: OnePole::default(),
            shelf_a: OnePole::coefficient(BASS_SHELF_HZ, sample_rate),
            oversampler: Oversampler::new(),
            slope: (tanh_bounded(BIAS + h) - tanh_bounded(BIAS - h)) / (2.0 * h),
            coupling: DcBlock::new(),
            coupling_pole: DcBlock::coefficient(COUPLING_HZ, sample_rate),
        };
        preamp.snap((1.0, 1.0));
        preamp
    }

    /// Where the pedal and the tablet are this block: the gains glide there.
    pub(crate) fn set_expression(&mut self, (treble, bass): (f64, f64)) {
        self.treble.target = treble;
        self.bass.target = bass;
    }

    /// The pedal where it is, at once, and nothing left in the filters: a
    /// render from the top.
    pub(crate) fn snap(&mut self, (treble, bass): (f64, f64)) {
        self.treble.snap(treble);
        self.bass.snap(bass);
        self.shelf.reset();
        self.oversampler.clear();
        self.coupling.reset();
    }

    /// One sample through the expression, then the drive at `drive` times
    /// into the curve (`None`: out of the circuit).
    /// Whether every filter in it is empty: silence in is silence out,
    /// whatever the pedal and the drive do.
    pub(crate) fn is_silent(&self) -> bool {
        self.shelf.is_silent() && self.oversampler.is_silent() && self.coupling.is_silent()
    }

    /// `frames` samples of silence: the pedal's glide goes on exactly as
    /// [`Self::play`] moves it.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.treble.advance(self.glide);
            self.bass.advance(self.glide);
        }
    }

    #[inline]
    pub(crate) fn play(&mut self, x: f64, drive: Option<f64>) -> f64 {
        let treble = self.treble.advance(self.glide);
        let bass = self.bass.advance(self.glide);
        let low = self.shelf.low(x, self.shelf_a);
        self.shelf.let_go(x);
        let pedalled = treble * x + (bass - treble) * low;
        let Some(into) = drive else {
            // Out of the circuit, the coupling holds nothing to give back
            // when the drive comes in again.
            self.coupling.reset();
            return pedalled;
        };
        let out = 1.0 / (into * self.slope);
        let curve = |v: f64| (tanh_bounded(into * v + BIAS) - tanh_bounded(BIAS)) * out;
        let (a, b) = self.oversampler.upsample(pedalled);
        let driven = self.oversampler.downsample(curve(a), curve(b));
        let out = self.coupling.tick(driven, self.coupling_pole);
        self.coupling.let_go(driven);
        out
    }
}
