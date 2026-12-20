//! The mouse on lists: every list a click walks the way the arrows walk it.
//!
//! A click on a row presses ↓ or ↑ until the list's own cursor stands on
//! it, so whatever moving does there — a card following the row, a scroll,
//! a family's rows coming up — happens as it does for the keys. A double
//! click is Enter on it: an effect opens, a preset loads, a version asks
//! to come back. The add browser's columns are reached with ← and → first.

use phosphor_app::device::sections::section_of;
use phosphor_app::state::add_browser::Column;

use super::*;
use crate::ui::hit::{List, ViewTab};

/// The most presses a click walks a list by.
const WALK_LIMIT: usize = 512;

impl App {
    /// A click on row `row` of `list`; `double` when it is the second.
    pub(super) fn click_row(&mut self, list: List, row: usize, double: bool) {
        if !self.walk_to_row(list, row) {
            return;
        }
        // A section and a device are reached by the click alone: there is
        // nothing more for Enter to do on them.
        if double && !matches!(list, List::Sections | List::Devices) {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
    }

    /// Row `row` of `list`, then `key` pressed on it: a slot's bypass, a
    /// browser row's star.
    pub(super) fn click_row_key(&mut self, list: List, row: usize, key: char) {
        if self.walk_to_row(list, row) {
            self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
        }
    }

    /// The wheel over `list`: its cursor down or up a row, as the arrows
    /// move it. Not the clip view's own lists, whose arrows would first
    /// have to take the keys from the pane that has them: the wheel never
    /// moves the keys from pane to pane.
    pub(super) fn wheel_list(&mut self, list: List, down: bool) {
        if matches!(list, List::Sections | List::Rack | List::Devices) || !self.reach_list(list) {
            return;
        }
        self.press_code(if down { KeyCode::Down } else { KeyCode::Up }, KeyModifiers::NONE);
    }

    /// The keys' cursor walked onto `row` of `list`. Answers whether it
    /// stands there now: a list can refuse, as a held control refuses j.
    fn walk_to_row(&mut self, list: List, row: usize) -> bool {
        if !self.reach_list(list) {
            return false;
        }
        let (down, up) = match list {
            List::Devices => (KeyCode::Char('}'), KeyCode::Char('{')),
            _ => (KeyCode::Down, KeyCode::Up),
        };
        // Each press moves the cursor a row; one that does not move it has
        // met the end of the list. A row is always on the screen, so the
        // walk is a screenful at most — the cap is only a backstop.
        for _ in 0..WALK_LIMIT {
            let Some(now) = self.row_cursor(list).filter(|&now| now != row) else { break };
            self.press_code(if row > now { down } else { up }, KeyModifiers::NONE);
            if self.row_cursor(list) == Some(now) {
                break;
            }
        }
        self.row_cursor(list) == Some(row)
    }

    /// The keys put where `list` takes them: its tab in the clip view, its
    /// column in the add browser. Answers whether they are there.
    fn reach_list(&mut self, list: List) -> bool {
        // The index stands beside the `[inst]` tab it indexes; Tab round
        // to the column would take that tab away, so the keys step across
        // to it as `l` steps back.
        if list == List::Sections {
            if self.reach(Pane::ClipView) && self.nav.synth_column_is_index() {
                self.nav.clip_view.focus = ClipViewFocus::FxPanel;
            }
            return self.nav.clip_view.focus == ClipViewFocus::FxPanel && self.nav.synth_column_is_index();
        }
        let tab = match list {
            List::Rack => Some(ViewTab::Side(FxPanelTab::TrackFx)),
            List::Devices => Some(ViewTab::Main(self.nav.clip_view.clip_tab)),
            _ => None,
        };
        if let Some(tab) = tab {
            self.open_tab(tab);
            // Refused — Tab is, past a held control: the keys stay put.
            if !self.on_tab(tab) {
                return false;
            }
        }
        let column = match list {
            List::Families => Column::Families,
            List::Items => Column::List,
            List::Patches => Column::Patches,
            _ => return true,
        };
        // Three columns: two presses reach any of them.
        for _ in 0..2 {
            let now = self.nav.instrument_modal.column;
            if now == column {
                break;
            }
            let left = matches!((now, column), (Column::Patches, _) | (Column::List, Column::Families));
            self.press_code(if left { KeyCode::Left } else { KeyCode::Right }, KeyModifiers::NONE);
        }
        self.nav.instrument_modal.column == column
    }

    /// Where the keys' cursor stands in `list`, while it is on the screen.
    fn row_cursor(&self, list: List) -> Option<usize> {
        let nav = &self.nav;
        Some(match list {
            List::Sections => section_of(&nav.panel_sections(), nav.clip_view.synth_param_cursor)?,
            List::Rack => nav.clip_view.fx_cursor.min(nav.rack_len().checked_sub(1)?),
            List::Devices => {
                let open = nav.device_open()?;
                nav.devices().iter().position(|&d| d == open)?
            }
            List::FxMenu => nav.fx_menu.cursor,
            List::Presets => nav.preset_modal.cursor,
            List::Files => nav.file_picker.cursor,
            List::Versions => nav.versions.cursor,
            List::History => nav.history.cursor(&nav.undo_stack),
            List::Plugins => nav.plugin_browser()?.cursor,
            List::Families => {
                let modal = &nav.instrument_modal;
                modal.families().iter().position(|&f| f == modal.family)?
            }
            List::Items => nav.instrument_modal.cursor,
            List::Patches => nav.instrument_modal.patch_cursor,
            List::Drills => nav.practice.cursor,
        })
    }
}
