//! App methods: the right-click menu on an instrument's program control.
//!
//! A right-click (on a Mac, a Ctrl+click too) on the patch control, on the
//! bank row over it or on a bank knob opens the program menu: the bank
//! after or before, the patch after or before in its bank, and a bank
//! picked by name. Each runs the keys' own function on that control — the
//! stride, the turn, the typed value — so the bank's rule, the undo step
//! and the words said after are the keys'.

use super::*;
use crate::state::context_menu::{ContextMenu, MenuAction, Scope, Standing};
use crate::ui::hit::{Control, Target};
use phosphor_app::{factory, program_bank};

impl App {
    /// The instrument control `target` is, when it is a program or bank
    /// control: the one a right-click there opens the program menu for.
    pub(super) fn program_menu_control(&self, target: Target) -> Option<Control> {
        let Target::Control(control) = target else { return None };
        let instrument = self.nav.panel()?.instrument;
        let index = match control {
            Control::Bank(_) | Control::StripBank(_) => return Some(control),
            Control::Inst(i) | Control::Strip(i) => i,
            _ => return None,
        };
        program_bank::turn(instrument, index, true, true).map(|_| control)
    }

    /// The program menu for `control`, at `at`: the cursor put on the
    /// control as a click puts it, then the menu over it.
    pub(super) fn open_program_menu(&mut self, control: Control, at: (u16, u16)) {
        self.click_control(control, false);
        let Some(view) = self.nav.panel() else { return };
        let instrument = view.instrument;
        let program = factory::patch_selector(instrument).unwrap_or(0);
        let reading = crate::ui::selector_label(&self.nav, Some(instrument), view.params, program).unwrap_or_default();
        let title = phosphor_app::state::elide_right(&format!("{} {reading}", instrument.label()), 24);
        // Where there is one bank, there is no bank to step to or pick.
        let one_bank = program_bank::banks(instrument).is_some_and(|banks| banks.len() == 1);
        let standing = Scope::Program
            .lines()
            .iter()
            .map(|line| match line {
                crate::state::context_menu::Line::Item {
                    action: MenuAction::NextBank | MenuAction::PrevBank | MenuAction::PickBank,
                    ..
                } => Standing { dim: one_bank, state: None },
                _ => Standing::default(),
            })
            .collect();
        self.nav.context_menu = Some(ContextMenu::new(Scope::Program, title, self.nav.track_cursor, at, standing));
    }

    /// An item of the program menu, run on the panel the menu was opened
    /// over: the patch items on the patch control itself, the bank items
    /// as its stride, a bank picked by name on the bank row (or the bank
    /// knob, where the instrument has one).
    pub(super) fn run_program_item(&mut self, action: MenuAction) {
        let Some(instrument) = self.nav.panel().map(|view| view.instrument) else { return };
        let program = factory::patch_selector(instrument).unwrap_or(0);
        match action {
            MenuAction::NextBank | MenuAction::PrevBank => {
                self.nav.point_at_control(program, false);
                self.stride_synth(action == MenuAction::NextBank);
            }
            MenuAction::NextPatch | MenuAction::PrevPatch => {
                self.nav.point_at_control(program, false);
                self.turn_synth(if action == MenuAction::NextPatch { 1 } else { -1 });
            }
            MenuAction::PickBank => {
                match (program_bank::bank_row(instrument), program_bank::bank_control(instrument)) {
                    (Some(program), _) => self.nav.point_at_control(program, true),
                    (None, Some(bank)) => self.nav.point_at_control(bank, false),
                    (None, None) => return,
                }
                self.ask_control_value();
            }
            _ => {}
        }
    }
}
