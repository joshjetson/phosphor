//! Keys → the limiter's panel: how each knob moves, and the style switch
//! that writes its release.
//!
//! The panel answers to the house grammar `fx_keys` holds once. What is
//! here is the step each control takes: the gain, the ceiling and the clip
//! in tenths of a decibel and whole ones under shift — on a limiter the gain
//! *is* the loudness, and half a decibel is an audible jump — and the
//! release geometrically, the compressor's law for a time.

use super::*;

use phosphor_dsp::fx::limiter::{natural_param, recall, PARAM_RELEASE, PARAM_STYLE, STYLES};

impl App {
    /// Turn the limiter control under the cursor.
    pub(super) fn adjust_limiter_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(info) = natural_param(control) else { return };
        let Some(params) = self.fx_params() else { return };
        let current = params.get(control).copied().unwrap_or(info.default);
        let next = match control {
            PARAM_STYLE => step_list(current, delta, STYLES.len()),
            // Times geometrically: ten milliseconds matter at 20 and are
            // nothing at 800.
            PARAM_RELEASE => {
                let factor = if coarse { 2.0f32 } else { 1.15 };
                if delta > 0 { current * factor } else { current / factor }
            }
            // Tenths, landing on them, so the readout never shows 0.29.
            _ => ((current * 10.0).round() + (delta * if coarse { 10 } else { 1 }) as f32) / 10.0,
        };
        let next = next.clamp(info.min, info.max);
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, control, next);
        if control == PARAM_STYLE && next != current {
            self.recall_limiter_style(slot, next as usize);
        }
    }

    /// Write a style's release, on both sides, folded into the undo step
    /// the switch's own turn began — as the compressor's character and the
    /// pitch shifter's sounds are recalled here rather than inside the
    /// effect, so one `set_parameter` is always one control.
    fn recall_limiter_style(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        for (control, (&now, &was)) in params.iter().zip(&before).enumerate() {
            if now != was {
                self.set_fx_param_here(slot, control, now);
            }
        }
        let style = &STYLES[index.min(STYLES.len() - 1)];
        self.flash(format!("style: {} \u{00b7} release {:.0} ms", style.name, style.release_ms));
    }
}
