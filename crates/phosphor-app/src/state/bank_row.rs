//! NavState methods: the bank row over a one-knob program control.
//!
//! The Junos, the Jupiter, the phosphor synth and the CS-80 keep their
//! programs on one patch control numbered in banks, and `h`/`l` step it
//! round the bank it is in (see `crate::program_bank`). With nothing on
//! the screen saying so, a player stepping a Juno-106 heard the same eight
//! patches come round and could not find the other 120. So the panel draws
//! a bank row over that control, and the cursor can stand on it: `k` from
//! the patch goes up onto its bank, `j` comes back down, and `h`/`l` there
//! turn the same control a bank at a time — the stride `H`/`L` gives from
//! the patch row. Nothing is saved for it: it is the patch control, read
//! and turned another way, so every song opens as it always did.

use super::*;
use crate::program_bank;

impl NavState {
    /// The program control the open panel draws a bank row over, if any.
    #[must_use]
    pub fn bank_row_here(&self) -> Option<usize> {
        program_bank::bank_row(self.panel()?.instrument)
    }

    /// Whether the cursor is on that bank row.
    #[must_use]
    pub fn on_bank_row(&self) -> bool {
        self.clip_view.on_bank && self.bank_row_here() == Some(self.clip_view.synth_param_cursor)
    }

    /// The cursor onto the bank row over control `program`, or onto the
    /// control itself — what a click on either row does.
    pub fn point_at_control(&mut self, program: usize, bank: bool) {
        let last = self.panel_len().saturating_sub(1);
        let view = &mut self.clip_view;
        // Moving off a held control lets go of it, as Esc does.
        if view.synth_param_cursor != program || view.on_bank != bank {
            view.synth_locked = false;
        }
        view.synth_param_cursor = program.min(last);
        view.on_bank = bank;
    }

    /// One step of the panel's cursor, down the list or up it: up from the
    /// program control onto its bank row, down from the bank row onto the
    /// program control, and between controls otherwise, stopping at the
    /// ends. The one walk `j`/`k` take on the panel, the strip and the face.
    pub fn step_panel_cursor(&mut self, down: bool) {
        let cursor = self.clip_view.synth_param_cursor;
        if self.bank_row_here() == Some(cursor) {
            match (down, self.clip_view.on_bank) {
                (false, false) => {
                    self.clip_view.on_bank = true;
                    return;
                }
                (true, true) => {
                    self.clip_view.on_bank = false;
                    return;
                }
                // Up off the bank row from the first control: the top.
                (false, true) if cursor == 0 => return,
                _ => {}
            }
        }
        self.clip_view.on_bank = false;
        if down {
            if cursor + 1 < self.panel_len() {
                self.clip_view.synth_param_cursor = cursor + 1;
            }
        } else {
            self.clip_view.synth_param_cursor = cursor.saturating_sub(1);
        }
    }

    /// The program the panel is on, counted through every bank, while the
    /// cursor is on a program or bank control: what a turn is measured
    /// from, for [`Self::program_turn_message`].
    #[must_use]
    pub fn program_before_turn(&self) -> Option<usize> {
        let view = self.panel()?;
        let at = self.clip_view.synth_param_cursor;
        program_bank::turn(view.instrument, at, true, true)?;
        program_bank::selected(view.instrument, view.params)
    }

    /// What to tell the player after a turn of the control under the cursor
    /// (`up`, `coarse` for the stride) moved the panel from program
    /// `before`: the bank's start come round to, or the bank landed in.
    #[must_use]
    pub fn program_turn_message(&self, before: Option<usize>, up: bool, coarse: bool) -> Option<String> {
        let view = self.panel()?;
        let at = self.clip_view.synth_param_cursor;
        let turn = program_bank::turn(view.instrument, at, up, coarse || self.on_bank_row())?;
        let after = program_bank::selected(view.instrument, view.params)?;
        program_bank::turn_message(view.instrument, before?, after, turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::juno::j106;

    fn juno106() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("j106", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Juno106);
        track.synth_params = j106::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav.focused_pane = Pane::ClipView;
        nav.clip_view.clip_tab = ClipTab::InstConfig;
        nav.clip_view.focus = ClipViewFocus::PianoRoll;
        nav
    }

    fn patch(nav: &NavState) -> usize {
        j106::patch_index(nav.panel().unwrap().params[j106::P_PATCH])
    }

    /// `k` from the patch goes up onto its bank row and `j` comes back;
    /// `h`/`l` on the bank row step whole banks and keep the place in the
    /// bank, and on the patch row step round the bank.
    #[test]
    fn the_bank_row_is_walked_onto_and_turns_banks() {
        let mut nav = juno106();
        nav.clip_view.synth_param_cursor = j106::P_PATCH;
        nav.adjust_synth_param(PANEL_STEP);
        nav.adjust_synth_param(PANEL_STEP);
        assert_eq!(patch(&nav), 2, "A13");
        nav.move_up();
        assert!(nav.on_bank_row(), "k from the patch is the bank row");
        nav.move_up();
        assert!(nav.on_bank_row(), "the top stays the top");
        nav.adjust_synth_param(PANEL_STEP);
        assert_eq!(patch(&nav), 10, "l on the bank row is A23");
        nav.adjust_synth_param(-PANEL_STEP);
        nav.adjust_synth_param(-PANEL_STEP);
        let last_bank_start = j106::PATCH_COUNT - j106::BANK_SIZES[j106::BANK_COUNT - 1];
        assert_eq!(patch(&nav), last_bank_start + 2, "h from A1 comes round to the last bank, on its third");
        nav.move_down();
        assert!(!nav.on_bank_row(), "j from the bank row is the patch");
        assert_eq!(nav.clip_view.synth_param_cursor, j106::P_PATCH);
        nav.move_down();
        assert_eq!(nav.clip_view.synth_param_cursor, j106::P_PATCH + 1, "and on down the panel");
        nav.move_up();
        assert!(!nav.on_bank_row(), "up onto the patch lands on the patch, not its bank");
    }

    /// The flash at the turn that comes round, and at a bank change; none
    /// for a step inside the bank.
    #[test]
    fn a_turn_that_comes_round_says_so() {
        let mut nav = juno106();
        let turn = |nav: &mut NavState, up: bool, coarse: bool| {
            let before = nav.program_before_turn();
            if coarse { nav.stride_synth_param(up) } else { nav.adjust_synth_param(if up { PANEL_STEP } else { -PANEL_STEP }) };
            nav.program_turn_message(before, up, coarse)
        };
        assert_eq!(turn(&mut nav, true, false), None, "A11 to A12 is plain");
        for _ in 0..6 {
            turn(&mut nav, true, false);
        }
        let round = turn(&mut nav, true, false).expect("A18 to A11 comes round");
        assert!(round.starts_with("bank A1 starts over"), "{round}");
        assert!(round.contains("1/8 Brass") && round.ends_with("H/L for bank A2"), "{round}");
        let bank = turn(&mut nav, true, true).expect("a bank change is said");
        assert_eq!(bank, "bank A2 \u{00b7} 1/8 Organ I");
    }
}
