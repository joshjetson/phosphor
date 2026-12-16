//! The keys of an effect plugin's panel: the ordinary list of controls the
//! built-in effects' panels use, with the house grammar — `j`/`k` pick a
//! control, `h`/`l` turn it, `H`/`L` stride, Enter holds it so `h`/`l` keep
//! turning, Esc lets go and then goes back, `b`/`m` bypass.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use phosphor_app::plugins::{self, PluginId};

use super::App;
use crate::state::{ClipTab, ClipViewFocus};

impl App {
    pub(crate) fn handle_plugin_fx_keys(&mut self, key: KeyEvent, id: PluginId) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let controls = plugins::layout(id).map_or(0, |l| l.params.len());
        match key.code {
            KeyCode::Char('H') => self.turn_plugin_fx(id, -1, true),
            KeyCode::Char('L') => self.turn_plugin_fx(id, 1, true),
            KeyCode::Char('h') | KeyCode::Left => self.turn_plugin_fx(id, -1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.turn_plugin_fx(id, 1, shift),
            KeyCode::Char('j') | KeyCode::Down => self.nav.clip_view.fx.move_cursor(1, controls),
            KeyCode::Char('k') | KeyCode::Up => self.nav.clip_view.fx.move_cursor(-1, controls),
            KeyCode::Enter => {
                self.nav.clip_view.fx.locked = !self.nav.clip_view.fx.locked;
                self.status_message = self
                    .nav
                    .clip_view
                    .fx
                    .locked
                    .then(|| ("held: h/l adjusts, H/L strides, esc lets go".to_string(), std::time::Instant::now()));
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.nav.clip_view.fx.locked {
                    self.nav.clip_view.fx.locked = false;
                    self.status_message = None;
                } else {
                    self.nav.clip_view.fx.close();
                    self.nav.clip_view.clip_tab = ClipTab::InstConfig;
                    self.nav.clip_view.focus = ClipViewFocus::FxPanel;
                }
            }
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            _ => {}
        }
    }

    /// Turn the control under the cursor one step: one position of a
    /// stepped control, a hundredth of a continuous one's travel — a tenth
    /// with the stride.
    fn turn_plugin_fx(&mut self, id: PluginId, delta: i32, coarse: bool) {
        let Some(layout) = plugins::layout(id) else { return };
        let control = self.nav.clip_view.fx.band;
        let Some(param) = layout.params.get(control) else { return };
        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        let Some(current) = self.fx_params().and_then(|p| p.get(control).copied()) else { return };
        let span = param.max - param.min;
        let step = if param.steps > 1 {
            span / f64::from(param.steps - 1)
        } else {
            span / if coarse { 10.0 } else { 100.0 }
        };
        let value = (f64::from(current) + f64::from(delta) * step).clamp(param.min.min(param.max), param.max.max(param.min));
        self.set_fx_param(track, slot, control, value as f32);
    }
}
