//! The Prophet-6's oscillator pictures: each oscillator's morph played
//! through the voice's own trapezoid `Osc` at its shape and width, and
//! oscillator 1 restarted by oscillator 2 when sync is on, as the voice
//! does — see [`crate::osc_picture`].

use super::{panel, Osc, Shape, OSC2_LOW_DROP};
use crate::osc_picture::{pulse_words, sync_ratio, OscPicture, STEP};

/// Oscillator `osc` (0 or 1) as the panel sets it, the modulation at rest.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let p = panel(params);
    let first = osc == 0;
    let (at, duty, level) = if first { (p.osc1_shape, p.osc1_duty, p.osc1_level) } else { (p.osc2_shape, p.osc2_duty, p.osc2_level) };
    let synced = first && p.sync;
    let mut words = morph_words(at, duty);
    if synced {
        words.push_str(" \u{b7} sync");
    }
    // Oscillator 1 against its master, with both keyed to the same note:
    // oscillator 2's low switch drops it seven octaves.
    let low = if p.osc2_low { OSC2_LOW_DROP } else { 0.0 };
    let ratio = sync_ratio(((p.osc1_semitones - p.osc2_semitones) / 12.0 + low).exp2());
    let shape = Shape::at(at, duty);
    let (mut master, mut vco) = (Osc::new(0.0), Osc::new(0.0));
    let tick = move || {
        if !synced {
            return vco.tick(STEP, &shape, None);
        }
        let sync_at = master.wraps_at(STEP);
        master.tick(STEP, &shape, None);
        vco.tick(STEP * ratio, &shape, sync_at)
    };
    OscPicture::play(tick, words, level > 0.0, synced)
}

/// Where the shape knob is on its legend, triangle · sawtooth · pulse, in
/// words: the shape it sits on, or the two it is between.
fn morph_words(at: f64, duty: f64) -> String {
    const NEAR: f64 = 0.04;
    match at {
        a if a < NEAR => "tri".into(),
        a if (a - 0.5).abs() < NEAR => "saw".into(),
        a if a > 1.0 - NEAR => pulse_words(duty),
        a if a < 0.5 => "tri\u{2192}saw".into(),
        _ => "saw\u{2192}pulse".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{params_for_program, raw, P_OSC1_PW, P_OSC1_SHAPE, P_SYNC};
    use super::*;

    fn program() -> Vec<f32> {
        params_for_program(0.0, 0.0).to_vec()
    }

    fn knob(raw: f64, max: f64) -> f32 {
        (raw / max) as f32
    }

    /// The shape knob's three legend points draw a triangle, a saw and a
    /// pulse of the width knob's duty, and the stretch between is named for
    /// the two it morphs between.
    #[test]
    fn the_morph_draws_its_legend() {
        let mut p = program();
        p[P_SYNC] = 0.0;
        p[P_OSC1_SHAPE] = 0.0;
        let tri = osc_picture(&p, 0);
        assert_eq!(tri.words, "tri");
        p[P_OSC1_SHAPE] = knob(127.0, 254.0);
        assert_eq!(osc_picture(&p, 0).words, "saw");
        p[P_OSC1_SHAPE] = 1.0;
        p[P_OSC1_PW] = knob(60.0, 255.0);
        let pulse = osc_picture(&p, 0);
        let duty = raw::duty(60.0);
        assert!(pulse.words.starts_with("pulse"), "{}", pulse.words);
        let high = (0..1000).filter(|i| pulse.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        assert!((high - duty).abs() < 0.03, "high {high}, duty {duty}");
        p[P_OSC1_SHAPE] = knob(60.0, 254.0);
        assert_eq!(osc_picture(&p, 0).words, "tri\u{2192}saw");
    }

    /// Sync is oscillator 1's: restarted by oscillator 2, never the other
    /// way round.
    #[test]
    fn sync_is_drawn_on_oscillator_one() {
        let mut p = program();
        p[P_SYNC] = 1.0;
        assert!(osc_picture(&p, 0).synced);
        assert!(!osc_picture(&p, 1).synced);
    }
}
