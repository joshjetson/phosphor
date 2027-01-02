//! The TEO-5's oscillator pictures: each oscillator's mix of triangle, saw
//! and pulse played through the voice's own `Osc`, and oscillator 1 bent by
//! oscillator 2's triangle (through-zero FM) and restarted by it (sync), as
//! the voice does — see [`crate::osc_picture`].

use super::{Osc, OscPanel, Panel, Waveset, DUTY_MIN, PARAM_COUNT, X_MOD_INDEX};
use crate::osc_picture::{pulse_words, sync_ratio, OscPicture, STEP};

/// Oscillator `osc` (0 or 1) as the program sets it, the matrix at rest.
#[must_use]
pub fn osc_picture(params: &[f32], osc: usize) -> OscPicture {
    let mut full = [0.0; PARAM_COUNT];
    let n = params.len().min(PARAM_COUNT);
    full[..n].copy_from_slice(&params[..n]);
    let p = Panel::read(&full, 48_000.0);
    let first = osc == 0;
    let own = if first { p.o1 } else { p.o2 };
    let wave = Waveset { duty: own.wave.duty.clamp(DUTY_MIN, 1.0), ..own.wave };
    // Only oscillator 1 is modulated by the other: oscillator 2 is the
    // master of both the sync and the FM.
    let synced = first && p.sync;
    let index = if first { p.x_mod * X_MOD_INDEX } else { 0.0 };
    let mut words = wave_words(&wave);
    if index > 0.0 {
        words.push_str(" \u{b7} x-mod");
    }
    if synced {
        words.push_str(" \u{b7} sync");
    }
    let ratio = if first { sync_ratio(((pitch(&p.o1) - pitch(&p.o2)) / 12.0).exp2()) } else { 1.0 };
    let (mut master, mut vco) = (Osc::new(0.0), Osc::new(0.0));
    let master_wave = p.o2.wave;
    let tick = move || {
        if !first || (!synced && index == 0.0) {
            return vco.tick(STEP, &wave, None);
        }
        let sync_at = if synced { master.wraps_at(STEP) } else { None };
        master.tick(STEP, &master_wave, None);
        // "from Oscillator 2's triangle waveshape", switched in or not.
        let modulator = 1.0 - 4.0 * (master.phase - 0.5).abs();
        vco.tick((STEP * ratio * (1.0 + index * modulator)).clamp(-0.45, 0.45), &wave, sync_at)
    };
    OscPicture::play(tick, words, own.level > 0.0, synced)
}

/// An oscillator's pitch in semitones from the key it plays.
fn pitch(o: &OscPanel) -> f64 {
    o.semitones + o.cents / 100.0
}

/// The shapes switched on, joined: `tri+saw`, `pulse 30%`, or `off`.
fn wave_words(w: &Waveset) -> String {
    let mut parts: Vec<String> = Vec::new();
    if w.tri != 0.0 {
        parts.push("tri".into());
    }
    if w.saw != 0.0 {
        parts.push("saw".into());
    }
    if w.pulse != 0.0 {
        parts.push(pulse_words(w.duty));
    }
    if parts.is_empty() { "off".into() } else { parts.join("+") }
}

#[cfg(test)]
mod tests {
    use super::super::{P_O1_PULSE, P_O1_SAW, P_O1_TRI, P_O1_WIDTH, P_SYNC, P_XMOD};
    use super::*;

    fn panel() -> Vec<f32> {
        let mut p = super::super::params_for_program(0.0, 0.0).to_vec();
        p[P_SYNC] = 0.0;
        p[P_XMOD] = 0.0;
        p
    }

    /// The shape buttons mix: each alone draws its wave, together they sum,
    /// and the width knob sets the pulse's duty.
    #[test]
    fn the_shapes_mix() {
        let mut p = panel();
        p[P_O1_TRI] = 0.0;
        p[P_O1_SAW] = 1.0;
        p[P_O1_PULSE] = 0.0;
        let saw = osc_picture(&p, 0);
        assert_eq!(saw.words, "saw");
        assert!(saw.level(0.2) < saw.level(0.45), "a rising saw");
        // Both ends of the ramp reach the frame: an edge counted twice
        // would spike past one of them and squash the rest.
        let levels: Vec<f64> = (0..2000).map(|i| saw.level(f64::from(i) / 1999.0)).collect();
        let (low, high) = levels.iter().fold((0.0f64, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(low < -0.9 && high > 0.9, "a saw from {low} to {high}");
        p[P_O1_PULSE] = 1.0;
        assert!(osc_picture(&p, 0).words.starts_with("saw+"));
        p[P_O1_SAW] = 0.0;
        p[P_O1_WIDTH] = 0.5;
        let pulse = osc_picture(&p, 0);
        let duty = full_duty(&p);
        let high = (0..1000).filter(|i| pulse.level(f64::from(*i) / 1000.0) > 0.0).count() as f64 / 1000.0;
        assert!((high - duty).abs() < 0.03, "high {high}, duty {duty}");
        p[P_O1_PULSE] = 0.0;
        assert_eq!(osc_picture(&p, 0).words, "off");
    }

    fn full_duty(p: &[f32]) -> f64 {
        let mut full = [0.0; PARAM_COUNT];
        full.copy_from_slice(&p[..PARAM_COUNT]);
        Panel::read(&full, 48_000.0).o1.wave.duty
    }

    /// Sync and through-zero FM are oscillator 1's, both driven by
    /// oscillator 2.
    #[test]
    fn sync_and_fm_are_drawn_on_oscillator_one() {
        let mut p = panel();
        p[P_SYNC] = 1.0;
        p[P_XMOD] = 0.5;
        let one = osc_picture(&p, 0);
        assert!(one.synced && one.words.contains("x-mod") && one.words.ends_with("sync"), "{}", one.words);
        assert!(!osc_picture(&p, 1).synced);
    }
}
