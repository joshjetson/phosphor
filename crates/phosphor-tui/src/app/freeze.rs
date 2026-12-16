//! App methods: freezing a track — `F` renders it on its own thread with a
//! progress line and Esc to cancel, and unfreezes it again; an edit that
//! reaches a frozen track asks to unfreeze it first.
//!
//! The rendering and the files are `phosphor_app::freeze`'s; this file is
//! the glue: the job, the engine, the undo step, the questions.

use std::sync::atomic::Ordering;

use phosphor_app::export::Running;
use phosphor_app::freeze::{self, Frozen};
use phosphor_app::render::Progress;

use super::*;
use crate::state::undo::UndoScope;

/// A freeze rendering on its own thread.
pub(crate) struct FreezeJob {
    thread: std::thread::JoinHandle<Result<Frozen, String>>,
    progress: Arc<Progress>,
    running: Running,
    /// The track, by identity: rows can move while it renders.
    track_id: usize,
    name: String,
}

impl App {
    /// `F`: freeze the track under the cursor, or unfreeze it.
    pub(crate) fn freeze_or_unfreeze(&mut self) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        if track.frozen.is_some() {
            return self.unfreeze_current();
        }
        if track.instrument_type.is_none() {
            return self.flash("only instrument tracks freeze");
        }
        if self.freeze_job.is_some() {
            return self.flash("a freeze is already running \u{00b7} esc cancels it");
        }
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first (spc+r) \u{00b7} then freeze");
        }
        let Some(session) = self.session_path.clone() else {
            return self.flash("save the song first (ctrl+s) \u{00b7} frozen audio lives beside it");
        };
        let (Some(track_id), name) = (track.mixer_id, track.name.clone()) else { return };
        let job = match freeze::Job::new(&self.nav.tracks, index, &self.nav.tempo, self.nav.sample_rate, &session) {
            Ok(job) => job,
            Err(why) => return self.flash(why),
        };
        let progress = Arc::new(Progress::default());
        let running = job.running(Arc::clone(&progress));
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-freeze".into()).spawn(move || job.run(&watched)) {
            Ok(thread) => {
                crate::debug_log::user(&format!("freeze \u{2192} {name}"));
                self.freeze_job = Some(FreezeJob { thread, progress, running, track_id, name });
                self.say_freeze_progress();
            }
            Err(e) => self.flash(format!("the freeze could not start: {e}")),
        }
    }

    /// "freezing synth · bar 12 of 48 · esc cancels".
    fn say_freeze_progress(&mut self) {
        let Some(job) = &self.freeze_job else { return };
        let words = format!("freezing {} \u{00b7} {} \u{00b7} esc cancels", job.name, job.running.line());
        self.flash(words);
    }

    /// Esc while a freeze renders: stop it. It notices within a block and
    /// takes its `.part` file with it.
    pub(crate) fn cancel_freeze(&mut self) {
        if let Some(job) = &mut self.freeze_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
            job.running.cancelling = true;
        }
        self.say_freeze_progress();
    }

    /// Once a frame: the progress line, or the finished freeze.
    pub(crate) fn poll_freeze(&mut self) {
        match &self.freeze_job {
            Some(job) if job.thread.is_finished() => self.finish_freeze(),
            Some(_) => self.say_freeze_progress(),
            None => {}
        }
    }

    /// Quitting: stop a freeze that is still rendering and wait for it.
    pub(crate) fn abandon_freeze(&mut self) {
        let Some(job) = self.freeze_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// The render is done: the track plays its frozen audio from now on —
    /// one undo step — or the reason it does not is said.
    fn finish_freeze(&mut self) {
        let Some(job) = self.freeze_job.take() else { return };
        let outcome = job.thread.join().unwrap_or_else(|_| Err("the freeze stopped".to_string()));
        let frozen = match outcome {
            Ok(frozen) => frozen,
            Err(why) => return self.flash(why),
        };
        // The track may have moved, or gone, while it rendered.
        let Some(index) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(job.track_id)) else {
            return self.flash(format!("{} is gone \u{00b7} nothing frozen", job.name));
        };
        let before = self.nav.undo_checkpoint(UndoScope::Frozen { track_idx: index });
        self.nav.tracks[index].frozen = Some(frozen);
        self.sync_frozen();
        self.nav.commit_undo(before, "freeze");
        self.flash(format!(
            "{} frozen \u{00b7} its instrument and effects rest \u{00b7} F unfreezes",
            job.name
        ));
    }

    /// Unfreeze the track under the cursor: its instrument and inserts play
    /// again. One undo step, which freezes it again without rendering.
    pub(crate) fn unfreeze_current(&mut self) {
        let index = self.nav.track_cursor;
        if self.nav.tracks.get(index).is_none_or(|t| t.frozen.is_none()) {
            return;
        }
        let before = self.nav.undo_checkpoint(UndoScope::Frozen { track_idx: index });
        self.nav.tracks[index].frozen = None;
        self.sync_frozen();
        self.nav.commit_undo(before, "unfreeze");
        self.flash(format!("{} unfrozen \u{00b7} u freezes it again", self.nav.tracks[index].name));
    }

    /// Tell the engine what every frozen track plays: its audio, or — where
    /// that is missing or out of date — its instrument; and a track the
    /// engine still has audio for that is frozen no longer, its instrument.
    /// After a freeze, an unfreeze, an undo, a load and every change of the
    /// tempo map. A song with nothing frozen sends nothing.
    ///
    /// The audio handed over is kept here until the engine has let go of
    /// it, so the audio thread never frees a buffer.
    pub(crate) fn sync_frozen(&mut self) {
        let mut commands = Vec::new();
        let mut holding = Vec::new();
        for track in &self.nav.tracks {
            let Some(track_id) = track.mixer_id else { continue };
            let audio = match &track.frozen {
                Some(frozen) => frozen.audio_for(&self.nav.tempo).ok().cloned(),
                None if self.engine_frozen.contains(&track_id) => None,
                None => continue,
            };
            if let Some(audio) = &audio {
                // One reference each, however often the same audio is sent:
                // two would never let the count fall to one.
                if !self.frozen_sent.iter().any(|sent| Arc::ptr_eq(sent, audio)) {
                    self.frozen_sent.push(Arc::clone(audio));
                }
                holding.push(track_id);
            }
            commands.push(MixerCommand::SetFrozen { track_id, audio });
        }
        self.engine_frozen = holding;
        self.frozen_sent.retain(|sent| Arc::strong_count(sent) > 1);
        for command in commands {
            let _ = self.engine.shared.mixer_command_tx.send(command);
        }
    }

    /// An edit reaching the frozen track at `index` asks to unfreeze it
    /// first, and does not happen. Returns whether it asked.
    pub(crate) fn ask_unfreeze_to_edit(&mut self, index: usize) -> bool {
        let Some(track) = self.nav.tracks.get(index).filter(|t| t.frozen.is_some()) else { return false };
        let question = format!("{} is frozen \u{00b7} unfreeze it to edit?  y/n", track.name);
        self.nav.track_cursor = index;
        self.nav.confirm_modal.show(ConfirmKind::Unfreeze, &question);
        true
    }

    /// A song-wide edit — a section moved or stamped, a stretch cut or
    /// pasted — that would change a frozen track's music: refused in words
    /// rather than leaving the frozen audio playing the old notes.
    pub(crate) fn refuse_if_frozen_music(&mut self) -> bool {
        let frozen = self.nav.tracks.iter().find(|t| t.frozen.is_some() && t.clips.iter().any(|c| !c.notes.is_empty()));
        match frozen {
            Some(track) => {
                let words = format!("{} is frozen \u{00b7} F on it unfreezes it, then try again", track.name);
                self.flash(words);
                true
            }
            None => false,
        }
    }
}
