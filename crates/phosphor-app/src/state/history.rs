//! The undo history behind Space+Z: every step on the undo stack as a list,
//! newest first, with the undone ones above "now" and the song as opened at
//! the bottom.
//!
//! The list is never built. A row is found from its index by arithmetic on
//! the two halves of the stack — the undone steps, then the done ones in
//! reverse, then the start — so drawing a window of it and moving through
//! it cost the same at five steps as at a hundred.

use std::time::{Duration, Instant};

use super::undo::{UndoStack, UndoStep};

/// The history card, while it is up.
#[derive(Debug, Default)]
pub struct UndoHistory {
    pub open: bool,
    /// The row the cursor is on, as last set.
    cursor: usize,
    /// The song's state when the cursor was last set. When the stack has
    /// moved since — a take landed, a knob was turned — the cursor goes
    /// back to now: the rows under it are no longer the ones it was on.
    seen: u64,
}

/// One row of the list.
#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    /// A step, done or undone.
    Step { step: &'a UndoStep, kind: Kind, saved: bool },
    /// The bottom: the song before the oldest step the stack holds.
    Start { now: bool, trimmed: bool, saved: bool },
}

/// Where a step stands against now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Undone: a redo, or Enter, puts it back.
    Undone,
    /// The newest step in the song.
    Now,
    /// In the song, under now.
    Done,
}

/// What Enter on a row does to the song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    Here,
    /// That many undos.
    Back(usize),
    /// That many redos.
    Forward(usize),
}

/// How many rows the list has: every step, and the start.
#[must_use]
pub fn row_count(stack: &UndoStack) -> usize {
    stack.undone().len() + stack.done().len() + 1
}

/// The row that is now: the newest done step, or the start when there is
/// none. The undone steps sit above it.
#[must_use]
pub fn now_row(stack: &UndoStack) -> usize {
    stack.undone().len()
}

/// Row `index`, counted from the top.
#[must_use]
pub fn row(stack: &UndoStack, index: usize) -> Option<Row<'_>> {
    let undone = stack.undone();
    let done = stack.done();
    let step_row = |step, kind| Row::Step { step, kind, saved: stack.is_saved(step) };
    if let Some(step) = undone.get(index) {
        return Some(step_row(step, Kind::Undone));
    }
    let below_now = index - undone.len();
    if below_now < done.len() {
        let kind = if below_now == 0 { Kind::Now } else { Kind::Done };
        return Some(step_row(&done[done.len() - 1 - below_now], kind));
    }
    (below_now == done.len()).then(|| Row::Start {
        now: done.is_empty(),
        trimmed: stack.trimmed(),
        saved: stack.start_is_saved(),
    })
}

/// What a row is called: the step's own label — a take says `take` —
/// or, at the bottom, where the history begins.
#[must_use]
pub fn label(row: Row<'_>) -> &'static str {
    match row {
        Row::Step { step, .. } => step.label,
        Row::Start { trimmed: true, .. } => "older steps forgotten",
        Row::Start { trimmed: false, .. } => "the song as opened",
    }
}

/// The word beside a row: now first, then saved — the step a player most
/// often wants to find again, undone or not — then redo on the undone.
#[must_use]
pub fn mark(row: Row<'_>) -> &'static str {
    match row {
        Row::Step { kind: Kind::Now, .. } | Row::Start { now: true, .. } => "\u{25CF} now",
        Row::Step { saved: true, .. } | Row::Start { saved: true, .. } => "saved",
        Row::Step { kind: Kind::Undone, .. } => "redo",
        _ => "",
    }
}

/// `history · 23 steps · 2 undone`.
#[must_use]
pub fn header(stack: &UndoStack) -> String {
    let steps = stack.done().len() + stack.undone().len();
    let mut words = format!("history \u{00b7} {}", count(steps, "step"));
    if !stack.undone().is_empty() {
        words.push_str(&format!(" \u{00b7} {} undone", stack.undone().len()));
    }
    words
}

/// How long ago a step was made: `<10 s`, `40 s`, `3 min`, `2 h`. Not
/// `now` for the newest: beside the `● now` mark it would read as the
/// same word twice, and on an undone row as a contradiction.
#[must_use]
pub fn age_words(age: Duration) -> String {
    let secs = age.as_secs();
    match secs {
        0..=9 => "<10 s".into(),
        10..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min", secs / 60),
        _ => format!("{} h", secs / 3600),
    }
}

/// How long ago `step` was made, as of `now`.
#[must_use]
pub fn age_of(step: &UndoStep, now: Instant) -> String {
    age_words(now.saturating_duration_since(step.at))
}

/// What the status bar says once a jump has landed, read off the stack it
/// left: `back 4 steps · a new edit drops 4`. Short enough for the
/// smallest terminal's status bar: the card shows where now is.
#[must_use]
pub fn landed_words(stack: &UndoStack, jump: Jump) -> String {
    let above = stack.undone().len();
    let at_start = stack.done().is_empty();
    match jump {
        Jump::Here => "already here".into(),
        Jump::Back(_) if at_start && stack.trimmed() => {
            format!("back as far as it goes \u{00b7} {} undone", count(above, "step"))
        }
        Jump::Back(_) if at_start => format!("back to the start \u{00b7} {} undone", count(above, "step")),
        Jump::Back(n) => format!("back {} \u{00b7} a new edit drops {above}", count(n, "step")),
        Jump::Forward(n) if above == 0 => format!("forward {}", count(n, "step")),
        Jump::Forward(n) => format!("forward {} \u{00b7} {above} still undone", count(n, "step")),
    }
}

/// `1 step`, `4 steps`.
fn count(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

impl UndoHistory {
    /// Open on now.
    pub fn show(&mut self, stack: &UndoStack) {
        self.open = true;
        self.follow_now(stack);
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Put the cursor on now — after a step of `u` or Ctrl+R, which can
    /// land the song back on a state the cursor has seen.
    pub fn follow_now(&mut self, stack: &UndoStack) {
        self.cursor = now_row(stack);
        self.seen = stack.edit_id();
    }

    /// The row the cursor is on.
    #[must_use]
    pub fn cursor(&self, stack: &UndoStack) -> usize {
        if self.seen == stack.edit_id() {
            self.cursor.min(row_count(stack) - 1)
        } else {
            now_row(stack)
        }
    }

    /// Move the cursor by `delta` rows, stopping at both ends.
    pub fn move_cursor(&mut self, stack: &UndoStack, delta: isize) {
        let last = row_count(stack) - 1;
        self.cursor = self.cursor(stack).saturating_add_signed(delta).min(last);
        self.seen = stack.edit_id();
    }

    /// What Enter on the cursor's row does.
    #[must_use]
    pub fn jump(&self, stack: &UndoStack) -> Jump {
        let (cursor, now) = (self.cursor(stack), now_row(stack));
        match cursor.cmp(&now) {
            std::cmp::Ordering::Equal => Jump::Here,
            std::cmp::Ordering::Greater => Jump::Back(cursor - now),
            std::cmp::Ordering::Less => Jump::Forward(now - cursor),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::undo::tests::nav_with_clip;
    use crate::state::undo::UndoScope;
    use crate::state::NavState;

    /// A song with `n` steps on its stack, labelled `step 1` … `step n`.
    fn song_with_steps(n: usize) -> NavState {
        const LABELS: [&str; 6] = ["step 1", "step 2", "step 3", "step 4", "step 5", "step 6"];
        let mut nav = nav_with_clip();
        for (i, label) in LABELS.iter().take(n).enumerate() {
            let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
            nav.tracks[0].clips[0].start_tick = i as i64 + 1;
            nav.commit_undo(before, label);
        }
        nav
    }

    fn undo(stack: &mut UndoStack) {
        let step = stack.pop_undo().unwrap();
        stack.push_redo(step);
    }

    fn label_at(stack: &UndoStack, index: usize) -> &'static str {
        row(stack, index).map_or("", label)
    }

    /// Undone steps on top with the furthest forward first, then now, then
    /// the rest newest first, then the start — and nothing past it.
    #[test]
    fn rows_map_onto_both_halves_of_the_stack() {
        let mut nav = song_with_steps(5);
        let stack = &mut nav.undo_stack;
        undo(stack);
        undo(stack);
        assert_eq!(row_count(stack), 6);
        assert_eq!(now_row(stack), 2);
        let labels: Vec<_> = (0..6).map(|i| label_at(stack, i)).collect();
        assert_eq!(labels, ["step 5", "step 4", "step 3", "step 2", "step 1", "the song as opened"]);
        assert!(matches!(row(stack, 0), Some(Row::Step { kind: Kind::Undone, .. })));
        assert!(matches!(row(stack, 2), Some(Row::Step { kind: Kind::Now, .. })));
        assert!(matches!(row(stack, 3), Some(Row::Step { kind: Kind::Done, .. })));
        assert!(matches!(row(stack, 5), Some(Row::Start { now: false, .. })));
        assert!(row(stack, 6).is_none());
    }

    /// With nothing done, the start is now.
    #[test]
    fn everything_undone_leaves_the_start_as_now() {
        let mut nav = song_with_steps(2);
        undo(&mut nav.undo_stack);
        undo(&mut nav.undo_stack);
        assert_eq!(now_row(&nav.undo_stack), 2);
        assert!(matches!(row(&nav.undo_stack, 2), Some(Row::Start { now: true, .. })));
    }

    /// The step a save left the song in is marked; one made after is not.
    #[test]
    fn the_saved_step_is_marked() {
        let mut nav = song_with_steps(2);
        nav.undo_stack.mark_saved();
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].start_tick = 99;
        nav.commit_undo(before, "move clip");
        let marks: Vec<_> = (0..3).map(|i| row(&nav.undo_stack, i).map_or("", mark)).collect();
        assert_eq!(marks, ["\u{25CF} now", "saved", ""]);
        // Undone, the saved step still says so: it is the one to go back to.
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        let marks: Vec<_> = (0..3).map(|i| row(&nav.undo_stack, i).map_or("", mark)).collect();
        assert_eq!(marks, ["redo", "saved", "\u{25CF} now"]);

        // The song as opened is the saved one until a save moves it, and
        // not once the stack has forgotten how to get back to it.
        let mut fresh = nav_with_clip();
        let before = fresh.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        fresh.tracks[0].clips[0].start_tick = 7;
        fresh.commit_undo(before, "move clip");
        assert_eq!(row(&fresh.undo_stack, 1).map_or("", mark), "saved");
        fresh.undo_stack.mark_saved();
        assert_eq!(row(&fresh.undo_stack, 1).map_or("", mark), "");
    }

    /// Once steps fall off the far end, the bottom row says so.
    #[test]
    fn a_trimmed_stack_says_older_steps_are_forgotten() {
        let mut nav = nav_with_clip();
        for i in 0..101 {
            let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
            nav.tracks[0].clips[0].start_tick = i + 1;
            nav.commit_undo(before, "move clip");
        }
        let last = row_count(&nav.undo_stack) - 1;
        assert_eq!(label_at(&nav.undo_stack, last), "older steps forgotten");
        nav.undo_stack.clear();
        assert_eq!(label_at(&nav.undo_stack, 0), "the song as opened", "a load starts the history over");
    }

    /// The cursor opens on now, stays where it is put while the stack sits
    /// still, and goes back to now when the stack moves under it.
    #[test]
    fn the_cursor_snaps_to_now_when_the_stack_moves() {
        let mut nav = song_with_steps(3);
        let mut history = UndoHistory::default();
        history.show(&nav.undo_stack);
        assert_eq!(history.cursor(&nav.undo_stack), 0);
        history.move_cursor(&nav.undo_stack, 2);
        assert_eq!(history.jump(&nav.undo_stack), Jump::Back(2));
        history.move_cursor(&nav.undo_stack, 99);
        assert_eq!(history.cursor(&nav.undo_stack), 3, "the cursor ran past the start");

        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].start_tick = 50;
        nav.commit_undo(before, "take");
        assert_eq!(history.cursor(&nav.undo_stack), 0, "a new step left the cursor behind");
        assert_eq!(history.jump(&nav.undo_stack), Jump::Here);
    }

    /// Enter above now goes forward by the rows between.
    #[test]
    fn a_row_above_now_is_forward() {
        let mut nav = song_with_steps(4);
        undo(&mut nav.undo_stack);
        undo(&mut nav.undo_stack);
        undo(&mut nav.undo_stack);
        let mut history = UndoHistory::default();
        history.show(&nav.undo_stack);
        history.move_cursor(&nav.undo_stack, -isize::MAX);
        assert_eq!(history.jump(&nav.undo_stack), Jump::Forward(3));
    }

    #[test]
    fn ages_read_the_way_people_say_them() {
        let words: Vec<_> = [3, 40, 200, 7300].map(|s| age_words(Duration::from_secs(s))).into();
        assert_eq!(words, ["<10 s", "40 s", "3 min", "2 h"]);
    }

    #[test]
    fn the_landing_words_count_what_was_passed() {
        let mut nav = song_with_steps(5);
        for _ in 0..4 {
            undo(&mut nav.undo_stack);
        }
        let stack = &nav.undo_stack;
        assert_eq!(
            landed_words(stack, Jump::Back(4)),
            "back 4 steps \u{00b7} a new edit drops 4"
        );
        assert_eq!(landed_words(stack, Jump::Here), "already here");
        undo(&mut nav.undo_stack);
        assert_eq!(landed_words(&nav.undo_stack, Jump::Back(1)), "back to the start \u{00b7} 5 steps undone");
        assert_eq!(header(&nav.undo_stack), "history \u{00b7} 5 steps \u{00b7} 5 undone");
    }
}
