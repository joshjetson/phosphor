//! The Odyssey's oscillator pictures: VCO-1 and VCO-2 played through the
//! voice's own `OdysseyVco`, the mixer's saw/pulse switch picking which of
//! its two outputs is drawn, VCO-2 restarted by VCO-1 when sync is on — see
//! [`crate::osc_picture`].

use super::{
    fine_cents, pulse_width, selector, tune_cents, OdysseyVco, P_SYNC, P_VCO1_FINE, P_VCO1_FREQ, P_VCO1_LEVEL, P_VCO1_PW,
    P_VCO1_WAVE, P_VCO2_FINE, P_VCO2_FREQ, P_VCO2_LEVEL, P_VCO2_PW, P_VCO2_WAVE,
};
use crate::osc_picture::{pulse_words, sync_ratio, OscPicture, RATE};

/// VCO `osc` (0 for VCO-1, 1 for VCO-2) as the panel sets it, the
/// modulation at rest.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let f = |i: usize| f64::from(params.get(i).copied().unwrap_or(0.0));
    let on = |i: usize| selector(params.get(i).copied().unwrap_or(0.0), 2) == 1;
    let second = osc >= 1;
    let (pw_at, wave_at, level_at) =
        if second { (P_VCO2_PW, P_VCO2_WAVE, P_VCO2_LEVEL) } else { (P_VCO1_PW, P_VCO1_WAVE, P_VCO1_LEVEL) };
    let width = pulse_width(f(pw_at));
    let pulse = on(wave_at);
    let synced = second && on(P_SYNC);
    let mut words = if pulse { pulse_words(width) } else { "saw".to_string() };
    if synced {
        words.push_str(" \u{b7} sync");
    }
    // VCO-2 against VCO-1, in the voice's own cents.
    let cents = tune_cents(f(P_VCO2_FREQ)) + fine_cents(f(P_VCO2_FINE)) - tune_cents(f(P_VCO1_FREQ)) - fine_cents(f(P_VCO1_FINE));
    let (mut master, mut vco) = (OdysseyVco::new(), OdysseyVco::new());
    master.set_freq(1.0, RATE);
    vco.set_freq(if synced { sync_ratio((cents / 1200.0).exp2()) } else { 1.0 }, RATE);
    let tick = move || {
        if synced && master.tick(width).2 {
            vco.reset_phase();
        }
        let (saw, square, _) = vco.tick(width);
        if pulse { square } else { saw }
    };
    OscPicture::play(tick, words, f(level_at) > 0.0, synced)
}

#[cfg(test)]
mod tests {
    use super::super::PARAM_DEFAULTS;
    use super::*;
    use crate::switch::knob_for;

    /// The mixer's switch picks the saw or the pulse, the slider its width.
    #[test]
    fn the_switch_picks_the_wave() {
        let mut p = PARAM_DEFAULTS.to_vec();
        p[P_VCO1_WAVE] = knob_for(0, 2);
        assert_eq!(osc_picture(&p, 0).words, "saw");
        p[P_VCO1_WAVE] = knob_for(1, 2);
        p[P_VCO1_PW] = 1.0;
        let pic = osc_picture(&p, 0);
        let high = (0..1000).filter(|i| pic.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        assert!((high - pulse_width(1.0)).abs() < 0.02, "{high}");
    }

    /// With sync on, VCO-2 a fifth up is restarted by VCO-1: the picture is
    /// two of VCO-1's cycles, the restart marked between them.
    #[test]
    fn sync_restarts_vco_two() {
        let mut p = PARAM_DEFAULTS.to_vec();
        p[P_VCO2_WAVE] = knob_for(0, 2);
        p[P_SYNC] = knob_for(1, 2);
        p[P_VCO2_FREQ] = p[P_VCO1_FREQ] + (700.0 / super::super::TUNE_CENTS) as f32;
        let pic = osc_picture(&p, 1);
        assert!(pic.synced && pic.words.ends_with("sync"));
        assert_eq!(pic.restarts().count(), 1);
        // The slave's saw climbs from the bottom again at the restart.
        assert!(pic.level(0.505) < pic.level(0.49) - 0.5, "{} {}", pic.level(0.49), pic.level(0.505));
        assert!(!osc_picture(&p, 0).synced, "VCO-1 is the master");
    }
}
