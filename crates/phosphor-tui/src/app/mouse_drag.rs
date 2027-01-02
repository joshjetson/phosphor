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
//! left it — all but Esc, which calls the drag off: what the gesture did,
//! the press's own work included, is taken back as `u` would take it and
//! left off the redo list, as Esc mid-drag does in every DAW.

use std::time::Instant;

use crossterm::event::{MouseButton, MouseEvent};
use phosphor_app::state::ChopMark;
use ratatui::layout::Rect;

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
    /// Where the press landed, for a drag that waits to start until the
    /// pointer is well away from it.
    pub(crate) pressed: (u16, u16),
    /// The button has come up: the next settle is the last.
    pub(crate) released: bool,
    /// The undo stack's newest step when the press came, which the steps
    /// the gesture makes are folded back to.
    undo_mark: u64,
    /// The same, kept as the press left it: a long drag's folds move
    /// `undo_mark` on, and Esc takes back everything after this.
    press_mark: u64,
    /// The chop's cuts and cursor as the press found them. The chop is a
    /// plan, not on the undo stack until it lands, so this is what Esc
    /// puts back.
    pub(crate) cuts_before: Option<ChopMark>,
    /// The press held Alt or Ctrl on a clip: the drop lays a copy, and the
    /// clip stays where it is.
    pub(crate) copy: bool,
    /// Let go where it was pressed, the press adds the clip to the
    /// selection or takes it away: Ctrl or Alt — on a Mac, Shift or
    /// Option, whichever the terminal passes through.
    pub(crate) toggle: bool,
    /// The press held Alt (Option) on the bar numbers: the brace it drags
    /// or draws goes free of the grid, as Ableton's Cmd and Logic's Ctrl
    /// let a drag off the snap.
    pub(crate) free: bool,
    /// A Mac's Ctrl+press, the right-click: let go where it was pressed —
    /// or a cell beside it on its row — it opens the menu, as a
    /// right-click there would.
    pub(crate) menu: bool,
    /// Where a clip carried by its body would land — the track and the
    /// tick it would start on — while its outline follows the pointer.
    /// `None` until it has been carried.
    pub(crate) landing: Option<(usize, i64)>,
    /// That landing would be refused: the outline is drawn in red.
    pub(crate) refused: bool,
    /// What the magnet pulled the carried clip, or the dragged edge, onto.
    pub(crate) pull: Option<crate::state::magnet::Pull>,
    /// The landing outlined over the lanes, as the last frame placed them:
    /// the pressed clip's, and those of the clips selected with it, by the
    /// track each lands on.
    pub(crate) ghost: Option<Rect>,
    pub(crate) others: Vec<(usize, Rect)>,
    /// The clips a press on a clip carries, by name (track id and start,
    /// see `NavState::clip_name`): the pressed one first, then the others
    /// selected with it. A take landing mid-drag can renumber a track's
    /// clips; a name still finds the clip that was pressed.
    pub(crate) set: Vec<(usize, i64)>,
    /// The clip the cursor was on before the press, for a Ctrl+click that
    /// adds the pressed one to the selection beside it.
    pub(crate) before: Option<(usize, usize)>,
    /// A press on an empty stretch of lane: the box drawn from it, on the
    /// screen, that the clips it meets are selected by.
    pub(crate) band: Option<Rect>,
    /// A clip held past the top or bottom of the tracks pane: when the rows
    /// next scroll under it.
    pub(crate) edge_due: Option<Instant>,
    /// The rows scrolled under a pointer that has not moved: the next
    /// settle reads what it is over afresh, from the frame that shows it.
    pub(crate) stale: bool,
    /// The pointer has left the cell the press landed in: a drag, not a
    /// click, whatever it went on to do.
    pub(crate) travelled: bool,
    /// Where the press landed in the thing's own terms — a column and a
    /// pitch, a tick, a step — and how far the drag has moved it in them.
    pub(crate) origin: (i64, i64),
    pub(crate) moved: (i64, i64),
    /// The press opened a mode that letting go closes again.
    pub(crate) opened: bool,
    /// A note the press is sounding, ended when the pointer leaves its key
    /// or the button comes up.
    pub(crate) sounding: Option<u8>,
    /// The notes it sounds with the first: the rest of a Tonnetz
    /// triangle's chord — the minor third that makes it minor, or the
    /// other two pads.
    pub(crate) sounding_also: [Option<u8>; 2],
    /// The press was the second of a double click on a value, answered as
    /// one when the button comes up without a drag — see `press_control`.
    pub(crate) double: bool,
    /// Which way a control's drag goes — sideways or up and down — told
    /// by the first move off the press's cell and kept for the gesture,
    /// so a hand drifting off the line it started on turns nothing.
    pub(crate) axis: Option<Axis>,
    /// The press was on the empty cell after a short note — that cell, as
    /// a roll cell: let go there without a drag, it draws a note.
    pub(crate) after_short: Option<(i64, i64)>,
    /// A picture's handle pulled toward the pointer: how it is getting on,
    /// and whether it is still on its way when the pointer rests, so the
    /// next pass pulls it on (see `mouse_handles`).
    pub(crate) chase: super::mouse_handles::Chase,
    pub(crate) chasing: bool,
    /// A press on an automation lane's line between two points: the drag
    /// bends that segment rather than drawing a ramp.
    pub(crate) bends: bool,
}

/// The way a control's drag was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    Across,
    Up,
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
        // A knob recorded under the button is held until it comes up, not
        // let go after a rest (see `envelope::record`).
        self.nav.record_grab(true);
        self.mouse.grab.insert(Grab {
            target,
            button: match event.kind {
                crossterm::event::MouseEventKind::Down(button) => button,
                _ => MouseButton::Left,
            },
            at,
            settled: at,
            pressed: at,
            released: false,
            undo_mark,
            press_mark: undo_mark,
            cuts_before: None,
            copy: false,
            toggle: false,
            free: false,
            menu: false,
            landing: None,
            refused: false,
            pull: None,
            ghost: None,
            others: Vec::new(),
            set: Vec::new(),
            before: None,
            band: None,
            edge_due: None,
            stale: false,
            travelled: false,
            origin,
            moved: (0, 0),
            opened: false,
            sounding: None,
            sounding_also: [None; 2],
            double: false,
            axis: None,
            after_short: None,
            chase: super::mouse_handles::Chase::default(),
            chasing: false,
            bends: false,
        })
    }

    /// Bring what is held to the pointer, and put it down if the button
    /// has come up. Once a pass, after the events are drained, and before
    /// any press or key — so the drag is where the pointer last was when
    /// anything else happens.
    pub(crate) fn settle_grab(&mut self) {
        let Some(mut grab) = self.mouse.grab.take() else { return };
        // A Mac's Ctrl+click that wobbles a cell along its row is still the
        // click — the menu — not a copy laid a column over or a box of one
        // column; past that, it is the drag it always was.
        let wobble = grab.menu && !grab.travelled && grab.at.1 == grab.pressed.1 && grab.at.0.abs_diff(grab.pressed.0) <= 1;
        if !wobble && (grab.at != grab.settled || std::mem::take(&mut grab.stale)) {
            grab.settled = grab.at;
            // The hand on the mouse: a knob the drag turns may be recorded.
            self.open_input(phosphor_midi::clock::now_micros());
            self.drag(&mut grab);
            self.close_input();
            grab.travelled = true;
            self.fold_grab(&mut grab);
        }
        // Held at the tracks pane's edge, the rows scroll on a timer — once
        // a pass is often enough to keep time, and costs a comparison. A
        // handle still on its way to the pointer is pulled on the same way.
        let scrolled = !grab.released && self.edge_scroll(&mut grab);
        grab.stale = !grab.released && (scrolled || grab.chasing);
        // A question the drag raised — unfreeze this track? — ends it.
        if grab.released || self.nav.question_is_up() {
            self.put_down(grab, true);
        } else {
            self.mouse.grab = Some(grab);
        }
    }

    /// Esc while something is held: the drag called off. It is put down
    /// where it is, then everything the gesture did — the press's own work
    /// too, a note drawn or a copy's ghost — is taken back as `u` would
    /// take it, and left off the redo list: a cancelled drag never
    /// happened. Answers whether there was a drag to call off.
    ///
    /// Not when something else landed on the stack while the button was
    /// down — a take recorded on a loop pass, a controller's knob: undoing
    /// back to the press would take that with it, and a take is never
    /// thrown away by a key that means "never mind". The drag is kept, as
    /// any other key keeps it, and the bar says why.
    pub(crate) fn cancel_grab(&mut self) -> bool {
        let Some(grab) = self.mouse.grab.take() else { return false };
        let (mark, cuts) = (grab.press_mark, grab.cuts_before.clone());
        // A clip carried by its body, or a box drawn, has changed nothing
        // yet — the drop is what lands — so there is nothing to take back,
        // and whatever else landed meanwhile stays.
        if matches!(grab.target, Target::Track(..)) {
            self.put_down(grab, false);
            self.flash("drag cancelled \u{00b7} nothing changed");
            return true;
        }
        if self.nav.undo_stack.mixed_since(mark) {
            self.put_down(grab, true);
            self.flash("other changes landed mid-drag \u{00b7} drag kept");
            return true;
        }
        let wave = grab.target == Target::Wave;
        // A brace drawn on the bar numbers turned the loop on: off again.
        let loop_was_off = grab.target == Target::Ruler && grab.origin.1 == 0;
        self.put_down(grab, false);
        self.undo_back_to(mark);
        if loop_was_off && self.nav.loop_editor.enabled {
            self.nav.loop_editor.enabled = false;
            self.sync_loop_to_transport();
        }
        if let Some(cuts) = cuts {
            self.restore_chop(cuts);
        }
        if wave {
            self.stop_sampler_preview();
        }
        self.flash("drag cancelled \u{00b7} nothing changed");
        true
    }

    /// Every step since `mark` taken back as `u` takes it, and left off the
    /// redo list: what a drag did, unmade as if it never happened.
    pub(super) fn undo_back_to(&mut self, mark: u64) {
        let mut undone = 0;
        while self.nav.undo_stack.newest_id() > mark && self.step_back().is_some() {
            undone += 1;
        }
        for _ in 0..undone {
            let _ = self.nav.undo_stack.pop_redo();
        }
    }

    /// What the drag has done so far taken back, mid-gesture, as Esc takes
    /// it back — a clip's edge put back as it was pressed, so each step of
    /// the drag is worked out from there. Not when something else
    /// landed on the stack meanwhile, which that would take with it, as
    /// `cancel_grab` will not: answers whether it was taken back.
    pub(super) fn take_back(&mut self, grab: &mut Grab) -> bool {
        if self.nav.undo_stack.mixed_since(grab.press_mark) {
            return false;
        }
        self.undo_back_to(grab.press_mark);
        grab.undo_mark = grab.press_mark;
        grab.moved = (0, 0);
        true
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
            Target::RollCell { .. } | Target::Note(_) | Target::NoteStart(_) | Target::NoteEnd(_) => self.drag_roll(grab),
            Target::LaneCell { .. } => self.drag_lane(grab),
            Target::Overview => self.drag_overview(grab),
            Target::Drawbar { .. } => self.drag_drawbar(grab),
            Target::Ribbon => self.drag_ribbon(grab),
            Target::PianoKey(crate::ui::hit::KeyRoom::Face, _) => self.drag_face_key(grab),
            Target::PianoKey(..) => self.drag_keys(grab),
            Target::Triangle(_) | Target::PadTriangle(_) | Target::GridKey(_) => self.drag_triangles(grab),
            Target::Step(..) => self.drag_steps(grab),
            Target::Track(_, crate::state::TrackElement::Clip(_)) | Target::ClipEdge(..) => self.drag_clip(grab),
            Target::FadeHandle(..) => self.drag_fade(grab),
            Target::ClipGain(..) => self.drag_gain(grab),
            Target::Track(_, crate::state::TrackElement::Label) => self.drag_band(grab),
            Target::Brace(_) => self.drag_brace(grab),
            Target::Ruler => self.draw_brace(grab),
            Target::Wave => self.drag_wave(grab),
            Target::PitchNote(_) => self.drag_pitch(grab),
            Target::CurvePlot => self.drag_curve(grab),
            Target::TablePlot => self.drag_table(grab),
            Target::Envelope(_) => self.drag_envelope(grab),
            Target::Strip(_) => self.drag_strip(grab),
            Target::ZoneRule { .. } => self.drag_zone_rule(grab),
            Target::TakeLane(..) => self.drag_take(grab),
            Target::Playground(crate::ui::hit::Spot::Crossfader) => self.drag_crossfader(grab),
            Target::Playground(crate::ui::hit::Spot::Name(i)) => self.drag_circle(grab, i),
            Target::Playground(crate::ui::hit::Spot::Port(i)) => self.drag_port(grab, i),
            Target::Handle(_) => self.drag_handle(grab),
            target if Self::drags_control(target) => self.drag_control(grab),
            _ => {}
        }
    }

    /// The gesture is over: the note it sounded ends, what it held is let
    /// go, and what it did is one step. `keep` is false when Esc called it
    /// off: then a copy is not dropped, nothing is heard, and no double
    /// click is answered.
    fn put_down(&mut self, grab: Grab, keep: bool) {
        // The CS-80's ribbon springs back and a pressed key's pressure goes,
        // whether the gesture was kept or called off.
        self.let_go_cs80(&grab);
        let [a, b] = grab.sounding_also;
        for note in [grab.sounding, a, b].into_iter().flatten() {
            self.play_live_note(note, false);
        }
        // A clip, a fader, a knob or the tempo the drag held is let go, as
        // Esc lets go of it — never while a question is up, which the Esc
        // would answer.
        if grab.opened && self.holds(grab.target) && !self.nav.question_is_up() {
            self.press_code(KeyCode::Esc, KeyModifiers::NONE);
        }
        if matches!(grab.target, Target::TakeLane(..)) {
            self.put_down_take(&grab, keep);
        }
        // A ruler point carried is put down where it is, kept or not: Esc
        // on the strip's keys puts it down too.
        if matches!(grab.target, Target::Strip(_)) {
            self.put_down_strip(&grab);
        }
        if keep {
            self.drop_carried_clip(&grab);
            self.drop_band(&grab);
            if grab.target == Target::CurvePlot {
                self.put_down_curve(&grab);
            }
            if matches!(grab.target, Target::Envelope(_)) {
                self.put_down_envelope(&grab);
            }
            if let (Target::Control(crate::ui::hit::Control::Chip(chip)), true) = (grab.target, grab.travelled) {
                let over = self.mouse.hits.at_where(grab.at.0, grab.at.1, |_| true).map(|(_, t)| t);
                self.drop_chip(chip, over);
            }
            // Never over a question the press raised: it has the keys.
            if grab.menu && !grab.travelled && !self.nav.question_is_up() {
                self.right_click_menu(grab.target, grab.pressed);
            }
            self.click_after_short_note(&grab);
            self.click_side_source(grab.target, grab.travelled);
            self.click_bar_numbers(&grab);
        }
        // A circle carried, a wire drawn, or the click a press on either
        // was — inside the gesture's one step.
        self.put_down_on_canvas(&grab, keep);
        let _ = self.nav.fold_undo_since(grab.undo_mark);
        self.nav.end_undo_gesture();
        // A touch the mouse was writing lets go with the button.
        self.nav.record_grab(false);
        if !keep {
            return;
        }
        if grab.target == Target::Wave {
            self.hear_wave(&grab);
        }
        // A value's double click, when the press did not become a drag; a
        // clip's, when the pointer never left the cell it was pressed in —
        // a clip dragged away and back has still been dragged.
        let clip = matches!(grab.target, Target::Track(..) | Target::ClipEdge(..));
        if grab.double && grab.moved == (0, 0) && !(clip && grab.travelled) {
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
            Target::RollCell { .. } | Target::Note(_) | Target::NoteStart(_) | Target::NoteEnd(_) => self.press_roll(target, event),
            Target::LaneCell { col, value } => self.press_lane(target, event, col, value),
            Target::Overview => self.press_overview(event),
            Target::Drawbar { param, level } => self.press_drawbar(target, event, param, level, double),
            Target::PianoKey(_, note) => self.press_key(target, event, note),
            Target::Ribbon => self.press_ribbon(target, event),
            Target::Triangle(_) | Target::PadTriangle(_) | Target::GridKey(_) => self.press_triangle(target, event),
            Target::Step(..) | Target::SeqLane(_) | Target::SeqStep(_) => self.press_step(target, event),
            Target::CurvePlot => self.press_curve(event),
            Target::TablePlot => self.press_table(event),
            Target::Envelope(track) => self.press_envelope(target, event, track),
            Target::TakeLane(track, take) => self.press_take(target, event, track, take),
            // The second press of a double click on a clip takes hold of it
            // too: a press that then travels is a drag, and only one let go
            // where it was pressed opens the clip — see `put_down`.
            Target::Track(track, crate::state::TrackElement::Clip(clip)) | Target::ClipEdge(track, clip, _) => {
                self.press_clip(target, event, track, clip, double);
            }
            Target::FadeHandle(track, clip, _) => self.press_fade(target, event, track, clip, double),
            Target::ClipGain(track, clip) => self.press_gain(target, event, track, clip, double),
            // An empty stretch of lane: a box drawn from it selects the
            // clips it meets. A double click there still makes a clip.
            Target::Track(track, crate::state::TrackElement::Label)
                if !double && self.lane_tick_within(event.column).is_some() =>
            {
                self.press_band(target, event, track);
            }
            Target::Brace(_) | Target::Section(_) => self.press_ruler(target, event, double),
            Target::Strip(row) => self.press_strip(target, event, row, double),
            Target::ZoneRule { lo } => self.press_zone_rule(target, event, lo),
            // The bar numbers, when the ruler's strip is not up over them:
            // a drag draws a brace, a click puts the playhead there.
            Target::Ruler if !self.nav.ruler.open => self.press_ruler(target, event, double),
            Target::Wave => self.press_wave(event),
            Target::PitchNote(note) => self.press_pitch(target, event, note),
            Target::Playground(crate::ui::hit::Spot::Crossfader) => self.press_crossfader(target, event),
            // A circle's name is its handle, as a clip's title bar is; its
            // ring launches on the press. A link being made takes either
            // as a click, as Enter on it.
            Target::Playground(crate::ui::hit::Spot::Name(i)) if self.nav.playground_screen.linking.is_none() => {
                self.press_circle(target, event, i);
            }
            Target::Playground(crate::ui::hit::Spot::Port(_)) => {
                self.take_hold(target, event, (0, 0));
            }
            // A source chip: the cursor onto it, and hold of it to carry.
            target if Self::carries_chip(target) => {
                self.click(target, false);
                self.take_hold(target, event, (0, 0));
            }
            Target::Handle(handle) => self.press_handle(handle, event, double),
            target if Self::drags_control(target) => self.press_control(target, event, double),
            _ => return false,
        }
        if let Some(grab) = self.mouse.grab.as_mut() {
            (grab.undo_mark, grab.press_mark) = (mark, mark);
        }
        true
    }
}
