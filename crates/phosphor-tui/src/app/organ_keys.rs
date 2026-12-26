//! Keys on the organ's face.
//!
//! ```text
//! on every page   t  Leslie fast ⇄ slow      T  Leslie stop
//!                 [ ]  the page before and after
//! on a drawbar page (-- DRAWBARS --)
//!                 h/l  the bar before and after   H/L  the first and last bar
//!                 j/k  pull it out a step, push it in   J/K  all the way
//!                 0-8  set the bar and step to the next: 888000000 dials a set
//!                 enter  type the set: 88 8000 000
//!                 y  copy the set    p  paste it onto this one
//! on PATCH and SWITCHES the face's own keys: j/k control, h/l turn
//! ```
//!
//! On a drawbar page j and k move the bar, not the cursor: the bars are
//! drawn as the console's are, hanging down, and pulled down to sound, so
//! the key down pulls the bar down. The mode tag says `-- DRAWBARS --` on
//! those pages, so the keys never change without the screen saying so.

use phosphor_app::device::organ::OrganPage;
use phosphor_dsp::organ::{registration, Set, P_LESLIE};

use super::*;

impl App {
    /// The set the cursor is on, while the organ's face shows one.
    fn organ_set_here(&self) -> Option<Set> {
        match OrganPage::of(self.nav.clip_view.synth_param_cursor) {
            OrganPage::Bars(set) if self.nav.organ_face_here() => Some(set),
            _ => None,
        }
    }

    /// One key on the organ's face. Answers whether it was the face's own;
    /// the rest are every face's.
    pub(crate) fn organ_face_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        // A run of digits dials one registration, one undo step: any other
        // key ends the run.
        if !matches!(key.code, KeyCode::Char('0'..='9')) {
            self.organ_dial = None;
        }
        match key.code {
            KeyCode::Char('t') => self.leslie_switch(false),
            KeyCode::Char('T') => self.leslie_switch(true),
            KeyCode::Char('[') => self.organ_page(-1),
            KeyCode::Char(']') => self.organ_page(1),
            _ => return self.organ_set_here().is_some_and(|set| self.drawbar_keys(set, key.code)),
        }
        true
    }

    /// A key on a drawbar page. Answers whether it was one of the page's.
    fn drawbar_keys(&mut self, set: Set, code: KeyCode) -> bool {
        let bar = self.nav.clip_view.synth_param_cursor - set.first();
        let last = set.bars() - 1;
        let pick = |app: &mut Self, to: usize| app.nav.clip_view.synth_param_cursor = set.first() + to;
        match code {
            KeyCode::Char('h') | KeyCode::Left => pick(self, bar.saturating_sub(1)),
            KeyCode::Char('l') | KeyCode::Right => pick(self, (bar + 1).min(last)),
            KeyCode::Char('H') => pick(self, 0),
            KeyCode::Char('L') => pick(self, last),
            KeyCode::Char('j') | KeyCode::Down => self.turn_synth(1),
            KeyCode::Char('k') | KeyCode::Up => self.turn_synth(-1),
            KeyCode::Char('J') => self.pull_drawbar(set.first() + bar, 8),
            KeyCode::Char('K') => self.pull_drawbar(set.first() + bar, 0),
            KeyCode::Char(digit @ '0'..='8') => self.dial(set, bar, digit as u8 - b'0'),
            KeyCode::Char('9') => self.flash(registration::RegistrationError::NotADrawbar.message()),
            KeyCode::Char('y') => {
                let bars = set.first()..set.first() + set.bars();
                self.drawbar_clip = self.panel_params().get(bars).map(<[f32]>::to_vec);
                self.flash(format!("{} {} copied \u{00b7} p pastes it onto another set", set.name(), set.registration(self.panel_params())));
            }
            KeyCode::Char('p') => self.paste_drawbars(set),
            _ => return false,
        }
        true
    }

    /// The panel the face shows.
    fn panel_params(&self) -> &[f32] {
        self.nav.panel().map_or(&[], |view| view.params)
    }

    /// A digit on a drawbar page: the bar set to it, the cursor on to the
    /// next bar — never past the set's last, so a dial cannot spill into
    /// the next set.
    fn dial(&mut self, set: Set, bar: usize, position: u8) {
        // The run goes on only while its step is still the newest: a click,
        // an undo or any other change since starts a new one, so nothing
        // else is ever folded into the dial.
        let newest = self.nav.undo_stack.newest_id();
        let mark = match self.organ_dial {
            Some((mark, seen)) if seen == newest => mark,
            _ => self.nav.begin_undo_gesture(),
        };
        self.pull_drawbar(set.first() + bar, position);
        let mark = self.nav.fold_undo_since(mark);
        self.organ_dial = Some((mark, self.nav.undo_stack.newest_id()));
        self.nav.clip_view.synth_param_cursor = set.first() + (bar + 1).min(set.bars() - 1);
    }

    /// `p` on a drawbar page: the copied set laid onto this one, as one undo
    /// step.
    fn paste_drawbars(&mut self, set: Set) {
        let Some(clip) = self.drawbar_clip.clone() else {
            self.flash("nothing copied \u{00b7} y on a set copies it");
            return;
        };
        if clip.len() != set.bars() {
            self.flash(if set == Set::Pedal {
                "the pedals have two bars \u{00b7} copy a set onto a manual's page"
            } else {
                "that is the pedals' pair \u{00b7} a manual's set has nine bars"
            });
            return;
        }
        self.as_one_step(|app| {
            for (bar, &value) in clip.iter().enumerate() {
                app.nav.set_synth_param(set.first() + bar, value);
                app.send_panel_param(set.first() + bar);
            }
        });
        self.flash(format!("{} \u{2192} {}", set.registration(self.panel_params()), set.name()));
    }

    /// `change`, however many controls it moves, as one press of `u`.
    fn as_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        let mark = self.nav.begin_undo_gesture();
        change(self);
        let _ = self.nav.fold_undo_since(mark);
        self.nav.end_undo_gesture();
    }

    /// `t`: the Leslie between slow and fast, the half-moon switch; with
    /// `stop`, `T`, the brake. The speed switch itself, so it is kept,
    /// undone and saved like any switch, and it takes the speed back from
    /// the mod wheel.
    fn leslie_switch(&mut self, stop: bool) {
        let now = phosphor_dsp::organ::discrete_label(P_LESLIE, self.panel_params().get(P_LESLIE).copied().unwrap_or(0.0));
        let to = if stop { 0 } else if now == Some("fast") { 1 } else { 2 };
        let Some(knob) = phosphor_app::discrete::knob_at(InstrumentType::B3, P_LESLIE, to) else { return };
        self.nav.set_synth_param(P_LESLIE, knob);
        self.send_panel_param(P_LESLIE);
        self.flash(format!("Leslie {}", ["stop", "slow", "fast"][to]));
    }

    /// `[`/`]` on the organ's face: the page before or after, opened on its
    /// first control.
    fn organ_page(&mut self, delta: i32) {
        let from = OrganPage::of(self.nav.clip_view.synth_param_cursor);
        let to = from.step(delta);
        self.nav.clip_view.synth_param_cursor = to.first();
        if matches!(to, OrganPage::Bars(_)) && !matches!(from, OrganPage::Bars(_)) {
            self.flash("drawbars: h/l bar \u{00b7} j out, k in \u{00b7} 0-8 dial");
        }
    }

    /// What Enter offers to type on a drawbar page: the whole set, as
    /// organists write it.
    pub(crate) fn organ_reading_here(&self) -> Option<String> {
        self.organ_set_here().map(|set| set.registration(self.panel_params()))
    }

    /// A registration typed on a drawbar page: the whole set (`888000000`,
    /// `88 8000 000`), or one number for the bar under the cursor. `None`
    /// off a drawbar page, where the panel's own typing takes it; `true`
    /// once answered — set, or refused with the reason said.
    pub(crate) fn organ_typed(&mut self, text: &str) -> Option<bool> {
        let set = self.organ_set_here()?;
        if let Ok(position) = text.trim().parse::<f32>() {
            if (0.0..=8.0).contains(&position) {
                let param = self.nav.clip_view.synth_param_cursor;
                self.nav.set_synth_param(param, position / 8.0);
                self.send_panel_param(param);
                return Some(true);
            }
        }
        let positions = match set.bars() {
            2 => registration::parse::<2>(text).map(|bars| bars.to_vec()),
            _ => registration::parse::<9>(text).map(|bars| bars.to_vec()),
        };
        match positions {
            Ok(positions) => {
                self.as_one_step(|app| {
                    for (bar, position) in positions.into_iter().enumerate() {
                        app.pull_drawbar(set.first() + bar, position);
                    }
                });
                Some(true)
            }
            Err(error) => {
                self.flash(error.message());
                Some(true)
            }
        }
    }
}
