//! The phosphor synth's oscillator pictures: each of its four oscillators
//! played through its own `Osc` at its own shape, the panel's pulse width
//! and its table position, as [`crate::osc_picture`] describes.

use super::{
    pulse_width_from, selector, wave_bank, DMode, Osc, Shape, P_A_WAVE, P_D_MODE, P_OSC_STRIDE, P_PULSE_WIDTH,
    SHAPE_COUNT, SHAPE_LABELS,
};
use crate::osc_picture::{pulse_words, OscPicture, RATE};

/// Oscillator `osc` (0 to 3, A to D) as the panel has it. The sequencer
/// and the matrix are left at rest: the picture is the knobs'.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let at = |i: usize| params.get(i).copied().unwrap_or(0.0);
    let osc = osc.min(3);
    let base = P_A_WAVE + osc * P_OSC_STRIDE;
    let step = selector(at(base), SHAPE_COUNT);
    let shape = Shape::from_index(step);
    let width = pulse_width_from(f64::from(at(P_PULSE_WIDTH)));
    let table = f64::from(at(base + 1));
    let words = match shape {
        Shape::Pulse => pulse_words(width),
        _ => SHAPE_LABELS[step].to_string(),
    };
    // D taken off to the matrix is not in the mix.
    let sounding = osc < 3 || DMode::from_index(selector(at(P_D_MODE), 3)) == DMode::Audio;
    let heard = at(base + 4) > 0.0 && sounding;
    let bank = wave_bank();
    let mut voice = Osc::new(0x2545_F491);
    OscPicture::play(|| voice.tick(shape, 1.0, RATE, width, table, bank), words, heard, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switch::knob_for;

    fn panel(shape: Shape) -> Vec<f32> {
        let mut p = super::super::PARAM_DEFAULTS.to_vec();
        p[P_A_WAVE] = knob_for(shape as usize, SHAPE_COUNT);
        p[P_A_WAVE + 4] = 1.0;
        p
    }

    /// Each shape draws itself: a saw's one drop a cycle, a pulse high for
    /// its width, a triangle's peak in the middle of its cycle, a sine
    /// smooth, noise the same twice.
    #[test]
    fn each_shape_is_its_own_wave() {
        let saw = osc_picture(&panel(Shape::Saw), 0);
        assert_eq!(saw.words, "saw");
        assert!(saw.level(0.2) < saw.level(0.45) && saw.level(0.55) < 0.0, "a rising saw that drops at the cycle's end");

        let mut p = panel(Shape::Pulse);
        p[P_PULSE_WIDTH] = 0.5;
        let pulse = osc_picture(&p, 0);
        let high = (0..1000).filter(|i| pulse.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        let want = pulse_width_from(0.5);
        assert!((high - want).abs() < 0.02, "high {high}, width {want}");
        assert!(pulse.words.starts_with("pulse"));

        let tri = osc_picture(&panel(Shape::Triangle), 0);
        assert!(tri.level(0.25) > 0.9, "a triangle peaks half way through its cycle: {}", tri.level(0.25));
        let sine = osc_picture(&panel(Shape::Sine), 0);
        assert!((sine.level(0.125) - 1.0).abs() < 0.05, "a sine peaks a quarter of the way through");

        let noise = osc_picture(&panel(Shape::Noise), 0);
        assert_eq!(noise, osc_picture(&panel(Shape::Noise), 0), "noise draws the same each time");
        assert_eq!(osc_picture(&panel(Shape::Table), 0).words, "table");
    }

    /// An oscillator at no level, or D taken off to the matrix, is drawn
    /// but not heard.
    #[test]
    fn a_silent_oscillator_says_so() {
        let mut p = panel(Shape::Saw);
        assert!(osc_picture(&p, 0).heard);
        p[P_A_WAVE + 4] = 0.0;
        assert!(!osc_picture(&p, 0).heard);
        let mut p = panel(Shape::Saw);
        p[P_A_WAVE + 3 * P_OSC_STRIDE + 4] = 1.0;
        p[P_D_MODE] = knob_for(1, 3);
        assert!(!osc_picture(&p, 3).heard);
    }
}
