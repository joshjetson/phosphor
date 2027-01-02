//! App methods: the player's fades on audio clips — the `-- FADES --` mode
//! on a held clip, `F` to the playhead, and the edit every key and the
//! mouse's fade handles go through.
//!
//! What a fade is and how a crossfade sits are `phosphor_app::state::
//! audio_fade`'s; this is the keys, the undo step and the words. A run of
//! keys in the mode is one undo step, folded as it goes, so `u` at any
//! point takes back the whole visit so far.

use super::*;

use crossterm::event::KeyEvent;
use crate::state::TrackElement;
use phosphor_app::state::audio_fade::{self, FadeEnd, FadeMode, FadeSlot};
use phosphor_core::fade::Fade;

/// What lengthening a crossfade past its clips' hidden audio is told.
pub(crate) const CROSS_CAPPED: &str = "longest fade \u{b7} no more hidden audio under the clips";

impl App {
    /// `f` on a held audio clip: the fades mode, on its fade-in.
    pub(crate) fn enter_fades(&mut self, clip_idx: usize) {
        if self.audio_clip(clip_idx).is_none() {
            self.flash("fades are for audio clips");
            return;
        }
        let mark = self.nav.begin_undo_gesture();
        self.nav.fade_mode = Some(FadeMode { end: FadeEnd::In, mark });
        self.flash("fades \u{b7} hl fade in \u{b7} HL fade out \u{b7} jk shape \u{b7} x cross");
    }

    /// Out of the fades mode, the clip still held. Its run of keys is
    /// already one step; nothing after joins it.
    pub(crate) fn leave_fades(&mut self) {
        if self.nav.fade_mode.take().is_some() {
            self.nav.end_undo_gesture();
        }
    }

    /// The fades mode's end, while it is on and the clip it is on is still
    /// held — anything else that let go of the clip ends it.
    pub(crate) fn fade_mode_clip(&self) -> Option<(usize, FadeEnd)> {
        let mode = self.nav.fade_mode?;
        match self.nav.track_element {
            TrackElement::Clip(idx) if self.nav.element_locked && self.audio_clip(idx).is_some() => Some((idx, mode.end)),
            _ => None,
        }
    }

    /// A key in the fades mode. Answers whether it was the mode's; the
    /// rest — undo, the transport, the panes — go on as anywhere.
    pub(crate) fn fade_mode_key(&mut self, key: KeyEvent) -> bool {
        let Some((idx, end)) = self.fade_mode_clip() else { return false };
        let key = capital(key, Arrows::Across);
        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.leave_fades();
                self.flash("fades done \u{b7} the clip is still held");
            }
            KeyCode::Char('h') | KeyCode::Left => self.step_fade(idx, FadeEnd::In, -1),
            KeyCode::Char('l') | KeyCode::Right => self.step_fade(idx, FadeEnd::In, 1),
            KeyCode::Char('H') => self.step_fade(idx, FadeEnd::Out, -1),
            KeyCode::Char('L') => self.step_fade(idx, FadeEnd::Out, 1),
            KeyCode::Char('k') | KeyCode::Up => self.step_fade_shape(idx, end, 1),
            KeyCode::Char('j') | KeyCode::Down => self.step_fade_shape(idx, end, -1),
            KeyCode::Char('x') => self.toggle_crossfade(idx, end),
            KeyCode::Backspace | KeyCode::Delete => self.clear_fade(idx, end),
            // Nothing else is a fade's: said rather than swallowed.
            KeyCode::Char(c) if c != 'u' && c != ' ' => {
                self.flash("in fades \u{b7} hl HL length \u{b7} jk shape \u{b7} esc done");
            }
            _ => return false,
        }
        true
    }

    /// The end the mode is on, moved to `end`: the keys that changed it
    /// say which, so j/k after H turn the fade-out.
    fn focus_fade(&mut self, end: FadeEnd) {
        if let Some(mode) = self.nav.fade_mode.as_mut() {
            mode.end = end;
        }
    }

    /// The fade the `end` of clip `clip_idx` on the cursor track is, and
    /// the tick it starts from — the clip's first for a fade-in or a
    /// crossfade, its last for a fade-out.
    fn fade_slot(&self, clip_idx: usize, end: FadeEnd) -> Option<(FadeSlot, Fade, i64)> {
        let clips = &self.nav.current_track()?.clips;
        let slot = audio_fade::slot(clips, clip_idx, end);
        let clip = clips.get(slot.clip)?;
        let edge = if slot.end == FadeEnd::In { clip.start_tick } else { clip.end_tick() };
        Some((slot, audio_fade::fade_of(clips, slot), edge))
    }

    /// h/l and H/L in the mode: the fade's handle a grid step that way —
    /// with snap off, a column. Away from the clip's edge lengthens it.
    fn step_fade(&mut self, clip_idx: usize, end: FadeEnd, dir: i64) {
        self.focus_fade(end);
        let Some((_, fade, edge)) = self.fade_slot(clip_idx, end) else { return };
        let ticks = match end {
            FadeEnd::In => self.key_place(edge + fade.ticks, dir) - edge,
            FadeEnd::Out => edge - self.key_place(edge - fade.ticks, dir),
        };
        let first = !fade.is_on();
        let capped = self.write_fade(clip_idx, end, "fade length", move |f| Fade { ticks, ..f });
        if first && ticks <= 0 {
            self.flash(format!("no {} to shorten \u{b7} {} lengthens it", end.words(), if end == FadeEnd::In { "l" } else { "H" }));
            return;
        }
        if capped {
            self.flash(CROSS_CAPPED);
            return;
        }
        self.say_fade(clip_idx, end);
    }

    /// j/k in the mode: the shape of the fade in focus, round the five.
    pub(super) fn step_fade_shape(&mut self, clip_idx: usize, end: FadeEnd, steps: i32) {
        let Some((_, fade, _)) = self.fade_slot(clip_idx, end) else { return };
        if !fade.is_on() {
            self.flash(format!("no {} yet \u{b7} {} makes one", end.words(), if end == FadeEnd::In { "l" } else { "H" }));
            return;
        }
        let shape = fade.shape.cycle(steps);
        self.write_fade(clip_idx, end, "fade shape", move |f| Fade { shape, ..f });
        self.say_fade(clip_idx, end);
    }

    /// Backspace in the mode: the fade in focus gone — a crossfade with it.
    /// No question: it is one step to undo, and small.
    fn clear_fade(&mut self, clip_idx: usize, end: FadeEnd) {
        let Some((slot, fade, _)) = self.fade_slot(clip_idx, end) else { return };
        if !fade.is_on() {
            self.flash(format!("no {} to clear", end.words()));
            return;
        }
        self.write_fade(clip_idx, end, "clear fade", |_| Fade::default());
        if slot.cross {
            self.set_cross(slot.clip, false, "clear crossfade");
        }
        self.flash(format!("{} cleared \u{b7} u brings it back", if slot.cross { "crossfade" } else { end.words() }));
    }

    /// `x` in the mode: the end in focus crosses with the clip it butts,
    /// or stops crossing and is a plain fade again, its length kept.
    fn toggle_crossfade(&mut self, clip_idx: usize, end: FadeEnd) {
        let Some(track) = self.nav.current_track() else { return };
        let clips = &track.clips;
        // A fade-out's crossfade is the fade-in of the clip after.
        let target = match end {
            FadeEnd::In => Some(clip_idx),
            FadeEnd::Out => audio_fade::butting_after(clips, clip_idx),
        };
        let Some(target) = target else {
            self.flash("no clip starts where this one ends");
            return;
        };
        if audio_fade::crossing_in(clips, target) {
            self.set_cross(target, false, "plain fade");
            self.say_fade(clip_idx, end);
            return;
        }
        if let Some(why) = audio_fade::cross_refusal(clips, target, &self.nav.tempo) {
            self.flash(why);
            return;
        }
        let ticks = clips[target].audio.as_ref().map_or(0, |a| a.fades.fade_in.ticks);
        let ticks = if ticks > 0 { ticks } else { audio_fade::FIRST_TICKS };
        self.edit_clips(&[self.nav.track_cursor], "crossfade", |nav| {
            if let Some(a) = nav.tracks[nav.track_cursor].clips[target].audio.as_mut() {
                a.fades.cross = true;
                a.fades.fade_in = Fade { ticks, shape: audio_fade::CROSS_SHAPE };
            }
        });
        self.fold_fade_run();
        self.say_fade(clip_idx, end);
    }

    /// Mark clip `target`'s fade-in crossing or not, as one step.
    fn set_cross(&mut self, target: usize, cross: bool, label: &'static str) {
        self.edit_clips(&[self.nav.track_cursor], label, |nav| {
            if let Some(a) = nav.tracks[nav.track_cursor].clips[target].audio.as_mut() {
                a.fades.cross = cross;
            }
        });
        self.fold_fade_run();
    }

    /// Change the `end` fade of clip `clip_idx` on the cursor track by
    /// `make` — and, when it is one of several clips selected, the same end
    /// of every selected audio clip: the same length or shape on all, as
    /// batch fades are. Each is kept within what its own clip has room for.
    ///
    /// Answers whether a crossfade was asked to be longer than the audio
    /// hidden past its clips' edges reaches, and was held there.
    pub(crate) fn write_fade(&mut self, clip_idx: usize, end: FadeEnd, label: &'static str, make: impl Fn(Fade) -> Fade) -> bool {
        let here = (self.nav.track_cursor, clip_idx);
        let selected = self.nav.selected_clips();
        let targets: Vec<(usize, usize)> = if selected.len() > 1 && selected.contains(&here) { selected } else { vec![here] };
        let mut tracks: Vec<usize> = targets.iter().map(|&(t, _)| t).collect();
        tracks.dedup();
        let mut capped = false;
        self.edit_clips(&tracks, label, |nav| {
            let map = std::sync::Arc::clone(&nav.tempo);
            for &(t, c) in &targets {
                let Some(track) = nav.tracks.get_mut(t) else { continue };
                if track.clips.get(c).is_none_or(|clip| clip.audio.is_none()) {
                    continue;
                }
                let slot = audio_fade::slot(&track.clips, c, end);
                let longest = audio_fade::longest(&track.clips, slot, &map);
                let mut fade = make(audio_fade::fade_of(&track.clips, slot));
                capped |= slot.cross && fade.ticks > longest;
                fade.ticks = fade.ticks.clamp(0, longest);
                audio_fade::set(&mut track.clips, slot, fade);
            }
        });
        self.fold_fade_run();
        capped
    }

    /// In the mode, the step just made joins the visit's one step.
    fn fold_fade_run(&mut self) {
        if let Some(mark) = self.nav.fade_mode.map(|m| m.mark) {
            let next = self.nav.fold_undo_since(mark);
            if let Some(mode) = self.nav.fade_mode.as_mut() {
                mode.mark = next;
            }
        }
    }

    /// The fade at the `end` of clip `clip_idx`, said on the bottom bar.
    pub(crate) fn say_fade(&mut self, clip_idx: usize, end: FadeEnd) {
        let Some((slot, mut fade, edge)) = self.fade_slot(clip_idx, end) else { return };
        let clips = self.nav.current_track().map(|t| t.clips.as_slice()).unwrap_or_default();
        // A crossfade set longer than its hidden audio — a clip trimmed
        // since — plays only what there is, and reads so.
        if slot.cross {
            fade.ticks = fade.ticks.min(audio_fade::longest(clips, slot, &self.nav.tempo));
        }
        let mut words = audio_fade::words(slot.end, slot.cross, fade, edge, &self.nav.tempo);
        if slot.cross {
            match audio_fade::crossing_ticks(clips, slot.clip, &self.nav.tempo) {
                Some((0, _)) => words.push_str(" \u{b7} after the seam"),
                Some((_, 0)) => words.push_str(" \u{b7} before the seam"),
                Some(_) => {}
                None => words = "no audio past the edges \u{b7} trim a clip first".to_string(),
            }
        }
        self.flash(words);
    }

    /// `F` on a held audio clip: a fade to the playhead from the nearer
    /// end — in the clip's first half the fade-in ends there, in its
    /// second the fade-out starts there.
    pub(crate) fn fade_to_playhead(&mut self, clip_idx: usize) {
        let Some(clip) = self.nav.current_track().and_then(|t| t.clips.get(clip_idx)) else { return };
        if clip.audio.is_none() {
            self.flash("fades are for audio clips");
            return;
        }
        let at = self.engine.transport.position_ticks();
        let (start, end) = (clip.start_tick, clip.end_tick());
        if at <= start || at >= end {
            self.flash("put the playhead inside the clip first");
            return;
        }
        let (side, ticks) = if at - start <= end - at { (FadeEnd::In, at - start) } else { (FadeEnd::Out, end - at) };
        self.write_fade(clip_idx, side, "fade to playhead", move |f| Fade { ticks, ..f });
        self.say_fade(clip_idx, side);
    }

    /// Each audio track's runs of razor pieces, told to the engine whenever
    /// the clips have changed them — the whole table for that track, so a
    /// clip added, taken away or moved between runs leaves no stale word on
    /// the audio thread. Worked out here, off it, so it reads each run's
    /// ends in constant time however many pieces the run has. A walk of the
    /// clips a key, on the screen's thread.
    fn reconcile_runs(&mut self) {
        for track in &self.nav.tracks {
            let (true, Some(id)) = (track.is_audio(), track.mixer_id) else { continue };
            let table = audio_fade::runs(&track.clips, &self.nav.tempo);
            if self.sent_runs.get(&id) == Some(&table) {
                continue;
            }
            for (clip_index, &run) in table.iter().enumerate() {
                let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetClipRun { track_id: id, clip_index, run });
            }
            self.sent_runs.insert(id, table);
        }
    }

    /// After every key and click: a crossfade whose join has broken is a
    /// plain fade-in again, the engine told; and the mode is put away once
    /// its clip is let go.
    pub(crate) fn reconcile_fades(&mut self) {
        if self.nav.fade_mode.is_some() && self.fade_mode_clip().is_none() {
            self.leave_fades();
        }
        self.reconcile_runs();
        // Not mid-gesture: a clip dragged, or ridden by the keys, away from
        // its crossfade and back again keeps it. Settled when the gesture
        // is over, on where it ended.
        if self.mouse.grab.is_some() || (self.clip_ride.is_some() && self.nav.element_locked) {
            return;
        }
        for track_idx in 0..self.nav.tracks.len() {
            let Some(track) = self.nav.tracks.get_mut(track_idx) else { continue };
            if !track.is_audio() {
                continue;
            }
            for clip_idx in audio_fade::settle(track) {
                self.sync_clip_to_audio(track_idx, clip_idx);
            }
        }
    }
}
