//! The global levers the voices play by, read once a block: the master
//! levers, the PLAY levers, the sub oscillator's depths, touch response and
//! keyboard control.

use crate::knob::bipolar;
use crate::level::db_to_gain;
use crate::switch::selector;

use super::curves;
use super::panel::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Globals {
    /// Each channel's gain from the MIX lever.
    pub(super) mix: [f64; 2],
    /// Channel II's detune, semitones.
    pub(super) detune: f64,
    /// The fine PITCH knob, semitones.
    pub(super) tune: f64,
    /// The master BRILLIANCE lever, octaves on every corner.
    pub(super) brilliance: f64,
    /// Seconds a semitone of portamento, 0 for none; glissando steps it.
    pub(super) porta: f64,
    pub(super) gliss: bool,
    /// SUSTAIN mode II: the last released notes ring until the next strike.
    pub(super) sustain_two: bool,
    /// Which bend: 0 the ribbon, then a wheel's whole tone or octave.
    pub(super) bend_mode: usize,
    /// The DRIFT lever as a multiple of the modelled drift, 0..2.
    pub(super) drift: f64,
    /// The sub oscillator's depths: vibrato semitones, corner octaves,
    /// tremolo 0..1.
    pub(super) sub_vco: f64,
    pub(super) sub_vcf: f64,
    pub(super) sub_vca: f64,
    /// Touch response: the initial bend's depth in semitones at full
    /// velocity, and what pressure adds to the sub oscillator's vibrato and
    /// corner depths.
    pub(super) initial_bend: f64,
    pub(super) after_vco: f64,
    pub(super) after_vcf: f64,
    /// Keyboard control, −1..1: brilliance low and high, level low and high.
    pub(super) scale: [f64; 4],
}

impl Globals {
    pub(super) fn read(p: &[f32; PARAM_COUNT]) -> Self {
        let k = |index: usize| f64::from(p[index]);
        Self {
            mix: curves::mix_gains(k(P_MIX)),
            detune: bipolar(k(P_DETUNE)) * curves::DETUNE_CENTS / 100.0,
            tune: bipolar(k(P_TUNE)) * curves::TUNE_CENTS / 100.0,
            brilliance: bipolar(k(P_BRILLIANCE)) * curves::MASTER_BRILLIANCE_OCTAVES,
            porta: curves::porta_seconds_per_semitone(k(P_PORTA)),
            gliss: selector(p[P_GLIDE_MODE], 2) == 1,
            sustain_two: selector(p[P_SUSTAIN_MODE], 2) == 1,
            bend_mode: selector(p[P_BEND], curves::BEND_SEMITONES.len()),
            drift: 2.0 * k(P_DRIFT),
            sub_vco: curves::vibrato_semitones(k(P_SUB_VCO)),
            sub_vcf: curves::SUB_VCF_OCTAVES * k(P_SUB_VCF),
            sub_vca: k(P_SUB_VCA),
            initial_bend: curves::INITIAL_BEND_SEMITONES * k(P_INITIAL_BEND),
            after_vco: curves::vibrato_semitones(k(P_AFTER_VCO)),
            after_vcf: curves::SUB_VCF_OCTAVES * k(P_AFTER_VCF),
            scale: [P_SCALE_BR_LOW, P_SCALE_BR_HIGH, P_SCALE_LV_LOW, P_SCALE_LV_HIGH].map(|i| bipolar(k(i))),
        }
    }

    /// Keyboard brilliance in octaves and keyboard level as a gain, for
    /// `note`.
    pub(super) fn keyboard(&self, note: f64) -> (f64, f64) {
        let (low, high) = curves::scale_reach(note);
        let octaves = curves::SCALE_OCTAVES * (self.scale[0] * low + self.scale[1] * high);
        let db = curves::SCALE_DB * (self.scale[2] * low + self.scale[3] * high);
        (octaves, db_to_gain(db))
    }
}
