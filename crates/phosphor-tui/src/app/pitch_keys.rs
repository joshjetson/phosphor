//! App methods: the keys of the take editor, `-- PITCH --`, and of a cut
//! being placed in it (`-- SPLIT --`).
//!
//! The roll's letters where the roll has the same job: `h`/`l` along,
//! `H`/`L` widen, `j`/`k` a semitone, `{`/`}` an octave, `,`/`.` the fine
//! step and `<`/`>` the stride, `f` folds to the song's notes, `F` fits,
//! `t` cuts, `g` joins, `y`/`p` copy and paste, Backspace puts back and
//! `X` puts everything back (asked). `Q` is the correct card, `~` the
//! drift, `o` the formant, `r` learns the song key from the take.

use crossterm::event::KeyEvent;
use phosphor_app::retune::next_drift;

use super::*;

/// How far one press moves a cut being placed, seconds.
const CUT_STEP_S: f64 = 0.010;

impl App {
    /// The take editor's keys, while it is open. Answers whether the key
    /// was one of them; anything else — Space, `u`, the transport — goes
    /// on to where it always goes.
    pub(crate) fn pitch_key(&mut self, key: KeyEvent) -> bool {
        let Some(open) = self.nav.pitch.open.clone() else { return false };
        if !self.nav.pitch_is_shown() {
            return false;
        }
        if open.card.is_some() {
            return self.correct_card_key(key);
        }
        if open.cut.is_some() {
            return self.pitch_cut_key(key);
        }
        // The panel's own keys that the editor does not use — record,
        // monitoring, sync — go on to the panel.
        if !is_editor_key(key.code) {
            return false;
        }
        let notes = self.nav.pitch_notes();
        let count = notes.as_ref().map_or(0, |n| n.notes.len());
        let chords = notes.as_ref().is_some_and(|n| n.chords);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.close_pitch(),
            // Nothing else until the take is heard: the notes are not there.
            _ if notes.is_none() => {
                self.flash(if self.pitch_listen.is_some() { "still listening to the take\u{2026} \u{b7} esc stops" } else { "nothing sung in this take \u{b7} esc goes back" });
            }
            KeyCode::Char('h') | KeyCode::Left if !shift => self.walk_pitch(-1, false, count),
            KeyCode::Char('l') | KeyCode::Right if !shift => self.walk_pitch(1, false, count),
            KeyCode::Char('H') | KeyCode::Left => self.walk_pitch(-1, true, count),
            KeyCode::Char('L') | KeyCode::Right => self.walk_pitch(1, true, count),
            KeyCode::Char('k') | KeyCode::Up => self.move_pitch(100.0),
            KeyCode::Char('j') | KeyCode::Down => self.move_pitch(-100.0),
            KeyCode::Char('}') => self.move_pitch(1_200.0),
            KeyCode::Char('{') => self.move_pitch(-1_200.0),
            KeyCode::Char('.') => self.move_pitch(5.0),
            KeyCode::Char(',') => self.move_pitch(-5.0),
            KeyCode::Char('>') => self.move_pitch(25.0),
            KeyCode::Char('<') => self.move_pitch(-25.0),
            // The rest are a voice's notes': a take of chords moves whole.
            _ if chords => self.flash("this take plays chords \u{b7} j/k moves the whole take, nothing else"),
            KeyCode::Char('f') => self.fold_pitch(),
            KeyCode::Char('F') => self.fit_pitch(),
            KeyCode::Char('Q') => self.open_correct_card(),
            KeyCode::Char('~') => self.edit_pitch("note drift", false, |n, o| {
                let drift = n.step_drift(o.picked());
                Some(format!("drift {} \u{b7} ~ again for {}", drift_word(drift), drift_word(next_drift(drift))))
            }),
            KeyCode::Char('o') => self.edit_pitch("note formant", false, |n, o| {
                let kept = n.toggle_formant(o.picked());
                Some(if kept { "formant kept \u{b7} the voice stays its own size" } else { "formant moves with the pitch \u{b7} o keeps it" }.to_string())
            }),
            KeyCode::Char('t') => self.start_pitch_cut(),
            KeyCode::Char('g') => self.join_pitch(),
            KeyCode::Backspace | KeyCode::Delete => self.edit_pitch("reset notes", false, |n, o| {
                n.reset(o.picked());
                Some("back as sung \u{b7} u undoes".to_string())
            }),
            KeyCode::Char('X') => {
                let moved = notes.as_ref().map_or(0, |n| n.notes.iter().filter(|m| m.is_moved()).count());
                if moved == 0 {
                    self.flash("nothing is moved \u{b7} every note is as sung");
                } else {
                    self.nav.confirm_modal.show(ConfirmKind::ResetPitch, &format!("put all {moved} moved notes back as sung? y/n"));
                }
            }
            KeyCode::Char('y') => {
                let note = notes.as_ref().and_then(|n| n.notes.get(open.cursor).copied());
                self.nav.pitch.copied = note;
                self.flash("copied the note's treatment \u{b7} p pastes it \u{b7} P with its move");
            }
            KeyCode::Char('p') | KeyCode::Char('P') => self.paste_pitch(key.code == KeyCode::Char('P')),
            KeyCode::Char('r') => self.ask_take_key(),
            // Another take is another set of notes: picked on the panel.
            KeyCode::Char('[') | KeyCode::Char(']') => self.flash("esc first \u{b7} [ ] picks the take on the clip's panel"),
            _ => {}
        }
        true
    }

    /// `h`/`l`, `H`/`L`: the cursor a note along, alone or widening the
    /// notes picked; the note's readout said.
    fn walk_pitch(&mut self, by: i32, widen: bool, count: usize) {
        let Some(open) = self.nav.pitch.open.as_mut() else { return };
        let to = (open.cursor as i64 + i64::from(by)).clamp(0, count.saturating_sub(1) as i64) as usize;
        open.go(to, count, widen);
        let range = if widen { open.picked() } else { to..to + 1 };
        if let Some(notes) = self.nav.pitch_notes() {
            self.flash(super::pitch_edit::pitch_words(&notes, range));
        }
    }

    /// `f`: the rows folded to the song's notes, or back.
    fn fold_pitch(&mut self) {
        let Some(open) = self.nav.pitch.open.as_mut() else { return };
        open.fold = !open.fold;
        let words = if open.fold {
            format!("j/k step through the song's notes ({}) \u{b7} f for semitones", self.nav.pitch.correction.aim.word())
        } else {
            "j/k move a semitone \u{b7} f steps through the song's notes".to_string()
        };
        self.flash(words);
    }

    /// `p`/`P`: what `y` copied onto the notes picked.
    fn paste_pitch(&mut self, with_move: bool) {
        let Some(from) = self.nav.pitch.copied else { return self.flash("nothing copied \u{b7} y on a note copies its treatment") };
        self.edit_pitch("paste notes", false, |n, o| {
            n.paste(o.picked(), &from, with_move);
            Some(if with_move { "pasted, move and all \u{b7} u undoes" } else { "pasted the treatment \u{b7} u undoes" }.to_string())
        });
    }

    /// `g`: the notes picked joined into one — or, with one picked, it and
    /// the next.
    fn join_pitch(&mut self) {
        let Some(heard) = self.nav.pitch_heard() else { return };
        self.edit_pitch("join notes", false, |n, o| {
            let picked = o.picked();
            let range = if picked.len() > 1 { picked } else { picked.start..picked.start + 2 };
            let joined = range.len();
            n.join(range, &heard.contour).then(|| format!("{joined} notes joined into one \u{b7} t cuts it again"))
        });
        if let Some(open) = self.nav.pitch.open.as_mut() {
            open.anchor = open.cursor.min(open.anchor);
            open.cursor = open.anchor;
        }
    }

    /// `t`: a cut placed in the note under the cursor, where its pitch
    /// jumps furthest.
    fn start_pitch_cut(&mut self) {
        let (Some(notes), Some(heard)) = (self.nav.pitch_notes(), self.nav.pitch_heard()) else { return };
        let Some(open) = self.nav.pitch.open.as_mut() else { return };
        let Some(note) = notes.notes.get(open.cursor) else { return };
        open.anchor = open.cursor;
        open.cut = Some(notes.likeliest_cut(open.cursor, &heard.contour).unwrap_or((note.start + note.end) / 2));
        self.flash("h/l moves the cut \u{b7} H/L a beat \u{b7} enter cuts \u{b7} esc keeps it whole");
    }

    /// The keys while a cut is being placed.
    fn pitch_cut_key(&mut self, key: KeyEvent) -> bool {
        let (Some(open), Some(notes)) = (self.nav.pitch.open.clone(), self.nav.pitch_notes()) else { return false };
        let (Some(at), Some(note)) = (open.cut, notes.notes.get(open.cursor).copied()) else { return false };
        let rate = f64::from(self.nav.pitch_place().map_or(48_000.0, |p| p.rate));
        let beat = self.nav.pitch_place().map_or(rate * 0.5, |p| 60.0 / self.nav.tempo.bpm_at(p.tick_of(&self.nav.tempo, at)) * rate);
        let nudge = |by: f64| Some(((at as f64 + by).round().clamp(note.start as f64 + 1.0, note.end as f64 - 1.0)) as u64);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let moved = match key.code {
            KeyCode::Char('h') | KeyCode::Left if !shift => nudge(-CUT_STEP_S * rate),
            KeyCode::Char('l') | KeyCode::Right if !shift => nudge(CUT_STEP_S * rate),
            KeyCode::Char('H') | KeyCode::Left => nudge(-beat),
            KeyCode::Char('L') | KeyCode::Right => nudge(beat),
            KeyCode::Esc | KeyCode::Char('q') => {
                self.set_pitch_cut(None);
                self.flash("the note is whole");
                return true;
            }
            KeyCode::Enter | KeyCode::Char('t') => {
                self.set_pitch_cut(None);
                let Some(heard) = self.nav.pitch_heard() else { return true };
                self.edit_pitch("cut note", false, |n, o| {
                    if n.split(o.cursor, at, &heard.contour) {
                        Some("cut in two \u{b7} g joins them again".to_string())
                    } else {
                        None
                    }
                });
                if self.nav.pitch_notes().is_some_and(|n| n.notes.len() == notes.notes.len()) {
                    self.flash("too near the note's end to cut \u{b7} move the cut in");
                }
                return true;
            }
            _ => return false,
        };
        self.set_pitch_cut(moved);
        true
    }

    fn set_pitch_cut(&mut self, at: Option<u64>) {
        if let Some(open) = self.nav.pitch.open.as_mut() {
            open.cut = at;
        }
    }
}

/// Whether the editor answers `code`, with its notes heard or not.
fn is_editor_key(code: KeyCode) -> bool {
    matches!(code, KeyCode::Esc | KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down | KeyCode::Backspace | KeyCode::Delete)
        || matches!(code, KeyCode::Char(c) if "qhlHLjk{}.,<>fFQ~otgXypPr[]".contains(c))
}

/// A drift in words.
fn drift_word(drift: f64) -> &'static str {
    if drift >= 1.0 {
        "kept"
    } else if drift > 0.0 {
        "half"
    } else {
        "flat"
    }
}

