//! Keys → the limiter's panel: how each knob moves, the style switch that
//! writes its release, and the listen switch that never outlives the panel.
//!
//! The panel answers to the house grammar. What is here is the step each
//! control takes: the gain, the ceiling and the clip in tenths of a decibel
//! and whole ones under shift — on a limiter the gain *is* the loudness,
//! and half a decibel is an audible jump — and the release geometrically,
//! the compressor's law for a time. The listen row works as the
//! compressor's key-listen row does: `enter` switches it, `h`/`l` step it.

use super::*;

use phosphor_core::fx::GrMeter;
use phosphor_dsp::fx::limiter::{
    natural_param, recall, Listen, CEILING_DEFAULT_DB, LISTEN_DELTA, LISTEN_MATCHED, LISTEN_OFF, LISTEN_WATCHED,
    PARAM_CEILING, PARAM_RELEASE, PARAM_STYLE, STYLES,
};

use crate::ui::fx::{limiter_listening, LIMITER_ROWS, LIMITER_ROW_LISTEN};

impl App {
    /// One key, in the limiter's panel: the list panels' grammar, with
    /// `enter` the switch on the listen row rather than the hold.
    pub(super) fn handle_limiter_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        if key.code == KeyCode::Char('A') {
            return self.request_aim();
        }
        if key.code == KeyCode::Enter && self.nav.clip_view.fx.band.min(LIMITER_ROWS - 1) == LIMITER_ROW_LISTEN {
            let next = match self.listening_here() {
                Some(Listen::Off) => Listen::Matched,
                Some(Listen::Matched) => Listen::Delta,
                _ => Listen::Off,
            };
            return self.listen_here(next);
        }
        self.handle_knob_panel_keys(key, LIMITER_ROWS, Self::adjust_limiter_control);
    }

    /// Turn the limiter control under the cursor.
    pub(super) fn adjust_limiter_control(&mut self, delta: i32, coarse: bool) {
        if self.nav.clip_view.fx.band.min(LIMITER_ROWS - 1) == LIMITER_ROW_LISTEN {
            let order = [Listen::Off, Listen::Matched, Listen::Delta];
            let at = self.listening_here().and_then(|l| order.iter().position(|&o| o == l)).unwrap_or(0) as i32;
            return self.listen_here(order[(at + delta).clamp(0, 2) as usize]);
        }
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
        let on_master = self.nav.current_track().is_some_and(phosphor_app::state::TrackState::is_master);
        if control == PARAM_CEILING && on_master && next > CEILING_DEFAULT_DB && current <= CEILING_DEFAULT_DB {
            self.flash("above \u{2212}1.0 dB the safety limiter acts too \u{00b7} try \u{2212}1.0");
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
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        let style = &STYLES[index.min(STYLES.len() - 1)];
        self.flash(format!("style: {} \u{00b7} release {:.0} ms", style.name, style.release_ms));
    }

    /// The open slot whose effect can be listened to — the limiter or the
    /// gate — while its panel is the one showing.
    pub(super) fn listener_here(&self) -> Option<&phosphor_app::state::FxInstance> {
        let slot = self.nav.fx_chain_here().get(self.nav.clip_view.fx.slot?)?;
        let showing = self.nav.clip_view_visible && self.nav.clip_view.clip_tab == ClipTab::Fx && self.nav.clip_view.fx.midi_slot.is_none();
        (showing && matches!(slot.fx_type, FxType::Limiter | FxType::Gate)).then_some(slot)
    }

    /// What the open limiter has the speakers listening to.
    fn listening_here(&self) -> Option<Listen> {
        self.listener_here().filter(|slot| slot.fx_type == FxType::Limiter).map(limiter_listening)
    }

    /// Have the speakers play `listen` from the open limiter. Refused,
    /// saying why, while it is bypassed: there is nothing to compare.
    fn listen_here(&mut self, listen: Listen) {
        let Some(slot) = self.listener_here().filter(|slot| slot.fx_type == FxType::Limiter) else { return };
        if slot.bypass && listen != Listen::Off {
            return self.flash("bypassed \u{00b7} nothing to compare");
        }
        // The set recorder takes what leaves for the speakers, so listening
        // in would be recorded: refused while it runs.
        if self.set_recorder.recording().is_some() && listen != Listen::Off {
            return self.flash("recording the set \u{00b7} listening in would be in the file");
        }
        let Some(meter) = slot.gr.clone() else { return };
        let mode = match listen {
            Listen::Off => LISTEN_OFF,
            Listen::Matched => LISTEN_MATCHED,
            Listen::Delta => LISTEN_DELTA,
        };
        meter.set_monitor(mode | LISTEN_WATCHED);
        self.listen_watch = Some(meter);
        self.flash(match listen {
            Listen::Off => "listen off \u{00b7} the limiter as it renders",
            Listen::Matched => "listen: matched loudness \u{00b7} leaving the panel puts it back",
            Listen::Delta => "listen: only what the limiter removes \u{00b7} leaving the panel puts it back",
        });
    }

    /// **Listening — the limiter's or the gate's — never outlives its
    /// panel.** Called every frame, so every way out — Esc, another slot,
    /// another track, the slot deleted, a song loaded — is covered by one
    /// rule, as the compressor's key listen is. While a limiter's panel
    /// shows it measures loudness (so matching starts at once); when the
    /// panel goes, the speakers get the effect back. Nor is either listened
    /// to while a set records, whose file takes what the speakers play, or
    /// while it is bypassed.
    pub(crate) fn enforce_fx_listen(&mut self) {
        let here = self.listener_here().and_then(|slot| Some((slot.gr.clone()?, slot.bypass)));
        let same = |a: &std::sync::Arc<GrMeter>| here.as_ref().is_some_and(|(b, _)| std::sync::Arc::ptr_eq(a, b));
        if let Some(old) = self.listen_watch.take_if(|old| !same(old)) {
            old.set_monitor(LISTEN_OFF);
        }
        let recording = self.set_recorder.recording().is_some();
        if let Some((meter, bypassed)) = here {
            let mode = if bypassed || recording { LISTEN_OFF } else { meter.monitor() & 3 };
            meter.set_monitor(mode | LISTEN_WATCHED);
            self.listen_watch = Some(meter);
        }
    }
}
