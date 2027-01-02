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

    /// Enter on a typed value is the last word on it: the control it was
    /// typed into lets go, as a number field does in any DAW. A cell left
    /// held after its value was typed turned on the next `h`/`l` — 30 typed,
    /// `l` pressed, 31% — when the player was done with it. The status
    /// line's word on what landed stays.
    pub(crate) fn release_after_typing(&mut self) {
        use crate::state::TrackElement;
        self.nav.clip_view.synth_locked = false;
        let routing = matches!(self.nav.track_element, TrackElement::Pan | TrackElement::SendA | TrackElement::SendB);
        if routing {
            self.nav.element_locked = false;
        }
    }

    /// The control under the cursor as it reads now.
    pub(super) fn reading_here(&self) -> Option<String> {
        if let Some(registration) = self.organ_reading_here() {
            return Some(registration);
        }
        if self.on_instrument_panel() {
            let view = self.nav.panel()?;
            let index = self.nav.clip_view.synth_param_cursor;
            if self.nav.on_bank_row() {
                return phosphor_app::program_bank::bank_label(view.instrument, view.params);
            }
            return Some(
                crate::ui::selector_label(&self.nav, Some(view.instrument), view.params, index)
                    .unwrap_or_else(|| crate::ui::value_text(Some(view.instrument), view.params, index, view.plugin)),
            );
        }
        let index = self.fx_param_here()?;
        let fx = self.nav.fx_chain_here().get(self.nav.clip_view.fx.slot?)?;
        let value = fx.params.get(index).copied()?;
        crate::ui::fx::row_reading(&self.nav, fx, index, value).or_else(|| Some(crate::ui::fx::trim_number(value)))
    }

    /// Whether the value asked for is an instrument control's: on the
    /// `[inst]` tab, or in the narrow `[synth]` column, where the program
    /// menu's "pick bank" asks for a bank.
    fn on_instrument_panel(&self) -> bool {
        self.nav.clip_view.clip_tab == ClipTab::InstConfig || self.nav.panel_has_keys()
    }

    /// The value typed for the control under the cursor.
    pub(crate) fn control_value_typed(&mut self, text: &str) {
        // A typed value goes where it is put: a lane playing the control
        // is overridden first, so the value is not taken as a turn from
        // the lane's place — and given back if nothing was typed it reads.
        let param = self.typed_control_here();
        let track = self.nav.track_cursor;
        let taken = param.is_some_and(|param| self.nav.take_over_lane(track, param));
        let landed = if self.on_instrument_panel() {
            self.type_synth_value(text)
        } else {
            self.type_fx_value(text)
        };
        if taken && !landed {
            if let Some(index) = param.and_then(|p| phosphor_app::envelope::find_live(&self.nav.tracks[track], p)) {
                self.nav.tracks[track].automation.reenable(index);
            }
        }
        if !landed {
            // Cut short so a long typo still fits the smallest screen.
            let typed = phosphor_app::state::elide_right(text, 16);
            self.flash(format!("no {typed} here \u{00b7} type a value it can read"));
        }
    }

    /// The control a value would be typed into, as a lane names it: the
    /// panel's control under the cursor, or the open effect's.
    fn typed_control_here(&self) -> Option<phosphor_app::envelope::Param> {
        use phosphor_app::lfo::Target;
        let target = if self.on_instrument_panel() {
            Target::Instrument(self.nav.clip_view.synth_param_cursor)
        } else {
            Target::Effect { slot: self.nav.clip_view.fx.slot?, param: self.fx_param_here()? }
        };
        Some(phosphor_app::envelope::Param::Control(target))
    }

    fn type_synth_value(&mut self, text: &str) -> bool {
        if let Some(answered) = self.organ_typed(text) {
            return answered;
        }
        let Some(view) = self.nav.panel() else { return false };
        let (instrument, plugin) = (view.instrument, view.plugin);
        let index = self.nav.clip_view.synth_param_cursor;
        // On the bank row, a bank's name: `A2`, `3`, `M`.
        if self.nav.on_bank_row() {
            use phosphor_app::program_bank::{bank_name, banks, knob_for_bank};
            let count = banks(instrument).map_or(0, <[usize]>::len);
            let names = (0..count).map(|bank| (bank as f32, bank_name(instrument, bank)));
            let Some(bank) = pick(text, names.collect::<Vec<_>>().into_iter()) else { return false };
            let Some(value) = knob_for_bank(instrument, view.params, index, bank as usize) else { return false };
            self.nav.set_synth_param(index, value);
            self.send_panel_param(index);
            return true;
        }
        // A whole number on a program control is its place in the bank —
        // 57 is program 57 — not an amount read off the names.
        // Past the end of the bank it is no program at all.
        if let Ok(number) = text.trim().parse::<usize>() {
            use phosphor_app::program_bank::{is_program, knob_for_number, unnumbered};
            if is_program(instrument, index) && unnumbered(instrument) {
                let Some(value) = knob_for_number(instrument, view.params, index, number) else { return false };
                self.nav.set_synth_param(index, value);
                self.send_panel_param(index);
                return true;
            }
        }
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
        let Some(index) = self.fx_param_here() else { return false };
        let Some(info) = phosphor_app::fx::param_info(fx_type, index) else { return false };
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        // A control with a unit takes the number as typed, in its unit.
        if !info.unit.is_empty() {
            let Some(typed) = number(text) else { return false };
            let value = match (typed.seconds, info.unit) {
                (Some(per), "ms") => typed.value * per * 1000.0,
                (Some(per), "s") => typed.value * per,
                _ => typed.value,
            };
            // On an EQ, a control the band's type lacks refuses as a turn
            // does, and a typed frequency, gain or Q on a band that is off
            // switches it on, as a turn does.
            if fx_type == FxType::Eq {
                if let Some(words) = self.eq_dead_words_at(index) {
                    self.flash(words);
                    return true;
                }
                self.wake_eq_band(slot, index / FxView::CONTROLS);
            }
            self.set_fx_param_here(slot, index, (value as f32).clamp(info.min, info.max));
            return true;
        }
        // The vocoder's band count is a count, not a place in a list: set as
        // typed, at the nearest count the bank is designed for.
        if fx_type == FxType::Vocoder && index == phosphor_dsp::fx::vocoder::PARAM_BANDS {
            let Some(typed) = number(text) else { return false };
            self.set_fx_param_here(slot, index, phosphor_dsp::fx::vocoder::clamp_param(index, typed.value as f32));
            return true;
        }
        // A counted control — a type, a mode, a switch — steps to its
        // choice through its own keys, carrying whatever a step carries.
        let Some(fx) = self.nav.fx_chain_here().get(slot) else { return false };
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
        let face_knob = self.nav.face_here().map(|_| self.nav.clip_view.fx.face_knob);
        for _ in 0..steps.unsigned_abs() {
            // The EQ turns the control its cursor shows: the face's knob,
            // or the panel's band and row.
            if let (FxType::Eq, Some(knob)) = (fx_type, face_knob) {
                self.turn_eq_face_knob(knob, steps.signum(), false);
            } else if fx_type == FxType::Eq {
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
