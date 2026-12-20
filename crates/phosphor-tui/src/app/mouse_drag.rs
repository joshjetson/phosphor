//! A press held and dragged: the one gesture behind every drag.
//!
//! A press on something that can be dragged takes hold of it — a [`Grab`]:
//! what was pressed, where, with which button and keys held, and where the
//! pointer has got to since. Moving the pointer only stores where it is
//! (see `Mouse::follow`); once a pass, the grab is settled — the thing is
//! moved to the pointer through the same functions its keys call, a step
//! per key's worth of movement — and letting go settles it a last time and
//! puts it down.
//!
//! Every step a drag takes lands on the undo stack as the keys' steps do,
//! and is folded as it goes into the step the press made, so the whole
//! gesture is one press of `u` (see `NavState::fold_undo_since`). A key
//! pressed mid-drag lets go first, so the key acts on the song as the drag
//! left it.

use crossterm::event::{MouseButton, MouseEvent};

use super::*;
use crate::ui::hit::Target;

/// What a press took hold of, and how far the drag has taken it.
pub(crate) struct Grab {
    /// What was pressed, and with which button.
    pub(crate) target: Target,
    pub(crate) button: MouseButton,
    /// Where the pointer is now, and where it was when the grab was last
    /// settled — at first, where the press landed. Nothing moves until it
    /// leaves that cell, so a press let go where it landed is a click.
    pub(crate) at: (u16, u16),
    settled: (u16, u16),
    /// The button has come up: the next settle is the last.
    pub(crate) released: bool,
    /// The undo stack's newest step when the press came, which the steps
    /// the gesture makes are folded back to.
    undo_mark: u64,
    /// Where the press landed in the thing's own terms — a column and a
    /// pitch, a tick, a step — and how far the drag has moved it in them.
    pub(crate) origin: (i64, i64),
    pub(crate) moved: (i64, i64),
    /// The press opened a mode that letting go closes again.
    pub(crate) opened: bool,
    /// A note the press is sounding, ended when the pointer leaves its key
    /// or the button comes up.
    pub(crate) sounding: Option<u8>,
    /// The press was the second of a double click on a value, answered as
    /// one when the button comes up without a drag — see `press_control`.
    pub(crate) double: bool,
}

impl App {
    /// Take hold of `target` as `event` pressed it, at `origin` in the
    /// thing's own terms. The press itself is the caller's to answer; this
    /// only starts the drag.
    pub(crate) fn take_hold(&mut self, target: Target, event: &MouseEvent, origin: (i64, i64)) -> &mut Grab {
        let at = (event.column, event.row);
        // Folded back to here unless the press began earlier — see
        // `press_editor`, which counts the press's own step in.
        let undo_mark = self.nav.undo_stack.newest_id();
        self.mouse.grab.insert(Grab {
            target,
            button: match event.kind {
                crossterm::event::MouseEventKind::Down(button) => button,
                _ => MouseButton::Left,
            },
            at,
            settled: at,
            released: false,
            undo_mark,
            origin,
            moved: (0, 0),
            opened: false,
            sounding: None,
            double: false,
        })
    }

    /// Bring what is held to the pointer, and put it down if the button
    /// has come up. Once a pass, after the events are drained, and before
    /// any press or key — so the drag is where the pointer last was when
    /// anything else happens.
    pub(crate) fn settle_grab(&mut self) {
        let Some(mut grab) = self.mouse.grab.take() else { return };
        if grab.at != grab.settled {
            grab.settled = grab.at;
            self.drag(&mut grab);
            self.fold_grab(&mut grab);
        }
        // A question the drag raised — unfreeze this track? — ends it.
        if grab.released || self.nav.question_is_up() {
            self.put_down(grab);
        } else {
            self.mouse.grab = Some(grab);
        }
    }

    /// Let go of whatever is held, wherever the pointer is: the button
    /// came up, a key was pressed, or another press came.
    pub(crate) fn let_go(&mut self) {
        if let Some(grab) = self.mouse.grab.as_mut() {
            grab.released = true;
        }
        self.settle_grab();
    }

    /// The pointer moved with `grab` held: through the editor it belongs
    /// to.
    fn drag(&mut self, grab: &mut Grab) {
        match grab.target {
            Target::RollCell { .. } | Target::Note(_) | Target::NoteEnd(_) => self.drag_roll(grab),
            Target::LaneCell { .. } => self.drag_lane(grab),
            Target::PianoKey(..) => self.drag_keys(grab),
            Target::Step(..) => self.drag_steps(grab),
            Target::Track(_, crate::state::TrackElement::Clip(_)) | Target::ClipEdge(..) => self.drag_clip(grab),
            Target::Brace(_) => self.drag_brace(grab),
            target if Self::drags_control(target) => self.drag_control(grab),
            _ => {}
        }
    }

    /// The gesture is over: the note it sounded ends, what it held is let
    /// go, and what it did is one step.
    fn put_down(&mut self, grab: Grab) {
        if let Some(note) = grab.sounding {
            self.play_live_note(note, false);
        }
        // A clip, a fader or the tempo the drag held is let go, as Esc
        // lets go of it — never while a question is up, which the Esc
        // would answer.
        let held = match grab.target {
            Target::Track(..) | Target::ClipEdge(..) => self.nav.element_locked,
            Target::Transport(_) => self.nav.transport_ui.editing,
            _ => false,
        };
        if grab.opened && held && !self.nav.question_is_up() {
            self.press_code(KeyCode::Esc, KeyModifiers::NONE);
        }
        let _ = self.nav.fold_undo_since(grab.undo_mark);
        self.nav.end_undo_gesture();
        // A value's double click, when the press did not become a drag.
        if grab.double && grab.moved == (0, 0) {
            self.click(grab.target, true);
        }
    }

    /// Fold what the gesture has done so far into one step. Called after
    /// every key's worth of a long drag too, so a flick across a hundred
    /// beats never pushes the press's own step off the end of the history.
    pub(super) fn fold_grab(&mut self, grab: &mut Grab) {
        grab.undo_mark = self.nav.fold_undo_since(grab.undo_mark);
    }

    /// A press on something a drag can follow, answered by its editor.
    /// Answers whether it was one; the rest are plain clicks.
    pub(crate) fn press_editor(&mut self, target: Target, event: &MouseEvent, double: bool) -> bool {
        // What the press does — a note drawn, a step written — and the
        // drag after it are one step.
        let mark = self.nav.begin_undo_gesture();
        match target {
            Target::RollCell { .. } | Target::Note(_) | Target::NoteEnd(_) => self.press_roll(target, event),
            Target::LaneCell { col, value } => self.press_lane(target, event, col, value),
            Target::PianoKey(_, note) => self.press_key(target, event, note),
            Target::Step(..) | Target::SeqLane(_) => self.press_step(target, event),
            Target::Track(track, crate::state::TrackElement::Clip(clip)) if !double => {
                self.press_clip(target, event, track, clip)
            }
            Target::ClipEdge(track, clip, _) => self.press_clip(target, event, track, clip),
            Target::Brace(_) | Target::Section(_) => self.press_ruler(target, event),
            target if Self::drags_control(target) => self.press_control(target, event, double),
            _ => return false,
        }
        if let Some(grab) = self.mouse.grab.as_mut() {
            grab.undo_mark = mark;
        }
        true
    }
}
