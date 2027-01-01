//! The Little Phatty's oscillator pictures: each oscillator's wave knob
//! played through the voice's own `Trapezoid` at its morph position, and
//! oscillator 2 restarted by oscillator 1 when sync is on, as the voice
//! does — see [`crate::osc_picture`].

use super::{panel, Shape, Trapezoid, OCTAVE_FEET};
use crate::osc_picture::{pulse_words, sync_ratio, OscPicture, STEP};

/// Oscillator `osc` (0 or 1) as the panel sets it, the modulation at rest.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let p = panel(params);
    let second = osc >= 1;
    let (wave, level) = if second { (p.o2_wave, p.o2_level) } else { (p.o1_wave, p.o1_level) };
    let synced = second && p.sync;
    let shape = Shape::at(wave);
    let mut words = morph_words(wave, &shape);
    if synced {
        words.push_str(" \u{b7} sync");
    }
    // Oscillator 2 against oscillator 1: their footages and its frequency knob.
    let feet = |i: usize| OCTAVE_FEET[i.min(OCTAVE_FEET.len() - 1)];
    let ratio = sync_ratio(feet(p.o2_oct) / feet(p.o1_oct) * (p.o2_detune / 12.0).exp2());
    let (mut master, mut vco) = (Trapezoid::new(), Trapezoid::new());
    let tick = move || {
        if !synced {
            return vco.tick(STEP, &shape, None);
        }
        // Read before the tick, as the voice reads it.
        let sync_at = (master.phase + STEP >= 1.0).then(|| (1.0 - master.phase) / STEP);
        master.tick(STEP, &shape, None);
        vco.tick(STEP * ratio, &shape, sync_at)
    };
    OscPicture::play(tick, words, level > 0.0, synced)
}

/// Where the wave knob is on its legend, triangle · sawtooth · square ·
/// pulse, in words: the shape it sits on, the two it is between, or in the
/// last third the pulse's width.
fn morph_words(wave: f64, shape: &Shape) -> String {
    const NEAR: f64 = 0.03;
    let third = 1.0 / 3.0;
    match wave {
        w if w < NEAR => "tri".into(),
        w if (w - third).abs() < NEAR => "saw".into(),
        w if (w - 2.0 * third).abs() < NEAR => "square".into(),
        w if w < third => "tri\u{2192}saw".into(),
        w if w < 2.0 * third => "saw\u{2192}square".into(),
        _ => pulse_words(shape.high),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PARAM_DEFAULTS, P_O1_WAVE, P_O2_WAVE, P_SYNC};
    use super::*;
    use crate::switch::knob_for;

    /// The four legend points: a triangle, a saw, a square, and the
    /// thinnest pulse at the end of the travel.
    #[test]
    fn the_wave_knob_draws_its_legend() {
        let mut p = PARAM_DEFAULTS.to_vec();
        p[P_SYNC] = knob_for(0, 2);
        let words = |p: &[f32]| osc_picture(p, 0).words;
        p[P_O1_WAVE] = 0.0;
        assert_eq!(words(&p), "tri");
        p[P_O1_WAVE] = 1.0 / 3.0;
        assert_eq!(words(&p), "saw");
        p[P_O1_WAVE] = 2.0 / 3.0;
        let square = osc_picture(&p, 0);
        assert_eq!(square.words, "square");
        let high = (0..1000).filter(|i| square.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        assert!((high - 0.5).abs() < 0.02, "{high}");
        p[P_O1_WAVE] = 1.0;
        assert_eq!(words(&p), "pulse 5%");
    }

    /// Sync is oscillator 2's, restarted by oscillator 1.
    #[test]
    fn sync_is_drawn_on_oscillator_two() {
        let mut p = PARAM_DEFAULTS.to_vec();
        p[P_SYNC] = knob_for(1, 2);
        p[P_O2_WAVE] = 1.0 / 3.0;
        let pic = osc_picture(&p, 1);
        assert!(pic.synced && pic.words.ends_with("sync"));
        assert!(!osc_picture(&p, 0).synced);
    }
}
