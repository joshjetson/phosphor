//! Keys → the wavetable synth's modulation, on its panel and its face.
//!
//! ```text
//! a      on a knob: the source list (-- MOD --) — j/k a source, enter
//!        picks it and holds the depth
//! k      from the top of the panel: onto the chip strip over it — h/l a
//!        chip, enter picks it up (-- MOD · L1 --), j back down
//! enter  carrying a source: route it onto the knob under the cursor
//! h/l    a held depth a percent, H/L ten; enter keeps, esc cancels
//! A      the routings list: onto this knob, from this chip, or every one
//!        from a MOD page — j/k a row, enter holds it, j/k a field, h/l
//!        turn, m mute, d remove (asks), y/p copy and paste
//! ```
//!
//! On an LFO page, `e` draws its shape (`-- CURVE --`): h/l a point,
//! Enter holds it (h/l along, j/k up and down, the capitals four times as
//! far), `,`/`.` bend, `a` adds, `d` deletes, `#`/`` ` `` snap and grid.
//!
//! What each key does is `phosphor_app::wavetable`'s (`gesture`,
//! `routings_list`, `curve_edit`); this only reads the keys and sends what
//! changed.

use super::*;

use phosphor_app::wavetable::gesture::{Mode, Step};
use phosphor_app::wavetable::routings_list::Filter;
use phosphor_dsp::wavetable::panel::slot_of;

impl App {
    /// A key for the modulation gestures, on a wavetable synth's panel or
    /// face. Answers whether it was theirs: a gesture under way takes every
    /// key but those that walk the panel while a source is carried.
    pub(crate) fn wavetable_mod_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        if self.nav.wavetable_panel().is_none() {
            return false;
        }
        let code = key.code;
        let step = match &self.nav.wavetable_mod.mode {
            Mode::Choosing { .. } => match code {
                KeyCode::Char('j') | KeyCode::Down => {
                    self.nav.move_mod_source(1);
                    Step::default()
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.nav.move_mod_source(-1);
                    Step::default()
                }
                KeyCode::Char('J') => {
                    self.nav.move_mod_source(8);
                    Step::default()
                }
                KeyCode::Char('K') => {
                    self.nav.move_mod_source(-8);
                    Step::default()
                }
                KeyCode::Enter => self.nav.choose_mod_source(),
                KeyCode::Esc | KeyCode::Char('q') => self.nav.cancel_mod(),
                _ => Step::default(),
            },
            Mode::Holding(_) => match code {
                KeyCode::Char('h') | KeyCode::Left => self.nav.turn_mod_depth(-0.01),
                KeyCode::Char('l') | KeyCode::Right => self.nav.turn_mod_depth(0.01),
                KeyCode::Char('H') => self.nav.turn_mod_depth(-0.1),
                KeyCode::Char('L') => self.nav.turn_mod_depth(0.1),
                KeyCode::Enter => self.nav.keep_mod_depth(),
                KeyCode::Esc => self.nav.cancel_mod(),
                _ => Step::default(),
            },
            Mode::List(list) => {
                let held = list.field.is_some();
                if self.nav.asking_to_remove_routing() {
                    self.nav.answer_remove_routing(matches!(code, KeyCode::Char('y') | KeyCode::Char('Y')))
                } else {
                    match code {
                        KeyCode::Char('j') | KeyCode::Down => {
                            self.nav.move_routing_cursor(1);
                            Step::default()
                        }
                        KeyCode::Char('k') | KeyCode::Up => {
                            self.nav.move_routing_cursor(-1);
                            Step::default()
                        }
                        KeyCode::Char('h') | KeyCode::Left if held => self.nav.turn_routing(false, false),
                        KeyCode::Char('l') | KeyCode::Right if held => self.nav.turn_routing(true, false),
                        KeyCode::Char('H') if held => self.nav.turn_routing(false, true),
                        KeyCode::Char('L') if held => self.nav.turn_routing(true, true),
                        KeyCode::Enter => {
                            self.nav.hold_routing();
                            Step::default()
                        }
                        KeyCode::Char('m') => self.nav.mute_routing(),
                        KeyCode::Char('d') => self.nav.ask_remove_routing(),
                        KeyCode::Char('y') => self.nav.copy_routing(),
                        KeyCode::Char('p') => self.nav.paste_routing(),
                        KeyCode::Esc | KeyCode::Char('q') => {
                            self.nav.back_out_of_routings();
                            Step::default()
                        }
                        _ => Step::default(),
                    }
                }
            }
            Mode::Curve(edit) => {
                let held = edit.held;
                self.curve_keys(code, held)
            }
            Mode::Table(edit) => {
                let (held, asking) = (edit.held, edit.asking);
                self.table_keys(code, held, asking)
            }
            Mode::Carrying(_) => match code {
                KeyCode::Enter => self.nav.drop_carried(),
                KeyCode::Esc => self.nav.cancel_mod(),
                // The rest walk the panel to the knob it is carried to.
                _ => return false,
            },
            Mode::Off => return self.wavetable_mod_idle_keys(code),
        };
        self.send_mod_step(step);
        true
    }

    /// The modulation keys with no gesture under way: `a`, `A`, and the
    /// chip strip's.
    fn wavetable_mod_idle_keys(&mut self, code: KeyCode) -> bool {
        // The strip is drawn over the panel, not the face, whose `a` is
        // the way in there.
        let at_top = self.nav.clip_view.synth_param_cursor == 0
            && (self.nav.clip_view.on_bank || self.nav.bank_row_here() != Some(0))
            && self.nav.face_here().is_none();
        let step = match (self.nav.wavetable_mod.chip, code) {
            (Some(_), KeyCode::Char('h') | KeyCode::Left) => {
                self.nav.move_chip(-1);
                Step::default()
            }
            (Some(_), KeyCode::Char('l') | KeyCode::Right) => {
                self.nav.move_chip(1);
                Step::default()
            }
            (Some(_), KeyCode::Enter) => self.nav.pick_up_chip(),
            (Some(chip), KeyCode::Char('A')) => {
                self.nav.open_routings(Filter::Source(phosphor_app::wavetable::routing::CHIPS[chip]), None)
            }
            (Some(_), KeyCode::Char('j') | KeyCode::Down | KeyCode::Esc) => {
                self.nav.leave_chips();
                Step::default()
            }
            // On the strip the rest of the panel's keys wait.
            (Some(_), _) => Step::default(),
            (None, KeyCode::Char('k') | KeyCode::Up) if at_top => self.nav.step_onto_chips(),
            (None, KeyCode::Char('a')) => self.nav.open_mod_sources(),
            // `e` edits what the page draws: an oscillator's table, an
            // LFO's shape.
            (None, KeyCode::Char('e')) if self.nav.osc_page_here().is_some() => self.nav.open_table_edit(),
            (None, KeyCode::Char('e')) => self.nav.open_curve(),
            (None, KeyCode::Char('i')) => {
                self.open_table_import();
                Step::default()
            }
            // `w` writes, as Space+W writes a patch: on an oscillator's
            // page, its table to the library, under a name. Off those
            // pages it is every panel's `w`, the presets.
            (None, KeyCode::Char('w')) if self.nav.osc_page_here().is_some() => {
                self.ask_table_name();
                Step::default()
            }
            (None, KeyCode::Char('A')) => {
                let cursor = self.nav.clip_view.synth_param_cursor;
                match (slot_of(cursor), self.nav.modulatable_knob()) {
                    (Some((slot, _)), _) => self.nav.open_routings(Filter::All, Some(slot)),
                    (None, Some(knob)) => self.nav.open_routings(Filter::Knob(knob), None),
                    (None, None) => self.nav.open_routings(Filter::All, None),
                }
            }
            _ => return false,
        };
        self.send_mod_step(step);
        true
    }

    /// A key in the LFO shape editor (`-- CURVE --`); `held` when a point
    /// is held, so h/l/j/k move it rather than walking.
    fn curve_keys(&mut self, code: KeyCode, held: bool) -> Step {
        let nav = &mut self.nav;
        let none = Step::default;
        match code {
            KeyCode::Char('h') | KeyCode::Left if held => nav.move_curve_point(-1, 0),
            KeyCode::Char('l') | KeyCode::Right if held => nav.move_curve_point(1, 0),
            KeyCode::Char('H') if held => nav.move_curve_point(-4, 0),
            KeyCode::Char('L') if held => nav.move_curve_point(4, 0),
            KeyCode::Char('k') | KeyCode::Up if held => nav.move_curve_point(0, 1),
            KeyCode::Char('j') | KeyCode::Down if held => nav.move_curve_point(0, -1),
            KeyCode::Char('K') if held => nav.move_curve_point(0, 4),
            KeyCode::Char('J') if held => nav.move_curve_point(0, -4),
            KeyCode::Char('h') | KeyCode::Left => {
                nav.walk_curve_point(-1);
                none()
            }
            KeyCode::Char('l') | KeyCode::Right => {
                nav.walk_curve_point(1);
                none()
            }
            KeyCode::Char(',') => nav.bend_curve_point(false),
            KeyCode::Char('.') => nav.bend_curve_point(true),
            KeyCode::Char('a') => nav.add_curve_point(),
            KeyCode::Char('d') => nav.delete_curve_point(),
            KeyCode::Char('#') => nav.toggle_curve_snap(),
            KeyCode::Char('`') => nav.cycle_curve_grid(),
            KeyCode::Enter => {
                nav.hold_curve_point();
                none()
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                nav.back_out_of_curve();
                none()
            }
            _ => none(),
        }
    }

    /// A key in the table editor (`-- TABLE --`); `held` when a frame is
    /// held to draw on, `asking` while `d` waits for its y/n.
    fn table_keys(&mut self, code: KeyCode, held: bool, asking: bool) -> Step {
        let none = Step::default;
        if asking {
            return self.nav.answer_delete_table_frame(matches!(code, KeyCode::Char('y') | KeyCode::Char('Y')));
        }
        // Written to the library as it stands, as `w` on the page writes it.
        if code == KeyCode::Char('w') && !held {
            self.ask_table_name();
            return none();
        }
        let nav = &mut self.nav;
        match code {
            KeyCode::Char('h') | KeyCode::Left if held => nav.walk_table_column(-1),
            KeyCode::Char('l') | KeyCode::Right if held => nav.walk_table_column(1),
            KeyCode::Char('H') if held => nav.walk_table_column(-8),
            KeyCode::Char('L') if held => nav.walk_table_column(8),
            KeyCode::Char('k') | KeyCode::Up if held => nav.raise_table_column(1),
            KeyCode::Char('j') | KeyCode::Down if held => nav.raise_table_column(-1),
            KeyCode::Char('K') if held => nav.raise_table_column(4),
            KeyCode::Char('J') if held => nav.raise_table_column(-4),
            KeyCode::Char('h') | KeyCode::Left => {
                nav.move_table_frame(-1);
                none()
            }
            KeyCode::Char('l') | KeyCode::Right => {
                nav.move_table_frame(1);
                none()
            }
            KeyCode::Char('H') => {
                nav.move_table_frame(-8);
                none()
            }
            KeyCode::Char('L') => {
                nav.move_table_frame(8);
                none()
            }
            KeyCode::Char('J') => nav.shift_table_frame(true),
            KeyCode::Char('K') => nav.shift_table_frame(false),
            KeyCode::Char('a') => nav.add_table_frame(),
            KeyCode::Char('d') => nav.ask_delete_table_frame(),
            KeyCode::Char('y') => nav.copy_table_frame(),
            KeyCode::Char('p') => nav.paste_table_frame(),
            KeyCode::Char('n') => nav.normalise_table_frame(),
            KeyCode::Char('f') => nav.fill_table_frames(),
            KeyCode::Char('#') => nav.toggle_table_snap(),
            KeyCode::Char('`') => nav.cycle_table_grid(),
            KeyCode::Enter => {
                nav.hold_table_frame();
                none()
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                nav.back_out_of_table();
                none()
            }
            _ => none(),
        }
    }

    /// Before a click on `target`: a depth held on a routing is kept, as
    /// Enter keeps it, unless the click is on that routing's own knob —
    /// where a drag or the wheel goes on turning the depth.
    pub(crate) fn keep_depth_for(&mut self, target: crate::ui::hit::Target) {
        let Some(held) = self.nav.held_routing() else { return };
        if target != crate::ui::hit::Target::Control(crate::ui::hit::Control::Inst(held.dest)) {
            let step = self.nav.keep_mod_depth();
            self.send_mod_step(step);
        }
    }

    /// The wavetable knob under a right-click, where the matrix routes
    /// onto it: its menu is its routings list.
    pub(crate) fn routed_knob(&self, target: crate::ui::hit::Target) -> Option<usize> {
        let crate::ui::hit::Target::Control(crate::ui::hit::Control::Inst(knob)) = target else { return None };
        let params = self.nav.wavetable_panel()?;
        (phosphor_app::wavetable::routing::onto(params, knob).count > 0).then_some(knob)
    }

    /// A right-click on a routed knob: the cursor onto it, and its
    /// routings list open — where `m` mutes one and `d` removes it.
    pub(crate) fn open_knob_routings(&mut self, knob: usize) {
        self.click_control(crate::ui::hit::Control::Inst(knob), false);
        let step = self.nav.open_routings(Filter::Knob(knob), None);
        self.send_mod_step(step);
    }

    /// Send what a modulation step changed to the engine, and say what it
    /// says.
    pub(crate) fn send_mod_step(&mut self, step: Step) {
        for index in step.changed {
            self.send_panel_param(index);
        }
        if let Some(words) = step.say {
            self.flash(words);
        }
    }
}
