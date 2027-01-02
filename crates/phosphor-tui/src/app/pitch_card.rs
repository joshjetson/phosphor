//! App methods: the take editor's correct card, `-- CORRECT --` (`Q`) —
//! every note, or the notes picked, moved toward the song's notes by an
//! amount, their drift kept by another.
//!
//! It behaves as the roll's cards do: `j`/`k` pick a row, `h`/`l` change it
//! (`H`/`L` by more), Enter keeps it from any row as one undo step, Esc
//! puts the notes back. While it is up the clip sings what it would do —
//! each change is worked out again from the notes as they were when it
//! opened, and written onto the clip with no undo step, the way the roll's
//! cards preview — so the player hears it before keeping it.

use phosphor_app::retune::correct::target;
use phosphor_app::retune::TakeNotes;
use phosphor_app::state::pitch_view::{CorrectCard, CARD_ROWS, ROW_APPLY};

use super::*;
use crossterm::event::KeyEvent;

/// What undo and redo say while the card is up.
const UNDO_WAITS: &str = "enter keeps the card \u{b7} esc puts the notes back \u{b7} then u undoes";

impl App {
    /// `Q`: the card, on the notes picked when more than one is, else on
    /// the whole take.
    pub(crate) fn open_correct_card(&mut self) {
        let Some(before) = self.nav.pitch_clip().map(|(_, audio)| audio.pitch.clone()) else { return };
        let Some(track) = self.nav.pitch.open.as_ref().map(|o| o.track) else { return };
        if self.ask_unfreeze_to_edit(track) {
            return;
        }
        let key = self.nav.chords.key().map(|k| k.mask());
        self.nav.pitch.correction = self.nav.pitch.correction.opening(&self.nav.chord_map, key);
        let Some(open) = self.nav.pitch.open.as_mut() else { return };
        let whole = open.picked().len() <= 1;
        open.card = Some(CorrectCard { row: 0, whole, before });
        self.preview_correction();
        self.flash("j/k row \u{b7} h/l change \u{b7} enter keeps \u{b7} esc puts the notes back");
    }

    /// The notes as the card would leave them, worked from `base`.
    fn corrected(&self, mut base: TakeNotes) -> TakeNotes {
        let Some(open) = self.nav.pitch.open.as_ref() else { return base };
        let whole = open.card.as_ref().is_none_or(|c| c.whole);
        let range = if whole { 0..base.notes.len() } else { open.picked() };
        let card = self.nav.pitch.correction;
        let count = base.notes.len();
        for i in range.filter(|&i| i < count) {
            let note = base.notes[i];
            let to = target(&note, self.nav.pitch_notes_at(card.aim, note.start));
            base.notes[i] = card.applied(&note, to);
        }
        base
    }

    /// Put the clip's notes back as the card found them. Answers the notes
    /// the card works from.
    fn restore_before_card(&mut self) -> Option<TakeNotes> {
        let open = self.nav.pitch.open.clone()?;
        let before = open.card?.before;
        let audio = self.nav.tracks.get_mut(open.track)?.clips.get_mut(open.clip)?.audio.as_mut()?;
        audio.pitch = before;
        self.nav.pitch_notes()
    }

    /// Sing what the card would do, with no undo step.
    fn preview_correction(&mut self) {
        let Some(base) = self.restore_before_card() else { return };
        let done = self.corrected(base);
        let Some(open) = self.nav.pitch.open.clone() else { return };
        if let Some(audio) = self.nav.tracks.get_mut(open.track).and_then(|t| t.clips.get_mut(open.clip)).and_then(|c| c.audio.as_mut()) {
            audio.set_take_notes(done);
        }
        self.sync_clip_to_audio(open.track, open.clip);
    }

    /// Esc on the card, and the view closing under it: the notes back as
    /// the card found them.
    pub(crate) fn cancel_correct_card(&mut self) {
        if self.nav.pitch.open.as_ref().is_some_and(|o| o.card.is_some()) {
            self.restore_before_card();
            if let Some(open) = self.nav.pitch.open.as_mut() {
                let (track, clip) = (open.track, open.clip);
                open.card = None;
                self.sync_clip_to_audio(track, clip);
            }
        }
    }

    /// Enter on the card: what it shows, kept as one undo step.
    fn apply_correction(&mut self) {
        let Some(base) = self.restore_before_card() else { return };
        let done = self.corrected(base);
        let card = self.nav.pitch.correction;
        if let Some(open) = self.nav.pitch.open.as_mut() {
            open.card = None;
        }
        let count = done.notes.len();
        self.edit_pitch("correct notes", false, |notes, _| {
            *notes = done;
            Some(format!("{count} notes {} % to the {} \u{b7} drift {} % \u{b7} u undoes", card.amount, card.aim.word(), card.drift))
        });
    }

    /// The card's keys. Answers whether the key was one of them.
    pub(crate) fn correct_card_key(&mut self, key: KeyEvent) -> bool {
        let Some(open) = self.nav.pitch.open.as_mut() else { return false };
        let picked = open.picked().len();
        let Some(card) = open.card.as_mut() else { return false };
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let step = match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                card.row = (card.row + 1).min(CARD_ROWS - 1);
                return true;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                card.row = card.row.saturating_sub(1);
                return true;
            }
            KeyCode::Char('h') | KeyCode::Left if !shift => (-1, false),
            KeyCode::Char('l') | KeyCode::Right if !shift => (1, false),
            KeyCode::Char('H') | KeyCode::Left => (-1, true),
            KeyCode::Char('L') | KeyCode::Right => (1, true),
            KeyCode::Enter => {
                self.apply_correction();
                return true;
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                self.cancel_correct_card();
                self.flash("the notes are as they were");
                return true;
            }
            // The card's notes are not on the undo stack until Enter: an
            // undo now would be undone again by Esc.
            KeyCode::Char('u') => {
                self.flash(UNDO_WAITS);
                return true;
            }
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.flash(UNDO_WAITS);
                return true;
            }
            _ => return false,
        };
        let row = card.row;
        // "on" changes only when there is a run picked to choose between.
        if row == ROW_APPLY || (row == 3 && picked < 2) {
            return true;
        }
        let mut whole = card.whole;
        if self.nav.pitch.correction.step(row, step.0, step.1, &mut whole) {
            if let Some(card) = self.nav.pitch.open.as_mut().and_then(|o| o.card.as_mut()) {
                card.whole = whole;
            }
            self.preview_correction();
        }
        true
    }
}
