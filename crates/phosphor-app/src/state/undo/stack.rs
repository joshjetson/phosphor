//! The undo and redo stacks, and the song's saved state as the id of a step.

use super::UndoStep;

/// Undo/redo stack.
///
/// It also answers whether the song has changed since it was last saved
/// or opened: every step pushed gets an id of its own, the song's state is
/// the id of the step on top (none, after a load), and a save remembers
/// that id. Undoing back to the saved state is "unchanged" again; a new
/// edit after an undo is a new id, so a different song with the same
/// number of steps never passes for the saved one. Only what is on the
/// stack counts — solo, arm and the like are audition, not the song.
#[derive(Debug, Default)]
pub struct UndoStack {
    undo: Vec<UndoStep>,
    redo: Vec<UndoStep>,
    /// The id the next step gets; ids start at 1, so 0 is "no step".
    last_id: u64,
    /// The state that was saved or opened.
    saved: u64,
    /// Whether steps have fallen off the far end since the song was opened:
    /// the bottom of the undo history is then not the song as opened.
    trimmed: bool,
}

impl UndoStack {
    /// How much history is kept. Old steps fall off the far end.
    pub(super) const MAX: usize = 100;

    pub fn new() -> Self {
        Self::default()
    }

    /// Push a new step. Clears the redo stack (new timeline branch).
    pub fn push(&mut self, mut step: UndoStep) {
        self.last_id += 1;
        step.id = self.last_id;
        self.undo.push(step);
        self.redo.clear();
        self.trim();
    }

    /// Push to undo stack WITHOUT clearing redo (used during redo). A
    /// redone step's sweep is over, as an undone one's is.
    pub fn push_undo_only(&mut self, mut step: UndoStep) {
        step.gesture = None;
        self.undo.push(step);
        self.trim();
    }

    /// Let the oldest step fall off the far end once there are too many.
    fn trim(&mut self) {
        if self.undo.len() > Self::MAX {
            self.undo.remove(0);
            self.trimmed = true;
        }
    }

    /// Pop the last step (for undoing).
    ///
    /// The step it uncovers is closed to folding: a knob touched right
    /// after an undo is a new change, not more of the sweep underneath. A
    /// fold never clears redo, so folding into the uncovered step would
    /// leave a redo that puts back a song which no longer exists.
    pub fn pop_undo(&mut self) -> Option<UndoStep> {
        let step = self.undo.pop();
        if let Some(top) = self.undo.last_mut() {
            top.gesture = None;
        }
        step
    }

    /// The newest step, for a gesture deciding whether to fold into it.
    pub(super) fn top_mut(&mut self) -> Option<&mut UndoStep> {
        self.undo.last_mut()
    }

    /// Drop the newest step without touching redo — for a sweep that came
    /// all the way back to its own starting point.
    pub(super) fn drop_top(&mut self) {
        self.undo.pop();
    }

    /// Give the newest step a fresh id: a fold changed where it leaves
    /// the song.
    pub(super) fn renew_top(&mut self) {
        self.last_id += 1;
        if let Some(top) = self.undo.last_mut() {
            top.id = self.last_id;
        }
    }

    /// Close the newest step to folding, as an undo does: what comes next
    /// is a new gesture, not more of the sweep before it.
    pub(super) fn close_top(&mut self) {
        if let Some(top) = self.undo.last_mut() {
            top.gesture = None;
        }
    }

    /// Fold the steps made since `mark` into the newest of them — see
    /// [`crate::state::NavState::fold_undo_since`]. Steps of more than one
    /// slice, or a recorded take among them, are left as they are.
    pub(super) fn fold_since(&mut self, mark: u64) -> u64 {
        // Ids rise from the bottom of the stack to the top.
        let first = self.undo.partition_point(|s| s.id <= mark);
        if first == self.undo.len() {
            return mark;
        }
        if self.undo.len() - first < 2 {
            self.close_top();
            return mark;
        }
        if self.mixed_since(mark) {
            // The run is broken here: the newest step starts the next one,
            // so the rest of the gesture still folds rather than leaving a
            // step per move.
            self.close_top();
            return self.undo.len().checked_sub(2).map_or(mark, |below| self.undo[below].id);
        }
        let mut made = self.undo.split_off(first);
        let Some(mut step) = made.pop() else { return mark };
        let first = made.swap_remove(0);
        // The lanes any part of the gesture took over go with the one step.
        step.turned.extend(first.turned.iter().chain(made.iter().flat_map(|s| &s.turned)).copied());
        step.before = first.before;
        step.label = first.label;
        step.gesture = None;
        // A drag that came back to where it began changed nothing.
        if !step.before.same_as(&step.after) {
            self.undo.push(step);
        }
        mark
    }

    /// Whether the steps made since `mark` are more than one hand's work:
    /// a recorded take among them, or steps of different slices. Such a
    /// run is never folded into one step, and never taken back as one.
    #[must_use]
    pub fn mixed_since(&self, mark: u64) -> bool {
        let first = self.undo.partition_point(|s| s.id <= mark);
        let Some(scope) = self.undo.get(first).map(|s| s.before.scope()) else { return false };
        self.undo[first..].iter().any(|s| s.is_take || s.before.scope() != scope)
    }

    /// The song's state, as the id of the step that made it.
    fn state(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.id)
    }

    /// Remember the song as it is now as the saved one.
    pub fn mark_saved(&mut self) {
        self.saved = self.state();
    }

    /// Remember the song as one that has never been saved as it is — a
    /// saved version brought back, which the song file does not hold yet.
    pub fn mark_changed(&mut self) {
        self.saved = u64::MAX;
    }

    /// The song's state as a number that moves with every edit, undo and
    /// redo, and comes back to the same number when the song does: what
    /// the saved versions' clock compares (`crate::versions::Keeper`).
    #[must_use]
    pub fn edit_id(&self) -> u64 {
        self.state()
    }

    /// Whether the song has changed since it was saved or opened.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.state() != self.saved
    }

    /// Push a step to the redo stack (after undoing it).
    pub fn push_redo(&mut self, step: UndoStep) {
        self.redo.push(step);
    }

    /// Pop from redo stack (for redoing).
    pub fn pop_redo(&mut self) -> Option<UndoStep> {
        self.redo.pop()
    }

    /// Drop all history, both directions. For the moments the steps' world
    /// stops existing: a session load rebuilds every track, and a step that
    /// remembers the old ones would restore them into the new session.
    /// A save is not such a moment — undoing past a save point is normal.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.saved = 0;
        self.trimmed = false;
        // The edit id starts again from nothing, so the notes' orders keyed
        // by it could be taken for a new song's clips that landed where the
        // old ones were: they go with the history.
        super::super::note_order::forget_orders();
    }

    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    /// The id of the newest step on the stack; 0 when there is none.
    #[must_use]
    pub fn newest_id(&self) -> u64 {
        self.state()
    }

    /// Whether what step `id` did is still in the song: the step is on the
    /// stack, or has fallen off its far end. Undone, it is neither. The
    /// stack's ids rise from bottom to top — a push takes the next id, a
    /// redo puts a step back where it was — so this is a binary search.
    #[must_use]
    pub fn holds(&self, id: u64) -> bool {
        self.undo.binary_search_by_key(&id, |s| s.id).is_ok()
            || (self.undo.len() >= Self::MAX && self.undo.first().is_some_and(|s| s.id > id))
    }

    /// Whether the next undo would peel a recorded take.
    pub fn top_is_take(&self) -> bool {
        self.undo.last().is_some_and(|s| s.is_take)
    }

    /// The steps in the song, oldest first — for the undo history.
    #[must_use]
    pub fn done(&self) -> &[UndoStep] {
        &self.undo
    }

    /// The steps undone and waiting for a redo, the furthest forward first.
    #[must_use]
    pub fn undone(&self) -> &[UndoStep] {
        &self.redo
    }

    /// Whether `step` leaves the song as it was last saved or opened.
    #[must_use]
    pub fn is_saved(&self, step: &UndoStep) -> bool {
        step.id == self.saved
    }

    /// Whether the song before every step on the stack is the one last
    /// saved or opened — which, once steps have fallen off the far end,
    /// is nowhere the stack can reach.
    #[must_use]
    pub fn start_is_saved(&self) -> bool {
        self.saved == 0 && !self.trimmed
    }

    /// Whether old steps have fallen off the far end.
    #[must_use]
    pub fn trimmed(&self) -> bool {
        self.trimmed
    }
}
