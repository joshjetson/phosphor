//! App methods: the lane's control picker — `c` on a lane, or a double
//! click on its header — and the lane it shows.
//!
//! While it is up it has every key, as the sidechain picker does: j/k (or
//! the arrows, or the wheel) walk it, `/` finds a control by name (n and
//! N the next and the one before), Enter or a click chooses, Esc or a click
//! off it puts it away with nothing changed. See
//! `phosphor_app::envelope::picker`.

use crossterm::event::{KeyCode, KeyEvent};
use phosphor_app::envelope::{self, picker::Picker};

use super::*;

impl App {
    /// `c`: the picker for the cursor's track, on the control its lane
    /// shows now.
    pub(crate) fn open_lane_picker(&mut self) {
        let here = self.nav.track_cursor;
        if !self.nav.tracks.get(here).is_some_and(envelope::takes_lanes) {
            return self.flash(envelope::Refusal::NotATrack.words());
        }
        self.nav.automation.picker = Some(Picker::new(&self.nav, here));
    }

    /// One key while the picker is up; answers whether it took it. It
    /// takes every key, so nothing behind it moves while it is open.
    pub(crate) fn lane_picker_key(&mut self, key: KeyEvent) -> bool {
        let Some(picker) = self.nav.automation.picker.as_mut() else { return false };
        if let Some(search) = picker.search.as_mut() {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => picker.search = None,
                KeyCode::Backspace => {
                    search.text.pop();
                    picker.find(true, false);
                }
                KeyCode::Char(c) => {
                    search.text.push(c);
                    picker.find(true, false);
                }
                KeyCode::Down => picker.step(true),
                KeyCode::Up => picker.step(false),
                _ => {}
            }
            return true;
        }
        match key.code {
            KeyCode::Esc => self.nav.automation.picker = None,
            KeyCode::Char('j') | KeyCode::Down => picker.step(true),
            KeyCode::Char('k') | KeyCode::Up => picker.step(false),
            KeyCode::Char('/') => picker.search = Some(phosphor_app::state::control_search::ControlSearch::new(picker.cursor)),
            KeyCode::Char('n') => picker.find(true, true),
            KeyCode::Char('N') => picker.find(false, true),
            KeyCode::Enter => self.choose_pick_line(None),
            _ => {}
        }
        true
    }

    /// Line `line` of the picker chosen — or the cursor's, for `None`:
    /// its lane shown under the track, the picker put away.
    pub(crate) fn choose_pick_line(&mut self, line: Option<usize>) {
        let Some(picker) = self.nav.automation.picker.as_mut() else { return };
        if let Some(line) = line {
            picker.cursor = line.min(picker.choices.len().saturating_sub(1));
        }
        let Some(choice) = picker.current().cloned() else { return };
        let index = picker.track;
        self.nav.automation.picker = None;
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        match envelope::show_param(track, choice.param) {
            Ok(_) => {
                self.nav.automation.held = None;
                let name = phosphor_app::state::elide_right(&choice.label, 20);
                self.flash(format!("lane shows {name} \u{00b7} Enter draws on it"));
            }
            Err(refusal) => self.flash(refusal.words()),
        }
    }

    /// The pointer resting on line `line`: the cursor there.
    pub(crate) fn point_pick_line(&mut self, line: usize) {
        if let Some(picker) = self.nav.automation.picker.as_mut() {
            picker.cursor = line.min(picker.choices.len().saturating_sub(1));
        }
    }
}
