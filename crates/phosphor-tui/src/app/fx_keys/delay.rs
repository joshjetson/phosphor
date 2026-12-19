//! Keys → the delay's panel: how each of its knobs moves, and the clock
//! switch that carries the time over.

use super::*;

use phosphor_dsp::fx::delay::{
    natural_param as delay_param, nearest_division, synced_seconds, uses as delay_uses, Mode as DelayMode, Routing,
    TimeMode, HEAD_SETS, PARAM_DIVISION, PARAM_FREEZE, PARAM_HEADS, PARAM_HIGH_CUT_HZ as DELAY_HIGH_CUT,
    PARAM_LOW_CUT_HZ as DELAY_LOW_CUT, PARAM_MODE as DELAY_MODE, PARAM_ROUTING, PARAM_SYNC, PARAM_TIME_MODE,
    PARAM_TIME_MS, SYNC_COUNT,
};

/// How far one press moves the free-running time, and how far a shifted one
/// does — as a *ratio*, so the step is a musically equal one at both ends of a
/// range that spans five thousand to one.
const TIME_FINE: f32 = 1.015;
const TIME_COARSE: f32 = 1.15;

impl App {
    /// Turn the delay control under the cursor.
    ///
    /// Every control moves in its own unit and by its own law: the counted
    /// ones step through their own lists, the free time moves by a *ratio* so
    /// that a press is worth the same musically at 2 ms as at 2 s, frequencies
    /// walk the ISO sixth-octave centres, and percentages move in whole
    /// points.
    pub(super) fn adjust_delay_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(params) = self.fx_params() else { return };
        if !delay_uses(params, control) {
            let why = crate::ui::fx::delay_why_not(params, control);
            self.status_message = Some((why, std::time::Instant::now()));
            return;
        }
        let params = params.to_vec();
        let current = params.get(control).copied().unwrap_or(0.0);

        let next = match control {
            DELAY_MODE => step_list(current, delta, DelayMode::ALL.len()),
            PARAM_ROUTING => step_list(current, delta, Routing::ALL.len()),
            PARAM_TIME_MODE => step_list(current, delta, TimeMode::ALL.len()),
            PARAM_HEADS => step_list(current, delta, HEAD_SETS.len()),
            PARAM_DIVISION => step_list(current, delta, SYNC_COUNT),
            // The two switches turn rather than toggle: right is on, which is
            // the same thing `h`/`l` does to every other control on the panel.
            PARAM_SYNC | PARAM_FREEZE => f32::from(delta > 0),
            PARAM_TIME_MS => {
                let factor = if coarse { TIME_COARSE } else { TIME_FINE };
                if delta > 0 { current * factor } else { current / factor }
            }
            DELAY_LOW_CUT | DELAY_HIGH_CUT => iso_step(current, delta, coarse),
            _ => current + delta as f32 * if coarse { 10.0 } else { 1.0 },
        };
        let next = match delay_param(control) {
            Some(info) => next.clamp(info.min, info.max),
            None => next,
        };

        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        self.set_fx_param(track, slot, control, next);
        if control == PARAM_SYNC {
            self.carry_the_delay_time_over(track, slot, &params, next >= 0.5);
        }
    }

    /// **Switching the clock carries the current time over.**
    ///
    /// Most plugins keep two hidden values and jump between them, which is a
    /// mouse affordance — you can see both at once. In a terminal you cannot,
    /// so the switch writes whichever half was not being used to match the one
    /// that was. It also enables the workflow the switch is actually for:
    /// dial the delay in by ear, then lock it to the grid.
    fn carry_the_delay_time_over(&mut self, track: usize, slot: usize, before: &[f32], now_synced: bool) {
        let bpm = f64::from(self.nav.tempo_bpm);
        if now_synced {
            // Free-running to synced: land on the division nearest the time
            // that was dialled in.
            let seconds = f64::from(before.get(PARAM_TIME_MS).copied().unwrap_or(0.0)) / 1000.0;
            let division = nearest_division(seconds, bpm);
            self.set_fx_param(track, slot, PARAM_DIVISION, division as f32);
            let (landed, _) = synced_seconds(division, bpm);
            self.status_message = Some((
                format!(
                    "synced: {:.0} ms \u{2192} {} ({:.0} ms)",
                    seconds * 1000.0,
                    phosphor_dsp::fx::delay::SYNC_LABELS[division],
                    landed * 1000.0
                ),
                std::time::Instant::now(),
            ));
        } else {
            // Synced to free-running: keep the milliseconds it was at.
            let division = before.get(PARAM_DIVISION).copied().unwrap_or(0.0).round().max(0.0) as usize;
            let (seconds, _) = synced_seconds(division, bpm);
            let ms = (seconds * 1000.0) as f32;
            self.set_fx_param(track, slot, PARAM_TIME_MS, ms);
            self.status_message = Some((
                format!("free: {ms:.0} ms, carried over from {}", phosphor_dsp::fx::delay::SYNC_LABELS[division]),
                std::time::Instant::now(),
            ));
        }
    }
}
