//! Typing a value into a control: Enter on a face, or Enter on a control
//! already held on the instrument panel.
//!
//! What is typed is read the way the control reads — see
//! [`phosphor_app::device::typed`]. A knob whose taper is the instrument's
//! own is set by finding the position whose reading is nearest what was
//! typed, so every instrument's units work without a second copy of its
//! tapers; a selector steps to its choice through the panel's own keys, so
//! whatever a step brings with it — a whole patch, a compressor's character
//! — comes with a typed choice too.

use super::*;

use phosphor_app::device::typed::{number, pick};
use phosphor_app::state::{FxType, FxView, InputModalKind};

/// How many positions along a knob's travel a typed number is matched
/// against: finer than any reading prints.
const POSITIONS: usize = 1000;

impl App {
    /// Ask for a value for the control under the cursor, its reading now
    /// offered as the answer Enter keeps.
    pub(crate) fn ask_control_value(&mut self) {
        let Some(reading) = self.reading_here() else {
            self.flash("this one turns with the keys \u{00b7} nothing to type");
            return;
        };
        self.nav.input_modal.open_named(InputModalKind::ControlValue, &reading);
    }

    /// The control under the cursor as it reads now.
    fn reading_here(&self) -> Option<String> {
        if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            let view = self.nav.panel()?;
            let index = self.nav.clip_view.synth_param_cursor;
            return Some(
                crate::ui::selector_label(&self.nav, Some(view.instrument), view.params, index)
                    .unwrap_or_else(|| crate::ui::value_text(Some(view.instrument), view.params, index, view.plugin)),
            );
        }
        let index = self.typed_fx_param()?;
        let fx = self.nav.current_track()?.fx_chain.get(self.nav.clip_view.fx.slot?)?;
        let value = fx.params.get(index).copied()?;
        crate::ui::fx::row_reading(&self.nav, fx, index, value).or_else(|| Some(crate::ui::fx::trim_number(value)))
    }

    /// The parameter a typed value goes to on the open effect: the face's
    /// knob on the EQ's face, the cursor's row otherwise. `None` on a row
    /// that picks a track rather than holding a value.
    fn typed_fx_param(&self) -> Option<usize> {
        if self.open_fx_type() == Some(FxType::Eq) && self.nav.face_here().is_some() {
            let view = &self.nav.clip_view.fx;
            return match view.face_knob {
                0 => None,
                7 => Some(phosphor_dsp::fx::eq::PARAM_COUNT - 1),
                knob => Some(view.band.min(FxView::TRIM - 1) * FxView::CONTROLS + knob - 1),
            };
        }
        self.fx_param_here()
    }

    /// The value typed for the control under the cursor.
    pub(crate) fn control_value_typed(&mut self, text: &str) {
        let landed = if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            self.type_synth_value(text)
        } else {
            self.type_fx_value(text)
        };
        if !landed {
            self.flash(format!("no {text} here \u{00b7} type a value it can read"));
        }
    }

    fn type_synth_value(&mut self, text: &str) -> bool {
        let Some(view) = self.nav.panel() else { return false };
        let (instrument, plugin) = (view.instrument, view.plugin);
        let index = self.nav.clip_view.synth_param_cursor;
        let mut params = view.params.to_vec();
        let positions: Vec<f32> = phosphor_app::discrete::played_positions(instrument, index)
            .unwrap_or_else(|| (0..=POSITIONS).map(|i| i as f32 / POSITIONS as f32).collect());
        let readings: Vec<(f32, String)> = positions
            .into_iter()
            .map(|at| {
                params[index] = at;
                let reading = crate::ui::selector_label(&self.nav, Some(instrument), &params, index)
                    .unwrap_or_else(|| crate::ui::value_text(Some(instrument), &params, index, plugin));
                (at, reading)
            })
            .collect();
        let Some(value) = pick(text, readings.into_iter()) else { return false };
        self.nav.set_synth_param(index, value);
        self.send_panel_param(index);
        true
    }

    fn type_fx_value(&mut self, text: &str) -> bool {
        let Some(fx_type) = self.open_fx_type() else { return false };
        let Some(index) = self.typed_fx_param() else { return false };
        let Some(info) = phosphor_app::fx::param_info(fx_type, index) else { return false };
        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        // A control with a unit takes the number as typed, in its unit.
        if !info.unit.is_empty() {
            let Some(typed) = number(text) else { return false };
            let value = match (typed.seconds, info.unit) {
                (Some(per), "ms") => typed.value * per * 1000.0,
                (Some(per), "s") => typed.value * per,
                _ => typed.value,
            };
            self.set_fx_param(track, slot, index, (value as f32).clamp(info.min, info.max));
            return true;
        }
        // A counted control — a type, a mode, a switch — steps to its
        // choice through its own keys, carrying whatever a step carries.
        let Some(fx) = self.nav.current_track().and_then(|t| t.fx_chain.get(slot)) else { return false };
        let choices = (info.min.round() as i32..=info.max.round() as i32).map(|v| {
            let reading = match fx_type {
                FxType::Eq => self.eq_reading(index, v as f32),
                _ => crate::ui::fx::row_reading(&self.nav, fx, index, v as f32).unwrap_or_default(),
            };
            (v as f32, reading)
        });
        let Some(target) = pick(text, choices.collect::<Vec<_>>().into_iter()) else { return false };
        let current = fx.params.get(index).copied().unwrap_or(0.0).round() as i32;
        let steps = target as i32 - current;
        for _ in 0..steps.unsigned_abs() {
            if fx_type == FxType::Eq {
                self.adjust_fx_control(steps.signum(), false);
            } else {
                self.adjust_fx_row(steps.signum(), false);
            }
        }
        true
    }

    /// How an EQ's counted control reads at `value`: a band type's name, or
    /// its on switch.
    fn eq_reading(&self, index: usize, value: f32) -> String {
        if index.is_multiple_of(FxView::CONTROLS) {
            phosphor_dsp::fx::eq::BandType::from_index(value as usize).short_name().to_string()
        } else if value >= 0.5 {
            "on".into()
        } else {
            "off".into()
        }
    }
}
