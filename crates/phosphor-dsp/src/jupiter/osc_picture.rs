//! The Jupiter-8's oscillator pictures: VCO-1 and VCO-2 played through the
//! voice's own `JupiterVco`, at their wave switches and the shared pulse
//! width, VCO-2 restarted by VCO-1 when sync is on — see
//! [`crate::osc_picture`].

use super::{
    discrete_label, selector, tune_cents, JupiterVco, P_PW, P_SYNC, P_TUNE, P_VCO1_LEVEL, P_VCO1_WAVE, P_VCO2_LEVEL,
    P_VCO2_WAVE,
};
use crate::osc_picture::{noise, pulse_words, sync_ratio, OscPicture, RATE};

/// The switches' fourth position: a square on VCO-1, noise on VCO-2.
const SQUARE: u8 = 3;
const NOISE: u8 = 3;
/// Either switch's pulse, whose width the PW slider sets.
const PULSE: u8 = 2;

/// VCO `osc` (0 for VCO-1, 1 for VCO-2) as the panel sets it, the LFO and
/// cross modulation at rest.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let at = |i: usize| params.get(i).copied().unwrap_or(0.0);
    let second = osc >= 1;
    let (wave_at, level_at) = if second { (P_VCO2_WAVE, P_VCO2_LEVEL) } else { (P_VCO1_WAVE, P_VCO1_LEVEL) };
    let wave = selector(at(wave_at), 4) as u8;
    let width = f64::from(at(P_PW));
    let noisy = second && wave == NOISE;
    let synced = second && !noisy && selector(at(P_SYNC), 2) == 1;
    let mut words = match wave {
        PULSE => pulse_words(width.clamp(0.05, 0.95)),
        // VCO-1's fourth position, which the panel abbreviates.
        SQUARE if !second => "square".into(),
        _ => discrete_label(wave_at, at(wave_at)).unwrap_or("").to_lowercase(),
    };
    if synced {
        words.push_str(" \u{b7} sync");
    }
    let (mut master, mut vco) = (JupiterVco::new(), JupiterVco::new());
    master.set_freq(1.0, RATE);
    let ratio = if synced { sync_ratio((tune_cents(f64::from(at(P_TUNE))) / 1200.0).exp2()) } else { 1.0 };
    vco.set_freq(ratio, RATE);
    let mut i = 0;
    let tick = move || {
        i += 1;
        if noisy {
            return noise(i);
        }
        let wrapped = master.advance();
        vco.advance();
        if synced && wrapped {
            vco.sync_to(master.phase, master.dt);
        }
        vco.value(wave, width)
    };
    OscPicture::play(tick, words, at(level_at) > 0.0, synced)
}

#[cfg(test)]
mod tests {
    use super::super::PARAM_DEFAULTS;
    use super::*;
    use crate::switch::knob_for;

    /// Each switch position draws its wave: a triangle peaks mid-cycle, the
    /// pulse is high for its width, VCO-2's fourth position is noise.
    #[test]
    fn the_switches_pick_the_waves() {
        let mut p = PARAM_DEFAULTS.to_vec();
        p[P_SYNC] = knob_for(0, 2);
        p[P_VCO1_WAVE] = knob_for(0, 4);
        let tri = osc_picture(&p, 0);
        assert_eq!(tri.words, "tri");
        assert!(tri.level(0.0).abs() > 0.9 && tri.level(0.125).abs() < 0.1, "a triangle swings through the middle");
        p[P_VCO1_WAVE] = knob_for(2, 4);
        p[P_PW] = 0.25;
        let pulse = osc_picture(&p, 0);
        let high = (0..1000).filter(|i| pulse.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        assert!((high - 0.25).abs() < 0.02, "{high}");
        assert_eq!(pulse.words, "pulse 25%");
        p[P_VCO2_WAVE] = knob_for(3, 4);
        let noise = osc_picture(&p, 1);
        assert_eq!(noise.words, "noise");
        assert!(!noise.synced);
    }

    /// NEG SYNC, the default patch: VCO-2 a fifth up, restarted by VCO-1.
    #[test]
    fn sync_is_drawn_on_vco_two() {
        let p = PARAM_DEFAULTS.to_vec();
        let pic = osc_picture(&p, 1);
        assert!(pic.synced, "{}", pic.words);
        assert!(pic.words.ends_with("sync"));
        assert!(!osc_picture(&p, 0).synced);
    }
}
