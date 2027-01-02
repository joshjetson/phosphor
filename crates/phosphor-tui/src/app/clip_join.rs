//! App methods: joining clips — `g` on the lanes with two or more clips
//! selected (or on a held clip, which joins the one after it), and "join
//! clips" on the menu of several selected.
//!
//! What may be joined, and how clips of notes become one, is
//! `phosphor_app::state::clip_join`'s; recordings are rendered into one
//! new recording on the bounce's thread (`BounceKind::Join`), with its
//! progress line and Esc, and land when it is done. Either way the join is
//! one undo step and the clip it made is selected.

use phosphor_app::bounce;
use phosphor_app::state::clip_join::{JoinKind, JoinPlan};

use super::bounce::BounceKind;
use super::freeze::Sound;
use super::*;
use crate::state::undo::UndoScope;
use crate::state::TrackElement;

impl App {
    /// `g` on a selected clip: the clips selected joined into one. A held
    /// clip — whose H and L are its edges, so it widens no selection —
    /// joins the clip after it.
    pub(crate) fn join_key(&mut self) {
        let mut picked = self.nav.selected_clips();
        if let (true, Some((track, clip)), 1) = (self.nav.element_locked, self.nav.cursor_clip(), picked.len()) {
            let clips = &self.nav.tracks[track].clips;
            if clip + 1 >= clips.len() {
                return self.flash(format!("clip {} is the last on its track \u{00b7} nothing after it to join", clips[clip].number));
            }
            picked.push((track, clip + 1));
        }
        let plan = match self.nav.join_plan(&picked) {
            Ok(plan) => plan,
            Err(why) => return self.flash(why),
        };
        match plan.kind {
            JoinKind::Notes => self.join_notes(&plan),
            JoinKind::Audio => self.start_audio_join(&plan),
        }
    }

    /// Clips of notes joined at once, in one undo step.
    fn join_notes(&mut self, plan: &JoinPlan) {
        let track_idx = plan.track;
        let held = self.nav.element_locked;
        let count = self.clip_counts().get(track_idx).copied().unwrap_or(0);
        let before = self.nav.undo_checkpoint(UndoScope::TrackClips { track_idx });
        let Some(at) = self.nav.join_note_clips(track_idx, &plan.clips) else { return };
        self.land_joined(track_idx, at, count, held, plan.clips.len());
        self.nav.commit_undo(before, "join clips");
    }

    /// The joined clip on the engine and under the cursor, held if the
    /// first was, and the bar told what happened.
    fn land_joined(&mut self, track_idx: usize, at: usize, count: usize, held: bool, joined: usize) {
        self.nav.clip_marks.clear();
        self.nav.clamp_clip_selection(track_idx);
        self.resync_track_clips_to_audio(track_idx, count);
        // A recording's join lands a moment later: the cursor goes onto it
        // only if the player is still on its track.
        if self.nav.focused_pane == Pane::Tracks && self.nav.track_cursor == track_idx {
            self.point_at(track_idx, TrackElement::Clip(at));
            self.nav.element_locked = held;
        }
        self.nav.sync_clip_view_target();
        let clip = &self.nav.tracks[track_idx].clips[at];
        let span = phosphor_app::state::span_words(&self.nav.tempo, clip.start_tick, clip.end_tick());
        self.flash(format!("{joined} clips joined into clip {} \u{00b7} {span} \u{00b7} u undoes", clip.number));
    }

    /// Recordings: what they play rendered into one new recording, on the
    /// bounce's thread — refused first where a bounce would be.
    fn start_audio_join(&mut self, plan: &JoinPlan) {
        let why = if self.bounce_job.is_some() {
            Some("a render is already running \u{00b7} let it finish, then g".to_string())
        } else if self.engine.transport.is_recording() {
            Some("stop recording first (spc+r) \u{00b7} then join".to_string())
        } else if self.session_path.is_none() {
            Some(phosphor_app::freeze::save_first("joined"))
        } else {
            None
        };
        if let Some(why) = why {
            return self.flash(why);
        }
        let Some(session) = self.session_path.clone() else { return };
        let track = &self.nav.tracks[plan.track];
        let (Some(track_id), name, sound) = (track.mixer_id, track.name.clone(), Sound::of(track)) else { return };
        let names: Vec<(usize, i64)> = plan.clips.iter().filter_map(|&c| self.nav.clip_name(plan.track, c)).collect();
        let maps = (&self.nav.tempo, &self.nav.chord_map);
        let job = bounce::Job::new_for(&self.nav.tracks, plan.track, Some(&plan.clips), maps, self.nav.sample_rate, &session, bounce::Purpose::Join);
        match job {
            Ok(job) => self.run_bounce_job(job, (track_id, name, sound), BounceKind::Join(names), Some(plan.clips.len())),
            Err(why) => self.flash(why),
        }
    }

    /// The render of a join of recordings is done, and the track as it
    /// was: the clips it joined make way for the one it made, in one undo
    /// step.
    pub(super) fn land_joined_recording(&mut self, track_idx: usize, names: &[(usize, i64)], made: Vec<crate::state::Clip>) {
        let picked: Vec<usize> = names.iter().filter_map(|&name| self.nav.named_clip(name)).map(|(_, c)| c).collect();
        let (Some(mut clip), true) = (made.into_iter().next(), picked.len() == names.len()) else {
            return self.flash("the clips changed while joining \u{00b7} g again");
        };
        let clips = &self.nav.tracks[track_idx].clips;
        let (start, end) = (clips[picked[0]].start_tick, clips[picked[picked.len() - 1]].end_tick());
        // Exactly the span the clips took: nothing rang on past it.
        clip.start_tick = start;
        clip.length_ticks = end - start;
        clip.width = crate::state::Clip::width_for(clip.length_ticks);
        let held = self.nav.element_locked;
        let count = clips.len();
        let before = self.nav.undo_checkpoint(UndoScope::TrackClips { track_idx });
        let list = &mut self.nav.tracks[track_idx].clips;
        for &c in picked.iter().rev() {
            list.remove(c);
        }
        list.push(clip);
        self.nav.order_track_clips(track_idx);
        let Some(at) = self.nav.tracks[track_idx].clips.iter().position(|c| c.start_tick == start) else { return };
        self.land_joined(track_idx, at, count, held, picked.len());
        self.nav.commit_undo(before, "join clips");
    }
}
