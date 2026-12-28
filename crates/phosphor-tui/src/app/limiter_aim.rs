//! App methods: aiming the master's limiter — `A` on its panel asks, the
//! song is rendered and measured on its own thread with a progress line
//! and Esc to cancel, and the gain it found goes on the knob as one undo
//! step (asked about first if it would squash the song).
//!
//! The rendering and the measuring are `phosphor_app::fx::limiter_aim`'s;
//! this file is the glue: the question, the job, the undo step.

use std::sync::atomic::Ordering;

use phosphor_app::fx::limiter_aim::{master_limiter, Aim, Aimed, AIM_LUFS, PASSES, SQUASHED_DB};
use phosphor_app::render::{Progress, Stopped};
use phosphor_dsp::fx::limiter::{GAIN_MAX_DB, PARAM_GAIN};

use super::*;

/// An aim running on its own thread.
pub(crate) struct AimJob {
    thread: std::thread::JoinHandle<Result<Aimed, Stopped>>,
    progress: Arc<Progress>,
    /// Frames one pass goes through: the render's and each measure's.
    frames: u64,
    target: AimTarget,
}

/// What an aim was of: the master's place, its limiter's slot and settings,
/// and the song's undo state — so a result is only put on a knob that is
/// still the one it was worked out for.
#[derive(Clone, PartialEq)]
pub(crate) struct AimTarget {
    master: usize,
    slot: usize,
    params: Vec<f32>,
    song: u64,
}

/// A finished aim waiting on the squashed question.
pub(crate) struct PendingAim {
    target: AimTarget,
    aimed: Aimed,
}

impl App {
    /// The aim's target as the song stands now.
    fn aim_target(&self) -> Option<AimTarget> {
        let (master, slot) = master_limiter(&self.nav.tracks).ok()?;
        let params = self.nav.tracks[master].fx_chain[slot].params.clone();
        Some(AimTarget { master, slot, params, song: self.nav.undo_stack.newest_id() })
    }
}

impl App {
    /// `A` on a limiter's panel: on the master, ask; anywhere else, say
    /// where it works.
    pub(crate) fn request_aim(&mut self) {
        let on_master = self.nav.loop_fx().is_none() && self.nav.current_track().is_some_and(crate::state::TrackState::is_master);
        if !on_master {
            return self.flash("aim works on the master's limiter");
        }
        if self.aim_job.is_some() {
            return self.flash("already aiming \u{00b7} esc cancels it");
        }
        if let Err(why) = master_limiter(&self.nav.tracks) {
            return self.flash(why);
        }
        self.nav.confirm_modal.show(ConfirmKind::AimLimiter, &format!("aim {AIM_LUFS:.0} LUFS? y/n"));
    }

    /// The question answered yes: render and measure the song on a thread.
    pub(crate) fn start_aim(&mut self) {
        // A result the player said no to last time is forgotten.
        self.aim_pending = None;
        // The render builds its own plugins from the state each slot holds,
        // so that state is read from the live ones first, as an export does.
        self.nav.refresh_plugins();
        let Some(target) = self.aim_target() else { return };
        let aim = match Aim::new(phosphor_app::render::Song::of(&self.nav), self.nav.sample_rate) {
            Ok(aim) => aim,
            Err(why) => return self.flash(why),
        };
        // Taking the song over, it pauses what plays, as an export does.
        self.stop_playback();
        let frames = aim.frames_per_pass().max(1);
        let progress = Arc::new(Progress::default());
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-aim".into()).spawn(move || aim.run(&watched)) {
            Ok(thread) => {
                self.aim_job = Some(AimJob { thread, progress, frames, target });
                self.say_aim_progress();
            }
            Err(e) => self.flash(format!("the aim could not start: {e}")),
        }
    }

    /// "aiming at −14 LUFS · 37% · esc cancels".
    fn say_aim_progress(&mut self) {
        let Some(job) = &self.aim_job else { return };
        let done = job.progress.frames.load(Ordering::Relaxed) as f64;
        // The render and up to every pass, so the bar never runs backwards;
        // an aim that lands early simply finishes before it is full.
        let percent = (100.0 * done / (job.frames as f64 * (PASSES + 2) as f64)).min(99.0);
        let stopping = job.progress.cancel.load(Ordering::Relaxed);
        let words = if stopping { "stopping the aim\u{2026}".to_string() } else { format!("aiming at {AIM_LUFS:.0} LUFS \u{00b7} {percent:.0}% \u{00b7} esc cancels") };
        self.flash(words);
    }

    /// Whether Esc is for a running aim.
    pub(crate) fn esc_reaches_aim(&self) -> bool {
        self.aim_job.is_some() && !self.nav.confirm_modal.open
    }

    /// Esc while aiming: stop. The knob is left as it was, and the scratch
    /// file goes with the job.
    pub(crate) fn cancel_aim(&mut self) {
        if let Some(job) = &self.aim_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
        self.say_aim_progress();
    }

    /// Once a frame: the progress line, or the finished aim.
    pub(crate) fn poll_aim(&mut self) {
        if !self.aim_job.as_ref().is_some_and(|job| job.thread.is_finished()) {
            if self.aim_job.is_some() {
                self.say_aim_progress();
            }
            return;
        }
        let Some(job) = self.aim_job.take() else { return };
        match job.thread.join() {
            Ok(Ok(aimed)) => self.aim_found(job.target, aimed),
            Ok(Err(Stopped::Cancelled)) => self.flash("aim cancelled \u{00b7} the gain is as it was"),
            Ok(Err(Stopped::Sink(e))) => self.flash(format!("the aim could not use its scratch file: {e}")),
            Err(_) => self.flash("the aim stopped \u{00b7} the gain is as it was"),
        }
    }

    /// Quitting: stop an aim still going and wait, so its scratch file is
    /// gone before the application is.
    pub(crate) fn abandon_aim(&mut self) {
        let Some(job) = self.aim_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// What came of an aim: out of reach said plainly, too much limiting
    /// asked about, anything else put on the knob.
    fn aim_found(&mut self, target: AimTarget, aimed: Aimed) {
        if !aimed.reached {
            return self.flash(if aimed.gain_db >= GAIN_MAX_DB {
                format!("even +{GAIN_MAX_DB:.0} dB only reaches {:.1} LUFS \u{00b7} turn the mix up before the limiter", aimed.lufs)
            } else {
                format!("already {:.1} LUFS with no gain \u{00b7} turn the mix down before the limiter", aimed.lufs)
            });
        }
        self.aim_pending = Some(PendingAim { target, aimed });
        if aimed.most_reduction_db > SQUASHED_DB {
            let question = format!(
                "{AIM_LUFS:.0} LUFS needs {:.0} dB of limiting and will sound squashed \u{00b7} streaming turns loud songs down anyway \u{00b7} aim anyway? y/n",
                aimed.most_reduction_db
            );
            return self.nav.confirm_modal.show(ConfirmKind::AimSquashed, &question);
        }
        self.apply_pending_aim();
    }

    /// Put the found gain on the master's limiter as one undo step — if
    /// the song and that limiter are still what the aim measured.
    pub(crate) fn apply_pending_aim(&mut self) {
        let Some(PendingAim { target, aimed }) = self.aim_pending.take() else { return };
        if self.aim_target().as_ref() != Some(&target) {
            return self.flash("the song changed while aiming \u{00b7} aim again");
        }
        let (master, slot) = (target.master, target.slot);
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: master });
        self.write_fx_param(master, slot, PARAM_GAIN, aimed.gain_db);
        self.nav.commit_undo(before, "aim the limiter");
        self.flash(format!("{} \u{00b7} u undoes", aimed.sentence()));
    }
}
