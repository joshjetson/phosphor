//! The keys of an effect plugin's panel: the ordinary list of controls the
//! built-in effects' panels use, with the house grammar — `j`/`k` pick a
//! control, `h`/`l` turn it, `H`/`L` stride, Enter holds it so `h`/`l` keep
//! turning, Esc lets go and then goes back, `b`/`m` bypass — and `/` to
//! find a control by name, on any plugin's panel.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use phosphor_app::plugins::{self, PluginId};
use phosphor_app::state::control_search::ControlSearch;

use super::App;
use crate::state::{ClipTab, ClipViewFocus, FxPanelTab, FxType, Pane};

impl App {
    /// Whether the instrument's panel has the keys — either view of it, the
    /// strip on the left or the `[inst]` tab, as `send_synth_param_update`
    /// reads them.
    pub(crate) fn instrument_panel_has_keys(&self) -> bool {
        let view = &self.nav.clip_view;
        self.nav.focused_pane == Pane::ClipView
            && match view.focus {
                // Beside the [inst] tab the column is the sections' index,
                // whose rows are places to go rather than controls.
                ClipViewFocus::FxPanel => view.fx_panel_tab == FxPanelTab::Synth && !self.nav.synth_column_is_index(),
                ClipViewFocus::PianoRoll => view.clip_tab == ClipTab::InstConfig && !view.piano_roll.edit_mode,
            }
    }

    /// The plugin whose panel has the keys, and the control the cursor is
    /// on: an effect plugin's panel open in the chain, or a plugin
    /// instrument's.
    pub(crate) fn plugin_panel_here(&self) -> Option<(PluginId, usize)> {
        let nav = &self.nav;
        if nav.focused_pane == Pane::ClipView
            && nav.clip_view.focus == ClipViewFocus::PianoRoll
            && nav.clip_view.clip_tab == ClipTab::Fx
        {
            let FxType::Plugin(plugin) = nav.open_fx_type()? else { return None };
            return Some((plugin, nav.clip_view.fx.band));
        }
        let plugin = nav.panel().filter(|_| self.instrument_panel_has_keys())?.instrument.plugin()?;
        Some((plugin, nav.clip_view.synth_param_cursor))
    }

    /// Put the cursor of the plugin panel that has the keys on `control`.
    fn set_plugin_panel_cursor(&mut self, control: usize) {
        if self.nav.clip_view.clip_tab == ClipTab::Fx && self.nav.clip_view.focus == ClipViewFocus::PianoRoll {
            self.nav.clip_view.fx.band = control;
        } else {
            self.nav.clip_view.synth_param_cursor = control;
        }
    }

    /// `/` on a plugin's panel: start finding a control by name.
    pub(crate) fn start_control_search(&mut self) -> bool {
        let Some((_, at)) = self.plugin_panel_here() else { return false };
        self.nav.control_search = Some(ControlSearch::new(at));
        true
    }

    /// A key while a control search is being typed. Letters search; the
    /// arrows go to the next match or the one before; Enter keeps the
    /// cursor; Esc puts it back. Every key is the search's while it runs.
    pub(crate) fn handle_control_search_key(&mut self, key: KeyEvent) {
        let Some((plugin, at)) = self.plugin_panel_here() else {
            self.nav.control_search = None;
            return;
        };
        let Some(layout) = plugins::layout(plugin) else { return };
        let Some(search) = self.nav.control_search.as_mut() else { return };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let landing = match key.code {
            KeyCode::Esc => {
                let origin = search.origin;
                self.nav.control_search = None;
                self.set_plugin_panel_cursor(origin);
                return;
            }
            KeyCode::Enter => {
                self.nav.control_search = None;
                return;
            }
            KeyCode::Down => search.find(&layout.names, at + 1, true),
            KeyCode::Char('n') if ctrl => search.find(&layout.names, at + 1, true),
            KeyCode::Up => search.find(&layout.names, at.saturating_sub(1), false),
            KeyCode::Char('p') if ctrl => search.find(&layout.names, at.saturating_sub(1), false),
            KeyCode::Backspace => {
                search.text.pop();
                search.find(&layout.names, 0, true)
            }
            KeyCode::Char(ch) if !ctrl => {
                search.text.push(ch);
                search.find(&layout.names, 0, true)
            }
            _ => None,
        };
        if let Some(control) = landing {
            self.set_plugin_panel_cursor(control);
        }
    }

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
        let step = param.stride(if coarse { 10.0 } else { 100.0 });
        let value = (f64::from(current) + f64::from(delta) * step).clamp(param.min.min(param.max), param.max.max(param.min));
        self.set_fx_param(track, slot, control, value as f32);
    }
}
