//! Keys → a device: the instrument's panel, every face, and the three keys
//! every device page shares.
//!
//! # On every device page
//!
//! ```text
//! v      face ⇄ panel, remembered for that kind of device on this machine
//! { }    the device before and after in the chain: the instrument, then
//!        each effect — the heavier `[ ]`
//! ```
//!
//! # A face (`-- FACE --`)
//!
//! ```text
//! j/k    the knob after and before    h/l  turn it down and up
//! H/L    turn it a stride             [ ]  the page before and after
//! enter  type a value                 b    bypass an effect
//! esc    back out
//! ```
//!
//! The same keys as the panel behind it and every list in the program:
//! `j`/`k` pick, `h`/`l` turn, the capital of the turning key strides.
//! Faces are what a device opens on, so they keep the muscle memory the
//! rest of the program teaches rather than one of their own.
//!
//! # The instrument's panel
//!
//! ```text
//! j/k    the control before and after, on through the sections
//! h/l    turn it                      H/L  turn it a stride
//! [ ]    the section before and after
//! enter  hold it — h/l turn, j/k stay; enter again types a value
//! ```

use super::*;

use phosphor_app::device::DeviceRef;
use phosphor_app::state::FxType;

use crate::ui::hit::{Control, Target};

impl App {
    /// `v`, `{` and `}`: the keys every device page answers alike. Answers
    /// whether the key was one of them.
    pub(crate) fn device_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('v') => {
                let Some(device) = self.nav.face_device_here() else {
                    self.flash("this device has no face \u{00b7} its panel is all of it");
                    return true;
                };
                let face = self.nav.device_views.toggle(device);
                if !cfg!(test) {
                    phosphor_app::config::write(phosphor_app::device::VIEWS_PREF, self.nav.device_views.to_pref());
                }
                self.nav.clip_view.synth_locked = false;
                self.nav.clip_view.fx.locked = false;
                self.flash(if face { "face \u{00b7} v for the full panel" } else { "panel \u{00b7} v for the face" });
                true
            }
            KeyCode::Char('{') => {
                self.step_device(-1);
                true
            }
            KeyCode::Char('}') => {
                self.step_device(1);
                true
            }
            _ => false,
        }
    }

    /// The sound keys every instrument's panel and face answer alike:
    /// `w` the presets, `W` save as one, `*` star the sound — the star's
    /// key in every list too, since `f` folds the roll that shares this
    /// screen. The favourites list is Space then capital F. Answers
    /// whether the key was one of them.
    pub(crate) fn sound_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        match key.code {
            // A pad's source mode lends this panel to another instrument
            // for one take: its presets and stars are that instrument's,
            // and the sampler's track is the one a load would change.
            KeyCode::Char('w' | 'W' | '*') if self.nav.panel_source().is_some() => {
                self.flash("source mode: the patch control picks the sound");
            }
            KeyCode::Char('w' | 'W') if self.ask_unfreeze_to_edit(self.nav.track_cursor) => {}
            KeyCode::Char('w') => self.open_preset_browser(),
            KeyCode::Char('W') => self.quick_save_preset(),
            KeyCode::Char('*') => self.star_panel(),
            _ => return false,
        }
        true
    }

    /// Open the device `steps` along the chain from the one open.
    fn step_device(&mut self, steps: i32) {
        let beside = self.nav.device_beside(steps);
        if beside.is_some() {
            self.close_comp_panel_if_open();
        }
        match beside {
            Some(DeviceRef::Instrument) => {
                self.nav.clip_view.fx.close();
                self.nav.clip_view.clip_tab = ClipTab::InstConfig;
                self.nav.clip_view.focus = ClipViewFocus::PianoRoll;
            }
            Some(DeviceRef::Effect(slot)) => self.open_fx_panel(slot),
            None if steps < 0 => self.flash("the first device in the chain"),
            None => self.flash("the last device \u{00b7} a in [trk fx] adds one"),
        }
    }

    /// Leaving a compressor puts its key listen back, whichever way out.
    fn close_comp_panel_if_open(&mut self) {
        if self.open_fx_type() == Some(FxType::Compressor) {
            self.set_key_listen(None);
        }
    }

    /// One key, in the instrument tab: its face, or its panel.
    pub(crate) fn handle_inst_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        // Shift and ←/→ are H and L, the stride.
        let key = capital(key, Arrows::Across);
        // An external synth's panel is its port and program, not knobs.
        if self.external_keys(key) {
            return;
        }
        // A Dream Synth's panel is its banks and layer table, not knobs:
        // what it does not take is only the keys every device answers.
        if self.dream_here().is_some() {
            if !self.dream_keys(key) {
                self.device_keys(key);
            }
            return;
        }
        // The CS-80's channel keys, on its panel and its face alike; so are
        // the wavetable synth's modulation keys, which a held control
        // leaves alone.
        if self.cs80_keys(key) || (!self.nav.clip_view.synth_locked && self.wavetable_mod_keys(key)) {
            return;
        }
        if !self.nav.clip_view.synth_locked && (self.device_keys(key) || self.sound_keys(key)) {
            return;
        }
        if self.nav.face_here().is_some() {
            self.handle_face_keys(key);
            return;
        }
        if self.nav.clip_view.synth_locked {
            match key.code {
                KeyCode::Esc => self.release_synth(),
                KeyCode::Enter => self.ask_control_value(),
                KeyCode::Char('h') | KeyCode::Left => self.turn_synth(-1),
                KeyCode::Char('l') | KeyCode::Right => self.turn_synth(1),
                KeyCode::Char('H') => self.stride_synth(false),
                KeyCode::Char('L') => self.stride_synth(true),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.escape(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.move_down(),
            KeyCode::Char('k') | KeyCode::Up => self.nav.move_up(),
            KeyCode::Char('h') | KeyCode::Left => self.turn_synth(-1),
            KeyCode::Char('l') | KeyCode::Right => self.turn_synth(1),
            KeyCode::Char('H') => self.stride_synth(false),
            KeyCode::Char('L') => self.stride_synth(true),
            KeyCode::Char('[') => self.nav.jump_section(-1),
            KeyCode::Char(']') => self.nav.jump_section(1),
            KeyCode::Enter => {
                self.nav.clip_view.synth_locked = true;
                self.flash("held: h/l turns, H/L strides, enter types, esc lets go");
            }
            // On a sampler, the panel is also where sounds go on: `a`
            // asks for a file for the current pad — the pad the keys
            // last played. Other instruments have nothing to add.
            KeyCode::Char('a') => self.open_sample_prompt(),
            _ => {}
        }
    }

    fn release_synth(&mut self) {
        self.nav.clip_view.synth_locked = false;
        self.status_message = None;
    }

    /// One press of the control under the instrument panel's cursor, sent
    /// to the audio thread.
    pub(crate) fn turn_synth(&mut self, delta: i32) {
        let before = self.nav.program_before_turn();
        self.nav.adjust_synth_param(delta as f32 * phosphor_app::state::PANEL_STEP);
        self.send_synth_param_update();
        self.say_program_turn(before, delta > 0, false);
    }

    /// A stride of it — on a program control, the next bank.
    pub(crate) fn stride_synth(&mut self, up: bool) {
        let before = self.nav.program_before_turn();
        self.nav.stride_synth_param(up);
        self.send_synth_param_update();
        self.say_program_turn(before, up, true);
    }

    /// After a turn of a program or bank control: the word when it came
    /// round to the start of its bank, or landed in another — the steps a
    /// player cannot otherwise see (`phosphor_app::program_bank`).
    pub(crate) fn say_program_turn(&mut self, before: Option<usize>, up: bool, coarse: bool) {
        if let Some(message) = self.nav.program_turn_message(before, up, coarse) {
            self.flash(message);
        }
    }

    /// One key on a face: an instrument's or an effect's.
    pub(crate) fn handle_face_keys(&mut self, key: crossterm::event::KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let on_instrument = self.nav.clip_view.clip_tab == ClipTab::InstConfig;
        // The organ's drawbar pages and its Leslie switch have keys of
        // their own (`organ_keys`); the rest are every face's.
        if self.nav.organ_face_here() && self.organ_face_keys(key) {
            return;
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.face_knob(1),
            KeyCode::Char('k') | KeyCode::Up => self.face_knob(-1),
            KeyCode::Char('h') | KeyCode::Left => self.face_turn(-1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.face_turn(1, shift),
            KeyCode::Char('H') => self.face_turn(-1, true),
            KeyCode::Char('L') => self.face_turn(1, true),
            KeyCode::Char('[') => self.face_page(-1),
            KeyCode::Char(']') => self.face_page(1),
            // The sidechain's source is chosen from its list, as on the
            // panel; every other knob types its value.
            KeyCode::Enter if !on_instrument && self.is_side_source(Target::Control(Control::Fx(self.nav.clip_view.fx.band))) => {
                self.open_side_picker();
            }
            KeyCode::Enter => self.ask_control_value(),
            KeyCode::Char('b') | KeyCode::Char('m') if !on_instrument => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            KeyCode::Char('b') => self.flash("an instrument has no bypass \u{00b7} mute its track"),
            KeyCode::Esc | KeyCode::Char('q') if on_instrument => self.nav.escape(),
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.open_fx_type() == Some(FxType::Compressor) {
                    self.close_comp_panel();
                } else {
                    self.close_fx_panel();
                }
            }
            _ => {}
        }
    }

    /// `j`/`k` on a face: the knob after or before, on into the next page.
    fn face_knob(&mut self, delta: i32) {
        if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            self.nav.step_panel_cursor(delta > 0);
            return;
        }
        if self.open_fx_type() == Some(FxType::Eq) {
            let view = &mut self.nav.clip_view.fx;
            view.face_knob = (view.face_knob as i32 + delta).clamp(0, crate::ui::fx::EQ_FACE_KNOBS.len() as i32 - 1) as usize;
            return;
        }
        // The compressor's knobs come in the order its panel lists them.
        if self.open_fx_type() == Some(FxType::Compressor) {
            self.walk_comp_rows(delta);
            return;
        }
        // So do Tune's.
        if self.open_fx_type() == Some(FxType::Tune) {
            self.walk_tune_rows(delta);
            return;
        }
        let count = self.fx_row_count();
        self.nav.clip_view.fx.move_cursor(delta, count);
    }

    /// `h`/`l` on a face: turn the knob under the cursor, a stride with
    /// the capital.
    fn face_turn(&mut self, delta: i32, stride: bool) {
        if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            if stride {
                self.stride_synth(delta > 0);
            } else {
                self.turn_synth(delta);
            }
            return;
        }
        if self.open_fx_type() == Some(FxType::Eq) {
            self.turn_eq_face_knob(self.nav.clip_view.fx.face_knob, delta, stride);
            return;
        }
        self.adjust_fx_row(delta, stride);
    }

    /// `[`/`]` on a face: the page before or after, the cursor on its first
    /// knob.
    fn face_page(&mut self, delta: i32) {
        use phosphor_app::device::sections::PAGE;
        if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            self.nav.jump_section(delta);
            return;
        }
        let count = self.fx_row_count();
        if count <= PAGE {
            self.flash("one page of knobs here");
            return;
        }
        let page = (self.nav.clip_view.fx.band / PAGE) as i32 + delta;
        let pages = count.div_ceil(PAGE) as i32;
        self.nav.clip_view.fx.band = (page.clamp(0, pages - 1) as usize) * PAGE;
    }
}
