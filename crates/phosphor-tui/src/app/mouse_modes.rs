//! A click and the mode the keys are in.
//!
//! The keys and the mouse work together at all times, with nothing to
//! switch. A click on something a mode has no hold over leaves the mode the
//! way the mode's own key out leaves it — keeping everything that key
//! keeps — and then does its job, in the one press: the ruler closes with
//! a carried point put down, the loop brace lets go with the brace where it
//! is, a control search keeps the control it found, a waiting controller
//! learn is called off. A control held with Enter is let go of as Esc lets
//! go of it, and its value stays. What reaches through a mode by key
//! reaches through it by click: the hint bar, whatever lies over the
//! screen, a section's jump, play and stop.
//!
//! Edit mode keeps a click on a note — the note cursor goes there — and
//! leaves for anything else. A click on an empty cell only leaves: a note
//! drawn by the click that ended a mode would be a surprise.
//!
//! Three modes stand. The computer keyboard (Ctrl+K) stays on, as
//! Ableton's does under the mouse: a key a click presses does the click's
//! job, never plays (see `App::press_code`) — only a hint on the bottom
//! bar is the very key it names (`App::press_typed`), so its `esc` leaves
//! the keyboard and its `z` drops an octave. Source mode belongs to its pad
//! and stands while the player is elsewhere, as Tab already leaves it, a
//! take running on. The chop screen stands too: its Esc throws the plan
//! away.

use super::*;
use crate::state::EditSubMode;
use crate::ui::hit::Target;

/// The most presses of Esc a hold takes to let go: a band held on one of its
/// controls lets go of the control, then of the band.
const LET_GO_PRESSES: usize = 3;

impl App {
    /// Before a press on `target` acts: the way made for it. Answers
    /// whether the press was used up here, as a click in edit mode is.
    /// `right` is the right button's press, which deletes in the editors.
    pub(super) fn make_way(&mut self, target: Target, right: bool) -> bool {
        if Self::reaches_through(target) {
            return false;
        }
        self.keep_depth_for(target);
        if self.nav.midi_learn.armed.is_some() {
            self.cancel_learn();
            self.flash("learn cancelled");
        }
        // Enter's way out of a search, which keeps the control it found:
        // a field that loses the focus keeps what it found.
        self.nav.control_search = None;
        // The ruler's own strip, and the bar numbers under it, keep it up:
        // a click there moves its cursor.
        if self.nav.ruler.open && !matches!(target, Target::Strip(_) | Target::Ruler) {
            self.close_ruler();
        }
        // The brace's own mode lets its brace be dragged, and a new one be
        // drawn on the bar numbers.
        if self.nav.loop_editor.active && !matches!(target, Target::Brace(_) | Target::Ruler) {
            self.nav.loop_editor.unfocus();
        }
        if self.nav.clip_view.piano_roll.edit_mode {
            return self.click_in_edit_mode(target, right);
        }
        if !self.is_picked(target) && !self.within_hold(target) {
            self.let_go_of_held();
        }
        false
    }

    /// Whether a click on `target` passes every mode by, as its key does:
    /// the hint bar's keys, whatever lies over the screen, a section's
    /// jump (`'` and a digit work in every mode) and play and stop.
    pub(super) fn reaches_through(target: Target) -> bool {
        matches!(
            target,
            Target::Key(..)
                | Target::Cover
                | Target::Dismiss
                | Target::Sheet
                | Target::MenuRow(_)
                | Target::ContextRow(_)
                | Target::SideRow(_)
                | Target::SourceRow(_)
                // The wavetable's source and routings lists lie over the
                // screen as a menu does, and hold the keys while they are up.
                | Target::Row(crate::ui::hit::List::ModSources | crate::ui::hit::List::Routings, _)
                | Target::Answer(_)
                | Target::Section(_)
                | Target::PlayStop
                // The playground covers the song's screen, and every mode
                // of it: a control held there is let go of by its own Esc,
                // never by a click here that would press the playground's.
                | Target::Playground(_)
        )
    }

    /// A click while edit mode is on. A note keeps the mode, and the note
    /// cursor goes onto it, a selection first put down as Esc puts it down
    /// with every move kept; the right button then deletes it, as `d`
    /// does. Anything else leaves the mode as Esc does — an empty cell
    /// with nothing more, the rest to do their job.
    fn click_in_edit_mode(&mut self, target: Target, right: bool) -> bool {
        let note = match target {
            Target::Note(i) | Target::NoteStart(i) | Target::NoteEnd(i) => {
                self.nav.active_clip().and_then(|clip| clip.notes.get(i)).map(|n| (i, n.note))
            }
            _ => None,
        };
        let Some((i, pitch)) = note.filter(|_| self.reach(Pane::ClipView)) else {
            self.exit_edit_mode();
            return matches!(target, Target::RollCell { .. });
        };
        if self.nav.clip_view.piano_roll.edit_sub != EditSubMode::Navigate {
            self.put_down_edit_selection();
        }
        self.put_edit_cursor(i, pitch);
        if right {
            self.press_code(KeyCode::Char('d'), KeyModifiers::NONE);
        }
        true
    }

    /// Let go of the control the keys hold, as Esc lets go of it, so a
    /// click that has moved on leaves nothing turning under h and l. Not
    /// while a section jump waits for its bar line: that takes Esc as
    /// "never mind", and the jump is kept rather than lost. Pressed as a
    /// button presses it, so the computer keyboard stays on.
    fn let_go_of_held(&mut self) {
        for _ in 0..LET_GO_PRESSES {
            if !self.holds_a_control() || self.engine.transport.pending_jump().is_some() {
                return;
            }
            self.press_code(KeyCode::Esc, KeyModifiers::NONE);
        }
    }

    /// Whether the keys hold a control where they are now, so Esc lets
    /// go of it: the tempo or the key, a track's fader, pan, send or clip,
    /// a held column, note or stretch in the piano roll, or a tab's knob.
    fn holds_a_control(&self) -> bool {
        let nav = &self.nav;
        let cv = &nav.clip_view;
        let roll = &cv.piano_roll;
        // The mixer covers the panes: its own hold is the one.
        if nav.mixer.open {
            return nav.mixer.held;
        }
        match nav.focused_pane {
            Pane::Transport => nav.transport_ui.editing,
            Pane::Tracks => nav.element_locked,
            Pane::ClipView => match cv.focus {
                ClipViewFocus::FxPanel => cv.fx_panel_tab == FxPanelTab::Synth && cv.synth_locked,
                // The chop screen and source mode take the pads tab's keys,
                // and their Esc is not a letting go.
                ClipViewFocus::PianoRoll if cv.clip_tab == ClipTab::Pads => {
                    nav.tab_holds_a_control() && nav.chop_here().is_none() && !self.in_sampler_source()
                }
                ClipViewFocus::PianoRoll if cv.clip_tab == ClipTab::PianoRoll => {
                    !nav.clip_view_is_audio() && (roll.focus != PianoRollFocus::Navigation || roll.highlight_locked)
                }
                ClipViewFocus::PianoRoll => nav.tab_holds_a_control(),
            },
        }
    }
}
