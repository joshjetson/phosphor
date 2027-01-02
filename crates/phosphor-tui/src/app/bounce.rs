//! App methods: bouncing a track — `b` renders it, or the clips picked on
//! it, on a thread of its own with a progress line and Esc on its row to
//! cancel, then lays the audio on a new audio track under it and mutes it;
//! `B` asks, then replaces it with its audio. One undo step either way.
//!
//! The rendering, the cutting and the new track are
//! `phosphor_app::bounce`'s; this file is the glue: the job, the engine,
//! the undo step, the questions.

use std::sync::atomic::Ordering;

use phosphor_app::bounce;
use phosphor_app::export::Running;
use phosphor_app::render::Progress;

use super::freeze::Sound;
use super::*;
use crate::state::undo::{StateSlice, UndoScope};

/// A bounce rendering on its own thread.
pub(crate) struct BounceJob {
    thread: std::thread::JoinHandle<Result<Vec<crate::state::Clip>, String>>,
    progress: Arc<Progress>,
    running: Running,
    /// The track, by identity: rows can move while it renders.
    track_id: usize,
    name: String,
    /// What the render is of, to tell an edit made while it ran.
    pub(super) sound: Sound,
    /// What the audio is for.
    pub(super) kind: BounceKind,
    /// How many clips were picked, for the words at the end; `None` for
    /// the whole track.
    picked: Option<usize>,
}

/// What a render on the bounce's thread is for: one job at a time, one
/// progress line, one Esc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BounceKind {
    /// `b`: a new audio track under the source, which is muted.
    Beside,
    /// `B`: the track replaced by its audio.
    InPlace,
    /// `g` on recordings: the clips, by name, joined into the one clip the
    /// render makes — see `clip_join`.
    Join(Vec<(usize, i64)>),
}

impl App {
    /// `b` on the tracks pane — the track under the cursor, or the clips
    /// picked on it — or `B`, which asks first and bounces the whole track
    /// in its place.
    pub(crate) fn bounce_key(&mut self, in_place: bool) {
        if self.bounce_target(in_place).is_none() {
            return;
        }
        if in_place {
            let name = phosphor_app::state::elide_right(&self.nav.tracks[self.nav.track_cursor].name, 12);
            let question = format!("Replace '{name}' with its audio?  y/n");
            self.nav.confirm_modal.show(ConfirmKind::BounceInPlace, &question);
            return;
        }
        self.start_bounce(false);
    }

    /// The track at the cursor and the clips picked on it, or why it does
    /// not bounce — said.
    fn bounce_target(&mut self, in_place: bool) -> Option<(usize, Option<Vec<usize>>)> {
        let index = self.nav.track_cursor;
        let track = self.nav.tracks.get(index)?;
        let why = if self.bounce_job.is_some() {
            Some("a bounce is already running \u{00b7} esc on its row cancels it".to_string())
        } else if self.engine.transport.is_recording() {
            Some("stop recording first (spc+r) \u{00b7} then bounce".to_string())
        } else if track.plays_hardware() {
            Some(super::freeze::EXTERNAL_OFFLINE.to_string())
        } else if in_place && track.dream_track().is_some_and(phosphor_app::dream::snapshot::DreamTrack::sends) {
            Some(super::freeze::LAYER_SENDS.to_string())
        } else if self.session_path.is_none() {
            Some(phosphor_app::freeze::save_first("bounced"))
        } else {
            // Replaced, the track would leave the key it gives gone.
            let keyed = self
                .nav
                .tracks
                .iter()
                .find(|t| in_place && track.mixer_id.is_some_and(|id| phosphor_app::sidechain::keys_off(t, id)));
            keyed.map(|other| format!("'{}' keys off it \u{00b7} b bounces beside it", phosphor_app::state::elide_right(&other.name, 12)))
        };
        // The clips picked on this track — the cursor's and those marked
        // beside it — or, with none, the whole of it. `B` is always the
        // whole track: it is the track that goes.
        let picked: Option<Vec<usize>> = (!in_place && self.nav.cursor_clip().is_some())
            .then(|| self.nav.selected_clips().into_iter().filter(|&(t, _)| t == index).map(|(_, c)| c).collect());
        let why = why.or_else(|| bounce::refusal(track, picked.as_deref(), (&self.nav.tempo, &self.nav.chord_map), "bounce"));
        if let Some(why) = why {
            self.flash(why);
            return None;
        }
        Some((index, picked))
    }

    /// Render the bounce on a thread of its own.
    pub(crate) fn start_bounce(&mut self, in_place: bool) {
        let Some((index, picked)) = self.bounce_target(in_place) else { return };
        let Some(session) = self.session_path.clone() else { return };
        // The render builds its own plugins from the state each slot
        // holds, so that state is read from the live ones first: what is
        // bounced is what was being heard.
        self.nav.refresh_plugins();
        let track = &self.nav.tracks[index];
        let (Some(track_id), name, sound) = (track.mixer_id, track.name.clone(), Sound::of(track)) else { return };
        let job = bounce::Job::new(&self.nav.tracks, index, picked.as_deref(), (&self.nav.tempo, &self.nav.chord_map), self.nav.sample_rate, &session);
        let job = match job {
            Ok(job) => job,
            Err(why) => return self.flash(why),
        };
        let kind = if in_place { BounceKind::InPlace } else { BounceKind::Beside };
        self.run_bounce_job(job, (track_id, name, sound), kind, picked.map(|p| p.len()));
    }

    /// `job` rendering on a thread of its own, its progress said until it
    /// lands — a bounce, or a join of recordings.
    pub(crate) fn run_bounce_job(&mut self, job: bounce::Job, (track_id, name, sound): (usize, String, Sound), kind: BounceKind, picked: Option<usize>) {
        let progress = Arc::new(Progress::default());
        let running = job.running(Arc::clone(&progress));
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-bounce".into()).spawn(move || job.run(&watched)) {
            Ok(thread) => {
                crate::debug_log::user(&format!("bounce \u{2192} {name}"));
                self.bounce_job = Some(BounceJob { thread, progress, running, track_id, name, sound, kind, picked });
                self.say_bounce_progress();
            }
            Err(e) => self.flash(format!("the render could not start: {e}")),
        }
    }

    /// "bouncing synth · bar 12 of 48 · esc cancels".
    fn say_bounce_progress(&mut self) {
        let Some(job) = &self.bounce_job else { return };
        let name = phosphor_app::state::elide_right(&job.name, 12);
        let doing = if matches!(job.kind, BounceKind::Join(_)) { "joining clips on" } else { "bouncing" };
        let words = format!("{doing} {name} \u{00b7} {} \u{00b7} esc cancels", job.running.line());
        self.flash(words);
    }

    /// Whether the render running is a join of recordings.
    pub(crate) fn joining(&self) -> bool {
        self.bounce_job.as_ref().is_some_and(|job| matches!(job.kind, BounceKind::Join(_)))
    }

    /// Whether Esc is for the running bounce: on its track's row, with
    /// nothing else to back out of.
    pub(crate) fn esc_reaches_bounce(&self) -> bool {
        self.bounce_job.as_ref().is_some_and(|job| self.esc_reaches_row(job.track_id))
    }

    /// Esc, and yes: stop the bounce. It notices within a block; nothing
    /// is written.
    pub(crate) fn cancel_bounce(&mut self) {
        if let Some(job) = &mut self.bounce_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
            job.running.cancelling = true;
        }
        self.say_bounce_progress();
    }

    /// Once a frame: the progress line, or the finished bounce.
    pub(crate) fn poll_bounce(&mut self) {
        match &self.bounce_job {
            Some(job) if job.thread.is_finished() => self.finish_bounce(),
            Some(_) => self.say_bounce_progress(),
            None => {}
        }
    }

    /// Quitting, or opening another song: stop a bounce still rendering
    /// and wait for it.
    pub(crate) fn abandon_bounce(&mut self) {
        let Some(job) = self.bounce_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// The render is done: the new audio track under the source, the source
    /// muted — or, in place, gone — as one undo step; or the reason not.
    fn finish_bounce(&mut self) {
        let Some(job) = self.bounce_job.take() else { return };
        let clips = match job.thread.join().unwrap_or_else(|_| Err("the bounce stopped".to_string())) {
            Ok(clips) => clips,
            Err(why) => return self.flash(why),
        };
        let shown = phosphor_app::state::elide_right(&job.name, 12);
        let (doing, done, again) =
            if matches!(job.kind, BounceKind::Join(_)) { ("joining", "joined", "g") } else { ("bouncing", "bounced", "b") };
        // The track may have moved, or gone, while it rendered.
        let Some(index) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(job.track_id)) else {
            return self.flash(format!("'{shown}' is gone \u{00b7} nothing {done}"));
        };
        // Changed while it rendered: the audio is of a track that is no
        // longer there. Nothing changes; the file goes with the next save.
        if Sound::of(&self.nav.tracks[index]) != job.sound {
            return self.flash(format!("'{shown}' changed while {doing} \u{00b7} {again} again"));
        }
        let in_place = match &job.kind {
            BounceKind::Join(names) => return self.land_joined_recording(index, names, clips),
            kind => *kind == BounceKind::InPlace,
        };
        // In place, the source's own name goes with it: `wave-au` bounced
        // in place stays `wave-au`.
        let taken: Vec<&str> =
            self.nav.tracks.iter().enumerate().filter(|&(i, _)| !(in_place && i == index)).map(|(_, t)| t.name.as_str()).collect();
        let name = bounce::bounced_name(&job.name, &taken);
        let made = bounce::new_track(&self.nav.tracks[index], &name, clips);
        let source = Box::new(self.nav.tracks[index].with_plugins_read());
        let mix_before = self.nav.undo_checkpoint(UndoScope::TrackMix { track_idx: index });
        let dest = index + 1;
        self.materialize_track(dest, &made);
        let Some(new) = self.nav.tracks.get(dest).map(|t| Box::new(t.clone())) else { return };
        if in_place {
            self.remove_track(index);
            self.nav.track_cursor = index;
            self.nav.push_undo_step(
                StateSlice::Group(vec![
                    StateSlice::Track { track_idx: index, track: Some(source) },
                    StateSlice::Track { track_idx: index + 1, track: None },
                ]),
                StateSlice::Group(vec![
                    StateSlice::Track { track_idx: index + 1, track: Some(new) },
                    StateSlice::Track { track_idx: index, track: None },
                ]),
                "bounce in place",
            );
            // The new name is said, being the surprise when a number
            // had to go on it.
            return self.flash(format!("'{shown}' bounced to audio track '{name}' \u{00b7} u undoes"));
        }
        if let Some(track) = self.nav.tracks.get_mut(index) {
            track.muted = true;
            track.sync_to_audio();
        }
        let mix_after = StateSlice::capture(&self.nav, UndoScope::TrackMix { track_idx: index });
        // A mute lane on the source is overridden by the mute; the step
        // keeps it, so `u` hands the lane its control back.
        self.nav.push_undo_step_turning(
            StateSlice::Group(vec![mix_before, StateSlice::Track { track_idx: dest, track: None }]),
            StateSlice::Group(vec![StateSlice::Track { track_idx: dest, track: Some(new) }, mix_after]),
            "bounce",
        );
        // Muted whole, clips picked or not, as a bounced track is in Live:
        // one rule, and the mute is there on its row to see and undo.
        self.flash(match job.picked {
            Some(n) => format!("{n} clip{} to '{name}' \u{00b7} {shown} muted \u{00b7} u undoes", if n == 1 { "" } else { "s" }),
            None => format!("'{shown}' bounced to '{name}' \u{00b7} {shown} muted \u{00b7} u undoes"),
        });
    }
}
