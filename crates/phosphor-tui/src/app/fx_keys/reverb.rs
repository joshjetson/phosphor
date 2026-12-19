//! Keys → the reverb's panel: how each of its knobs moves.

use super::*;

use phosphor_dsp::fx::reverb::{
    natural_param as reverb_param, Algorithm, PARAM_ALGORITHM, PARAM_DAMP_HZ, PARAM_DECAY_S, PARAM_EARLY,
    PARAM_LOW_CUT_HZ, PARAM_MOD_RATE_HZ, PARAM_PREDELAY_MS, PARAM_SIZE,
};

impl App {
    /// Turn the reverb control under the cursor.
    ///
    /// Every control moves in its own unit and by its own law: times move
    /// geometrically because the ear does, frequencies walk the ISO
    /// sixth-octave centres so the readout is a number a manual would print,
    /// `size` moves in the 5% steps the geometry crossfade is quantised to,
    /// and percentages move in whole points.
    pub(super) fn adjust_reverb_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(params) = self.fx_params() else { return };
        let algorithm = crate::ui::fx::reverb_algorithm(params);
        if !algorithm.uses(control) {
            self.status_message = Some((
                format!("{} has no {} control", algorithm.label(), reverb_param(control).map_or("", |p| p.name)),
                std::time::Instant::now(),
            ));
            return;
        }
        let current = params.get(control).copied().unwrap_or(0.0);
        let step = f64::from(delta);

        let next = match control {
            PARAM_ALGORITHM => step_list(current, delta, Algorithm::ALL.len()),
            PARAM_PREDELAY_MS => current + delta as f32 * if coarse { 10.0 } else { 1.0 },
            // Times geometrically: a tenth of a second matters at 0.5 s and
            // is invisible at 12.
            PARAM_DECAY_S | PARAM_MOD_RATE_HZ => {
                let factor = if coarse { 1.5f64 } else { 1.08 };
                (f64::from(current) * factor.powf(step)) as f32
            }
            // The morph's own quantum, so one press is exactly one crossfade
            // rather than a fraction of one that does nothing.
            PARAM_SIZE => current + delta as f32 * if coarse { 0.25 } else { 0.05 },
            PARAM_DAMP_HZ | PARAM_LOW_CUT_HZ => iso_step(current, delta, coarse),
            _ => current + delta as f32 * if coarse { 10.0 } else { 1.0 },
        };
        let next = match reverb_param(control) {
            Some(info) => next.clamp(info.min, info.max),
            None => next,
        };

        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        self.set_fx_param(track, slot, control, next);
        if control == PARAM_ALGORITHM {
            self.follow_algorithm_with_early(track, slot, algorithm, next);
        }
    }

    /// Move the early-reflection level to what the incoming algorithm wants —
    /// but only if the player has not set it themselves.
    ///
    /// A bare eight-line hall emits nothing at all for its first 125 ms,
    /// because that is its shortest delay line; a plate's whole identity is
    /// having no early reflections at all. One control cannot default to both,
    /// and a control whose *value* changed behind the algorithm selector
    /// would be a control that lies about what it is set to. So this moves it
    /// visibly, on screen, in the same keystroke, and only from the outgoing
    /// algorithm's own suggestion — the moment a player touches `early`, the
    /// algorithm knob stops touching it back.
    fn follow_algorithm_with_early(&mut self, track: usize, slot: usize, was: Algorithm, now: f32) {
        let wanted = Algorithm::from_index(now.round().max(0.0) as usize);
        if wanted == was {
            return;
        }
        let Some(params) = self.fx_params() else { return };
        let early = params.get(PARAM_EARLY).copied().unwrap_or(0.0);
        if (early - was.suggested_early()).abs() > 0.5 {
            return;
        }
        self.set_fx_param(track, slot, PARAM_EARLY, wanted.suggested_early());
    }
}
