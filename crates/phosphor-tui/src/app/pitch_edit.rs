//! App methods: the take editor, `-- PITCH --` — opening it on an audio
//! clip, listening to the take on a thread of its own, and every edit of
//! its notes as one undo step that the clip then sings.
//!
//! What the notes are and how they move is `phosphor_app::retune`'s; where
//! the player is among them is `phosphor_app::state::pitch_view`'s. This is
//! the glue: the job, the frozen gate, the undo step, the engine, and a
//! line saying what happened.

use phosphor_app::retune::analyses::Listening;
use phosphor_app::retune::correct::{step_in, target};
use phosphor_app::retune::{key, TakeNotes};
use phosphor_app::state::pitch_view::PitchOpen;
use phosphor_dsp::fx::tune::Notes;

use super::*;
use crate::state::undo::{UndoGesture, UndoScope};

impl App {
    /// Enter on an audio clip's panel: the take editor on its take, the
    /// take heard first if it has not been.
    pub(crate) fn open_pitch(&mut self, clip_idx: usize) {
        let Some((track, _)) = self.nav.clip_view_target else { return };
        let Some(audio) = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip_idx)).and_then(|c| c.audio.as_ref()) else { return };
        let Some(pcm) = audio.active_take().and_then(|t| t.pcm.clone()) else {
            return self.flash("the take's file is missing \u{b7} put it back and open the song again");
        };
        self.nav.pitch.open = Some(PitchOpen::new(track, clip_idx));
        if phosphor_app::retune::analyses::known(&pcm).is_some() {
            return self.say_pitch_notes();
        }
        match Listening::start(pcm) {
            Ok(job) => {
                self.pitch_listen = Some(job);
                self.say_listening();
            }
            Err(why) => {
                self.nav.pitch.open = None;
                self.flash(why);
            }
        }
    }

    /// Esc or `q` in the view: back to the clip's panel. A card still up is
    /// put back first, and a take still being listened to is let go.
    pub(crate) fn close_pitch(&mut self) {
        self.cancel_correct_card();
        if let Some(job) = &self.pitch_listen {
            job.stop();
        }
        self.nav.pitch.open = None;
    }

    /// "listening to the take · 40% · esc stops".
    fn say_listening(&mut self) {
        let Some(job) = &self.pitch_listen else { return };
        let words = if job.is_stopping() {
            "stopping\u{2026}".to_string()
        } else {
            format!("listening to the take \u{b7} {:.0}% \u{b7} esc stops", job.fraction() * 100.0)
        };
        self.flash(words);
    }

    /// What the view holds, once the take is heard: its notes and what to
    /// do with them, or why there are none.
    fn say_pitch_notes(&mut self) {
        let Some(notes) = self.nav.pitch_notes() else {
            return self.flash("nothing sung in this take \u{b7} esc goes back");
        };
        if notes.chords {
            return self.flash("this take plays chords \u{b7} its notes can't be pulled apart \u{b7} j/k moves the whole take");
        }
        if notes.notes.is_empty() {
            return self.flash("nothing sung in this take \u{b7} esc goes back");
        }
        let count = notes.notes.len();
        self.flash(format!("{count} note{} \u{b7} h/l picks one \u{b7} j/k moves it \u{b7} Q corrects", if count == 1 { "" } else { "s" }));
    }

    /// Whether Esc is for the take being listened to.
    pub(crate) fn esc_reaches_pitch_listen(&self) -> bool {
        self.pitch_listen.is_some() && !self.nav.confirm_modal.open
    }

    /// Esc while listening: stop, keep nothing, and go back to the panel.
    pub(crate) fn cancel_pitch_listen(&mut self) {
        self.close_pitch();
        self.say_listening();
    }

    /// Quitting: stop the listening and wait for it.
    pub(crate) fn abandon_pitch_listen(&mut self) {
        if let Some(job) = self.pitch_listen.take() {
            job.stop();
            let _ = job.join();
        }
    }

    /// Once a frame: the listening's progress, or what it heard; and the
    /// view closed if its clip has gone from under it — deleted, undone
    /// away, no longer audio.
    pub(crate) fn poll_pitch(&mut self) {
        // Another clip in the view, or this one gone: the view closes, a
        // card up put back.
        let elsewhere = self.nav.pitch.open.as_ref().is_some_and(|o| self.nav.clip_view_target != Some((o.track, o.clip)));
        if self.nav.pitch.open.is_some() && (elsewhere || self.nav.pitch_clip().is_none()) {
            self.close_pitch();
        }
        let Some(job) = &self.pitch_listen else { return };
        if !job.is_finished() {
            return self.say_listening();
        }
        let Some(job) = self.pitch_listen.take() else { return };
        let stopped = job.is_stopping();
        match job.join() {
            Some(_) if !stopped && self.nav.pitch.open.is_some() => self.say_pitch_notes(),
            Some(_) => {}
            None if stopped => self.flash("stopped listening \u{b7} nothing was kept"),
            None => {
                self.nav.pitch.open = None;
                self.flash("the take could not be listened to \u{b7} it plays as it was");
            }
        }
    }

    /// Change the view's notes as one undo step — folded into the one before
    /// when `gesture` — and have the clip sing them. `edit` answers the line
    /// to say, or `None` when there was nothing to do (and nothing is
    /// committed). A frozen track asks first.
    pub(crate) fn edit_pitch(&mut self, label: &'static str, gesture: bool, edit: impl FnOnce(&mut TakeNotes, &PitchOpen) -> Option<String>) {
        let Some(open) = self.nav.pitch.open.clone() else { return };
        if self.ask_unfreeze_to_edit(open.track) {
            return;
        }
        let Some(mut notes) = self.nav.pitch_notes() else {
            return self.flash(if self.pitch_listen.is_some() { "still listening to the take\u{2026}" } else { "nothing sung in this take" });
        };
        let Some(words) = edit(&mut notes, &open) else { return };
        let before = self.nav.undo_checkpoint(UndoScope::TrackClips { track_idx: open.track });
        let Some(audio) = self.nav.tracks.get_mut(open.track).and_then(|t| t.clips.get_mut(open.clip)).and_then(|c| c.audio.as_mut()) else {
            return;
        };
        audio.set_take_notes(notes);
        let first = open.picked().start;
        match gesture {
            true => self.nav.commit_undo_coalesced(before, label, UndoGesture::PitchNotes { track_idx: open.track, clip_idx: open.clip, first }),
            false => self.nav.commit_undo(before, label),
        }
        self.sync_clip_to_audio(open.track, open.clip);
        self.flash(words);
    }

    /// `j`/`k`, `{`/`}`, `,`/`.`, `<`/`>`: the notes picked moved by
    /// `cents` — or, folded to the song's notes, a semitone's worth steps
    /// each to the song's next note that way.
    pub(crate) fn move_pitch(&mut self, cents: f64) {
        let fold = self.nav.pitch.open.as_ref().is_some_and(|o| o.fold) && cents.abs() == 100.0;
        let aim = self.nav.pitch.correction.aim;
        let steps: Option<Vec<Notes>> = fold.then(|| {
            let notes = self.nav.pitch_notes().map(|n| n.notes).unwrap_or_default();
            notes.iter().map(|n| self.nav.pitch_notes_at(aim, n.start)).collect()
        });
        self.edit_pitch("move notes", true, |notes, open| {
            let range = open.picked();
            match &steps {
                Some(steps) => {
                    let count = notes.notes.len();
                    for i in range.clone().filter(|&i| i < count) {
                        let to = step_in(&notes.notes[i], steps[i], cents > 0.0);
                        notes.notes[i] = notes.notes[i].onto(to, 1.0);
                    }
                }
                None => notes.move_by(range.clone(), cents),
            }
            Some(pitch_words(notes, range))
        });
    }

    /// `F`: the notes picked straight onto the song's notes, all the way,
    /// their drift kept.
    pub(crate) fn fit_pitch(&mut self) {
        let aim = self.nav.pitch.correction.aim;
        let targets: Vec<i32> = self.nav.pitch_notes().map_or_else(Vec::new, |n| n.notes.iter().map(|m| target(m, self.nav.pitch_notes_at(aim, m.start))).collect());
        self.edit_pitch("fit notes", false, |notes, open| {
            let range = open.picked();
            let count = notes.notes.len();
            for i in range.clone().filter(|&i| i < count) {
                notes.notes[i] = notes.notes[i].onto(targets[i], 1.0);
            }
            Some(format!("{} \u{b7} onto the {}", pitch_words(notes, range), aim.word()))
        });
    }

    /// `X` answered yes: every note of the take back as sung.
    pub(crate) fn reset_all_pitch(&mut self) {
        self.edit_pitch("reset notes", false, |notes, _| {
            let all = 0..notes.notes.len();
            notes.reset(all);
            Some("every note back as sung \u{b7} u undoes".to_string())
        });
    }

    /// `r`: the key the take sounds in offered as the song's.
    pub(crate) fn ask_take_key(&mut self) {
        let Some(found) = self.nav.pitch_notes().and_then(|n| key::of_notes(&n.notes)) else {
            return self.flash("too few notes to tell a key");
        };
        if self.nav.chords.key() == Some(found) {
            return self.flash(format!("{}, as the song", found.name()));
        }
        self.nav.confirm_modal.show(ConfirmKind::TakeKey, &format!("set the song key to {} (from this take)? y/n", found.name()));
    }

    /// The take's key said yes to: the song's, as one undo step.
    pub(crate) fn take_key_yes(&mut self) {
        let Some(found) = self.nav.pitch_notes().and_then(|n| key::of_notes(&n.notes)) else { return };
        let before = self.nav.undo_checkpoint(UndoScope::Chords);
        self.nav.chords = self.nav.chords.clone().keyed(Some(found));
        self.push_chord_map();
        self.nav.commit_undo(before, "song key");
        self.flash(format!("song key {} \u{b7} u undoes", found.name()));
    }
}

/// What a move left the notes in `range` at: "E4 −18c → E4 +0c · drift 50
/// · formant kept" for one, "3 notes up 100c" style for several.
pub(crate) fn pitch_words(notes: &TakeNotes, range: std::ops::Range<usize>) -> String {
    let picked = &notes.notes[range.start.min(notes.notes.len())..range.end.min(notes.notes.len())];
    let Some(first) = picked.first() else { return String::new() };
    if notes.chords {
        return format!("the whole take {:+.0}c", first.cents);
    }
    let name = |m: f64| {
        let n = m.round();
        format!("{}{:+.0}c", phosphor_app::format::note_name(n.clamp(0.0, 127.0) as u8), (m - n) * 100.0)
    };
    let drift = if first.drift == 1.0 { String::new() } else { format!(" \u{b7} drift {:.0}", first.drift * 100.0) };
    let formant = if first.formant { "" } else { " \u{b7} formant moves" };
    match picked.len() {
        1 => format!("{} \u{2192} {}{drift}{formant}", name(first.centre), name(first.pitch())),
        n => format!("{n} notes \u{b7} the first {} \u{2192} {}{drift}{formant}", name(first.centre), name(first.pitch())),
    }
}
