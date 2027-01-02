//! Keys → the EQ's panel: `j`/`k` a band, `h`/`l` its frequency, `H`/`L`
//! a stride of it — the same at every width, and the same grammar as every
//! other panel. Enter holds the band, and held, `j`/`k` pick among its six
//! controls and `h`/`l` turn the one picked.
//!
//! A band that is off answers the first turn of its shape by switching on,
//! as a band in Logic's EQ does when it is dragged: the factory high-pass
//! and low-pass sit off so an EQ put in changes nothing, and a player who
//! reaches for them should hear them, not move a number that does nothing.
//! `o` switches the band under the cursor either way. A control the band's
//! type does not have says so, and says what shapes the band instead.

use super::*;

use phosphor_dsp::fx::eq::{natural_param, BandType, Slope};

/// The control a band is turned for most, reached without holding it, and
/// its switch.
const FREQ: usize = FxView::FREQ;
const ON: usize = FxView::ON;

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
            KeyCode::Char('h') | KeyCode::Left => self.turn_eq_freq(-1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.turn_eq_freq(1, shift),
            KeyCode::Char('H') => self.turn_eq_freq(-1, true),
            KeyCode::Char('L') => self.turn_eq_freq(1, true),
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

    /// Turn the band's frequency without holding it — the trim's gain
    /// where the cursor is on the trim.
    fn turn_eq_freq(&mut self, delta: i32, coarse: bool) {
        if self.nav.clip_view.fx.band < FxView::TRIM {
            self.nav.clip_view.fx.control = FREQ;
        }
        self.adjust_fx_control(delta, coarse);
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

    /// Why the open EQ's control `index` will not turn, in words — what
    /// the band's type has instead — or `None` when it turns. The trim and
    /// the type and on switches always turn.
    pub(crate) fn eq_dead_words_at(&self, index: usize) -> Option<String> {
        let (band, control) = (index / FxView::CONTROLS, index % FxView::CONTROLS);
        let ty = band_type(self.fx_params().filter(|_| band < FxView::TRIM)?, band);
        let live = match control {
            2 => ty.uses_gain(),
            3 => ty.uses_q(),
            4 => ty.uses_slope(),
            _ => true,
        };
        (!live).then(|| dead_control_words(ty, control))
    }

    /// `o`: the band under the cursor on or off, on the panel and the face
    /// alike — the switch a band shows, without holding it first.
    pub(crate) fn toggle_eq_band(&mut self) {
        let (band, slot) = (self.nav.clip_view.fx.band, self.nav.clip_view.fx.slot.unwrap_or(0));
        // The face has no trim in its band knob; the panel's cursor can
        // stand on it, and the trim has no switch.
        let band = if self.nav.face_here().is_some() { band.min(FxView::TRIM - 1) } else { band };
        if band >= FxView::TRIM {
            return self.flash("the trim has no switch \u{00b7} k to a band, then o");
        }
        let Some(params) = self.fx_params() else { return };
        let on = !band_on(params, band);
        self.set_fx_param_here(slot, band * FxView::CONTROLS + ON, f32::from(u8::from(on)));
        self.flash(format!("band {} {}", band + 1, if on { "on" } else { "off \u{00b7} o puts it back" }));
    }

    /// An off band switched on because one of its shape controls is being
    /// turned — the way a musician expects an EQ's band to answer, rather
    /// than a turn that moves a number and changes nothing heard. The
    /// switch and the turn are one undo step: both are this slot's turns.
    pub(crate) fn wake_eq_band(&mut self, slot: usize, band: usize) {
        let asleep = band < FxView::TRIM && self.fx_params().is_some_and(|p| !band_on(p, band));
        if asleep {
            self.set_fx_param_here(slot, band * FxView::CONTROLS + ON, 1.0);
            self.flash(format!("band {} on \u{00b7} o switches it off", band + 1));
        }
    }

    /// Turn the control under the cursor.
    ///
    /// Every control moves in its own unit and by its own step: frequencies
    /// walk the ISO sixth-octave centres so the readout is always a number an
    /// EQ says out loud, gains move in half a decibel, and the two counted
    /// controls step through their own lists.
    pub(crate) fn adjust_fx_control(&mut self, delta: i32, coarse: bool) {
        let view = &self.nav.clip_view.fx;
        if view.band < FxView::TRIM {
            if let Some(words) = self.eq_dead_words_at(view.band * FxView::CONTROLS + view.control) {
                return self.flash(words);
            }
        }
        let view_band = self.nav.clip_view.fx.band;
        let control = self.nav.clip_view.fx.control;
        let (Some(params), Some(index)) = (self.fx_params(), self.fx_param_here()) else { return };
        let current = params.get(index).copied().unwrap_or(0.0);
        let ty = band_type(params, view_band.min(FxView::TRIM - 1));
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

        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        if control != ON {
            self.wake_eq_band(slot, view_band);
        }
        self.set_fx_param_here(slot, index, next);
    }

    /// Control `control` of band `band` turned `delta` steps — on the panel
    /// or the face, held or not — through the steps its keys take (`coarse`
    /// the capitals' strides), the band left under the cursor: what a
    /// band's number or dot does when it is dragged. On the face the knob
    /// turned is the one lit; a held band on the panel keeps the control it
    /// was held on.
    pub(crate) fn turn_eq_band(&mut self, band: usize, control: usize, delta: i32, coarse: bool) {
        // The keys' gate, as the clip view's keys meet it: a frozen track
        // asks to unfreeze first, and nothing turns.
        if delta == 0 || self.nav.question_is_up() || self.clip_view_edit_refused() {
            return;
        }
        let knob = if band >= FxView::TRIM { crate::ui::fx::EQ_FACE_KNOBS.len() - 1 } else { control + 1 };
        let view = &mut self.nav.clip_view.fx;
        let held = view.locked.then_some(view.control);
        view.band = band;
        if self.nav.face_here().is_some() {
            self.nav.clip_view.fx.face_knob = knob;
        }
        // A step at a time: the Q's step is a factor, taken once a call.
        for _ in 0..delta.unsigned_abs() {
            self.turn_eq_face_knob(knob, delta.signum(), coarse);
        }
        if let Some(control) = held {
            self.nav.clip_view.fx.control = control;
        }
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
                self.adjust_fx_control(delta, coarse);
            }
        }
    }
}

/// The band's type, as its params say.
fn band_type(params: &[f32], band: usize) -> BandType {
    BandType::from_index(params.get(band * FxView::CONTROLS).copied().unwrap_or(0.0) as usize)
}

/// Whether the band is switched on.
fn band_on(params: &[f32], band: usize) -> bool {
    params.get(band * FxView::CONTROLS + ON).copied().unwrap_or(0.0) >= 0.5
}

/// Why `control` does nothing on a `ty` band, and what does: "a high-pass
/// has no gain · its freq, Q and slope shape it".
fn dead_control_words(ty: BandType, control: usize) -> String {
    let missing = match control {
        2 => "gain",
        3 => "Q",
        _ => "slope",
    };
    let shapes: Vec<&str> = [("freq", true), ("gain", ty.uses_gain()), ("Q", ty.uses_q()), ("slope", ty.uses_slope())]
        .into_iter()
        .filter_map(|(name, used)| used.then_some(name))
        .collect();
    let list = match shapes.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    let name = ty.name();
    let article = if name.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    format!("{article} {name} has no {missing} \u{00b7} its {list} shape it")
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
