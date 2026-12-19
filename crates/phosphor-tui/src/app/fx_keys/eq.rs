//! Keys → the EQ's panel: `j`/`k` a band, `h`/`l` its frequency, `H`/`L`
//! its gain — the same at every width. Enter holds the band, and held,
//! `j`/`k` pick among its six controls and `h`/`l` turn the one picked.

use super::*;

use phosphor_dsp::fx::eq::{natural_param, BandType, Slope};

/// The two controls a band is turned for most, reached without holding it.
const FREQ: usize = 1;
const GAIN: usize = 2;

impl App {
    /// One key, in the EQ's panel.
    pub(super) fn handle_eq_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if self.nav.clip_view.fx.locked {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.nav.clip_view.fx.locked = false;
                    self.status_message = None;
                }
                KeyCode::Char('j') | KeyCode::Down => self.step_eq_control(1),
                KeyCode::Char('k') | KeyCode::Up => self.step_eq_control(-1),
                KeyCode::Char('H') => self.adjust_fx_control(-1, true),
                KeyCode::Char('L') => self.adjust_fx_control(1, true),
                KeyCode::Char('h') | KeyCode::Left => self.adjust_fx_control(-1, shift),
                KeyCode::Char('l') | KeyCode::Right => self.adjust_fx_control(1, shift),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.nav.clip_view.fx.move_band(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.clip_view.fx.move_band(-1),
            KeyCode::Char('h') | KeyCode::Left => self.turn_eq_control(FREQ, -1),
            KeyCode::Char('l') | KeyCode::Right => self.turn_eq_control(FREQ, 1),
            KeyCode::Char('H') => self.turn_eq_control(GAIN, -1),
            KeyCode::Char('L') => self.turn_eq_control(GAIN, 1),
            KeyCode::Char(digit @ '1'..='8') => {
                self.nav.clip_view.fx.band = digit as usize - '1' as usize;
            }
            KeyCode::Enter => {
                self.nav.clip_view.fx.locked = true;
                self.nav.clip_view.fx.control = if self.nav.clip_view.fx.band >= FxView::TRIM { 0 } else { FREQ };
                self.status_message =
                    Some(("held: j/k picks a control, h/l turns, esc lets go".into(), std::time::Instant::now()));
            }
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            KeyCode::Esc | KeyCode::Char('q') => self.close_fx_panel(),
            _ => {}
        }
    }

    /// Turn one of the band's controls without holding it — the trim's
    /// gain where the cursor is on the trim — and say so where the band
    /// type has no such control.
    fn turn_eq_control(&mut self, control: usize, delta: i32) {
        if self.nav.clip_view.fx.band < FxView::TRIM {
            self.nav.clip_view.fx.control = control;
        }
        if !self.fx_control_is_live() {
            self.status_message = Some(("this band type has no gain".into(), std::time::Instant::now()));
            return;
        }
        self.adjust_fx_control(delta, false);
    }

    /// `j`/`k` on a held band: the control before or after among its six.
    /// Holding the band is what lets them pick, so this moves the cursor
    /// where every other held control keeps it still.
    fn step_eq_control(&mut self, delta: i32) {
        let last = self.fx_control_count() as i32 - 1;
        let view = &mut self.nav.clip_view.fx;
        view.control = (view.control as i32 + delta).clamp(0, last) as usize;
    }

    /// How many controls the band under the cursor has. The trim has one.
    fn fx_control_count(&self) -> usize {
        if self.nav.clip_view.fx.band >= FxView::TRIM {
            1
        } else {
            FxView::CONTROLS
        }
    }

    /// Whether the control under the cursor does anything on this band type.
    pub(crate) fn fx_control_is_live(&self) -> bool {
        let view = &self.nav.clip_view.fx;
        if view.band >= FxView::TRIM {
            return true;
        }
        let Some(params) = self.fx_params() else { return false };
        let ty = BandType::from_index(params.get(view.band * FxView::CONTROLS).copied().unwrap_or(0.0) as usize);
        match view.control {
            2 => ty.uses_gain(),
            3 => ty.uses_q(),
            4 => ty.uses_slope(),
            _ => true,
        }
    }

    /// Turn the control under the cursor.
    ///
    /// Every control moves in its own unit and by its own step: frequencies
    /// walk the ISO sixth-octave centres so the readout is always a number an
    /// EQ says out loud, gains move in half a decibel, and the two counted
    /// controls step through their own lists.
    pub(crate) fn adjust_fx_control(&mut self, delta: i32, coarse: bool) {
        if !self.fx_control_is_live() {
            return;
        }
        let view_band = self.nav.clip_view.fx.band;
        let control = self.nav.clip_view.fx.control;
        let (Some(params), Some(index)) = (self.fx_params(), self.fx_param_here()) else { return };
        let current = params.get(index).copied().unwrap_or(0.0);
        let ty = BandType::from_index(
            params.get(view_band.min(FxView::TRIM - 1) * FxView::CONTROLS).copied().unwrap_or(0.0) as usize,
        );
        let gain = |current: f32| step_to(index, current + delta as f32 * if coarse { GAIN_COARSE } else { GAIN_FINE });

        let next = if view_band >= FxView::TRIM {
            gain(current)
        } else {
            match control {
                // The type, through its own list. Everything else on the band
                // stays where it is: a bell turned into a high-pass and back
                // is the bell it was.
                0 => (current as i32 + delta).clamp(0, BandType::ALL.len() as i32 - 1) as f32,
                1 => iso_step(current, delta, coarse),
                2 => gain(current),
                3 => {
                    // Q multiplicatively: the useful travel is 0.1 to 40 and
                    // a fixed step is either useless at the bottom or a jump
                    // at the top.
                    let factor = if coarse { 1.5f32 } else { 1.12 };
                    step_to(index, if delta > 0 { current * factor } else { current / factor })
                }
                4 => {
                    let choices = Slope::choices_for(ty);
                    if choices.is_empty() {
                        current
                    } else {
                        let at = choices.iter().position(|s| f32::from(s.db_per_octave()) == current).unwrap_or(0);
                        let next = (at as i32 + delta).clamp(0, choices.len() as i32 - 1) as usize;
                        f32::from(choices[next].db_per_octave())
                    }
                }
                // The on switch, turned rather than toggled: right is on.
                _ => f32::from(delta > 0),
            }
        };

        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        self.set_fx_param(track, slot, index, next);
    }

    /// Turn knob `knob` of the EQ's face — band, type, freq, gain, q, slope,
    /// on, trim — through the panel's own steps.
    pub(crate) fn turn_eq_face_knob(&mut self, knob: usize, delta: i32, coarse: bool) {
        let view = &mut self.nav.clip_view.fx;
        match knob {
            0 => {
                let band = view.band.min(FxView::TRIM - 1) as i32 + delta * if coarse { 4 } else { 1 };
                view.band = band.clamp(0, FxView::TRIM as i32 - 1) as usize;
            }
            7 => {
                let band = std::mem::replace(&mut view.band, FxView::TRIM);
                self.adjust_fx_control(delta, coarse);
                self.nav.clip_view.fx.band = band;
            }
            _ => {
                view.band = view.band.min(FxView::TRIM - 1);
                view.control = knob - 1;
                if !self.fx_control_is_live() {
                    let name = crate::ui::fx::EQ_FACE_KNOBS[knob];
                    self.status_message = Some((format!("this band type has no {name}"), std::time::Instant::now()));
                    return;
                }
                self.adjust_fx_control(delta, coarse);
            }
        }
    }
}

/// A control set to `value`, kept inside the EQ's own published travel.
///
/// The limits are the effect's answer rather than a copy of them here, so a
/// control whose range moves cannot leave a stale clamp behind in the UI.
fn step_to(index: usize, value: f32) -> f32 {
    match natural_param(index) {
        Some(info) => value.clamp(info.min, info.max),
        None => value,
    }
}
