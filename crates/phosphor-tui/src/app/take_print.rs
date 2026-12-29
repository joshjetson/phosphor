//! App methods: printing a comp (`c` in the take lanes) on a thread of its
//! own, with a progress line and `Esc` to cancel, then landing the print on
//! top of the comp's takes as one undo step.
//!
//! The render and the file are `phosphor_app::comp_print`'s; this is the
//! glue: the job, its words, and the landing — refused when the comp was
//! changed while it rendered, since the print is of a comp no longer there.

use std::sync::atomic::Ordering;

use phosphor_app::comp_print::{self, Job};
use phosphor_app::export::Running;
use phosphor_app::render::Progress;
use phosphor_app::state::comp::Comp;
use phosphor_app::state::Clip;

use super::*;

/// A print rendering on its own thread.
pub(crate) struct PrintJob {
    thread: std::thread::JoinHandle<Result<comp_print::Printed, String>>,
    progress: Arc<Progress>,
    running: Running,
    /// The track, by identity: rows can move while it renders.
    track_id: usize,
    /// The track's clips as the print found them, to tell an edit made
    /// while it ran.
    clips: Vec<Clip>,
    /// A tick inside the comp, which finds it again.
    anchor: i64,
}

impl App {
    /// `c`: print the comp under the take lanes — asking first on a frozen
    /// track, before anything is written.
    pub(crate) fn print_comp(&mut self) {
        let track_idx = self.nav.track_cursor;
        if self.print_job.is_some() {
            return self.flash("a print is already running \u{b7} esc cancels it");
        }
        if self.ask_unfreeze_to_edit(track_idx) {
            return;
        }
        let Some(comp) = self.nav.take_comp(track_idx) else { return };
        let track = &self.nav.tracks[track_idx];
        let (Some(track_id), clips) = (track.mixer_id, track.clips.clone()) else { return };
        let job = match Job::new(&clips, comp, &self.nav.tempo, &self.recordings_folder()) {
            Ok(job) => job,
            Err(why) => return self.flash(why),
        };
        let progress = Arc::new(Progress::default());
        let running = Running::new(&self.nav.tempo, job.span(), job.rate(), Arc::clone(&progress));
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-print".into()).spawn(move || job.run(&watched)) {
            Ok(thread) => {
                let anchor = self.nav.take_lanes.anchor;
                self.print_job = Some(PrintJob { thread, progress, running, track_id, clips, anchor });
                self.say_print_progress();
            }
            Err(e) => self.flash(format!("the print could not start: {e}")),
        }
    }

    /// "printing the comp · bar 3 of 6 · esc cancels".
    fn say_print_progress(&mut self) {
        let Some(job) = &self.print_job else { return };
        let words = format!("printing the comp \u{b7} {} \u{b7} esc cancels", job.running.line());
        self.flash(phosphor_app::state::elide_right(&words, 60));
    }

    /// Esc while a print renders: it stops within a second of sound, and
    /// nothing is written.
    pub(crate) fn cancel_print(&mut self) {
        if let Some(job) = &mut self.print_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
            job.running.cancelling = true;
        }
        self.say_print_progress();
    }

    /// Once a frame: the progress line, or the finished print landed.
    pub(crate) fn poll_print(&mut self) {
        match &self.print_job {
            Some(job) if job.thread.is_finished() => self.finish_print(),
            Some(_) => self.say_print_progress(),
            None => {}
        }
    }

    /// Quitting, or opening another song: stop a print still rendering and
    /// wait for it, leaving nothing behind.
    pub(crate) fn abandon_print(&mut self) {
        let Some(job) = self.print_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// The render is done: on top of the comp's takes, playing, as one
    /// undo step — or the reason not.
    fn finish_print(&mut self) {
        let Some(job) = self.print_job.take() else { return };
        let printed = match job.thread.join().unwrap_or_else(|_| Err("the print stopped".to_string())) {
            Ok(printed) => printed,
            Err(why) => return self.flash(why),
        };
        let Some(track_idx) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(job.track_id)) else {
            return self.flash("the track went while printing \u{b7} nothing changed");
        };
        // Changed while it rendered: the print is of a comp that is not
        // there any more. Its file goes with the next save.
        if self.nav.tracks[track_idx].clips != job.clips {
            return self.flash("the comp changed while printing \u{b7} c again");
        }
        let map = Arc::clone(&self.nav.tempo);
        let Some(piece) = job.clips.iter().position(|c| c.audio.is_some() && c.covers(job.anchor)) else { return };
        let path = if printed.path.as_os_str().is_empty() {
            printed.path.clone()
        } else {
            phosphor_app::sampler::sidecar::stored_path(self.session_path.as_deref(), &printed.path)
        };
        let take = phosphor_app::state::AudioTake { path, pcm: Some(Arc::clone(&printed.pcm)), skip: 0 };
        let done = self.edit_comp(track_idx, piece, "print comp", |clips, comp, _| {
            let at = comp_print::land(clips, comp, take, &printed, &map);
            Some(Comp { head: at, tail: at })
        });
        if done.is_some() {
            let here = self.nav.clip_at(track_idx, job.anchor);
            let count = here.and_then(|i| self.nav.tracks[track_idx].clips[i].audio.as_ref()).map_or(0, |a| a.takes.len());
            if self.nav.take_lanes.track == Some(job.track_id) {
                self.nav.take_lanes.row = count.saturating_sub(1);
            }
            self.flash(format!("comp printed as take {count} \u{b7} the old takes are kept \u{b7} u undoes"));
        }
    }
}
