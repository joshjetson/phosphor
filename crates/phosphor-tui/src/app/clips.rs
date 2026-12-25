//! App methods: clip manipulation (move, stretch, yank, paste, duplicate).

use super::*;

impl App {
    /// Move a clip left/right by one beat (changes start_tick, keeps length).
    pub(crate) fn move_clip(&mut self, clip_idx: usize, direction: i64) {
        use crate::debug_log as dbg;
        let ppq = phosphor_core::transport::Transport::PPQ;
        let beat_ticks = ppq;

        let track_idx = self.nav.track_cursor;
        if let Some(track) = self.nav.tracks.get(track_idx) {
            if let Some(clip) = track.clips.get(clip_idx) {
                let old_start = clip.start_tick;
                let clip_len = clip.length_ticks;
                let mut new_start = (old_start + direction * beat_ticks).max(0);

                // Collision: don't overlap adjacent clips
                if direction < 0 {
                    let prev_end = track.clips.iter()
                        .filter(|c| c.start_tick < old_start)
                        .map(|c| c.start_tick + c.length_ticks)
                        .max();
                    if let Some(pe) = prev_end {
                        new_start = new_start.max(pe);
                    }
                } else {
                    let next_start = track.clips.iter()
                        .filter(|c| c.start_tick > old_start)
                        .map(|c| c.start_tick)
                        .min();
                    if let Some(ns) = next_start {
                        new_start = new_start.min(ns - clip_len).max(0);
                    }
                }

                if new_start == old_start { return; }

                let undo_before = self.nav.undo_checkpoint(
                    crate::state::undo::UndoScope::TrackClips { track_idx },
                );

                let track = self.nav.tracks.get_mut(track_idx).unwrap();
                let clip = track.clips.get_mut(clip_idx).unwrap();
                clip.start_tick = new_start;
                dbg::system(&format!("clip move: {} → {} ticks", old_start, new_start));

                self.nav.commit_undo(undo_before, "move clip");
                self.sync_clip_to_audio(track_idx, clip_idx);
                self.status_message = Some((
                    format!("clip moved to beat {}", new_start / ppq + 1),
                    std::time::Instant::now(),
                ));
            }
        }
    }

    /// Stretch/shrink right edge of clip by one beat.
    pub(crate) fn move_clip_right_edge(&mut self, clip_idx: usize, direction: i64) {
        use crate::debug_log as dbg;
        let ppq = phosphor_core::transport::Transport::PPQ;
        let beat_ticks = ppq;

        let track_idx = self.nav.track_cursor;
        if let Some(track) = self.nav.tracks.get(track_idx) {
            if let Some(clip) = track.clips.get(clip_idx) {
                let old_len = clip.length_ticks;
                let clip_start = clip.start_tick;
                let mut new_len = (old_len + direction * beat_ticks).max(ppq); // min 1 beat

                // Collision: don't extend past the start of the next clip
                let next_start = track.clips.iter()
                    .filter(|c| c.start_tick > clip_start)
                    .map(|c| c.start_tick)
                    .min();
                if let Some(ns) = next_start {
                    new_len = new_len.min(ns - clip_start).max(ppq);
                }

                if new_len == old_len { return; }
                // A linked clip's copies stretch with it, or none does.
                if self.refuse_link_room((track_idx, clip_idx), 0, new_len, "stretch") { return; }

                let undo_before = self.nav.undo_checkpoint(self.nav.clip_edit_scope(track_idx, clip_idx));

                let track = self.nav.tracks.get_mut(track_idx).unwrap();
                let clip = track.clips.get_mut(clip_idx).unwrap();

                // What the new length shows: every note split again
                // against it, or — on a looped clip — more or fewer times
                // round the loop.
                clip.set_length(new_len);
                let beats = (new_len as f64 / ppq as f64).ceil() as u16;
                clip.width = beats.max(2);

                dbg::system(&format!(
                    "clip right edge: len {} → {}, {} visible, {} hidden",
                    old_len, new_len, clip.notes.len(), clip.hidden_notes.len()
                ));

                self.commit_clip_edit(undo_before, "resize clip", (track_idx, clip_idx));
                // A looped clip's length is how often it plays its loop.
                let clip = &self.nav.tracks[track_idx].clips[clip_idx];
                let repeats = if clip.loop_ticks.is_some() {
                    format!(" \u{b7} loop {}", clip.repeats_words())
                } else {
                    String::new()
                };
                self.flash(format!("clip length: {} beats{repeats}", new_len / ppq));
            }
        }
    }

    /// Trim left edge of clip (start moves, right edge stays fixed, length changes).
    pub(crate) fn move_clip_left_edge(&mut self, clip_idx: usize, direction: i64) {
        use crate::debug_log as dbg;
        let ppq = phosphor_core::transport::Transport::PPQ;
        let beat_ticks = ppq;

        let track_idx = self.nav.track_cursor;
        if let Some(track) = self.nav.tracks.get(track_idx) {
            if let Some(clip) = track.clips.get(clip_idx) {
                // A loop repeats from the clip's start: trimming the front
                // would move what every repeat plays from.
                if clip.loop_ticks.is_some() {
                    let number = clip.number;
                    self.flash(format!("clip {number} loops \u{b7} o turns it off, then trim"));
                    return;
                }
                let old_start = clip.start_tick;
                let old_len = clip.length_ticks;
                let end_tick = old_start + old_len;
                let mut new_start = (old_start + direction * beat_ticks).max(0);

                // Don't let start pass the end (min 1 beat)
                if new_start >= end_tick - ppq { return; }

                // Collision: don't move start past the end of the previous clip
                let prev_end = track.clips.iter()
                    .filter(|c| c.start_tick < old_start)
                    .map(|c| c.start_tick + c.length_ticks)
                    .max();
                if let Some(pe) = prev_end {
                    new_start = new_start.max(pe);
                }

                if new_start == old_start { return; }

                let new_len = end_tick - new_start;
                // A linked clip's copies are trimmed with it, their music
                // moving with the edge as this one's does — or none is.
                let shift = new_start - old_start;
                if self.refuse_link_room((track_idx, clip_idx), shift, new_len, "trim") { return; }

                let undo_before = self.nav.undo_checkpoint(self.nav.clip_edit_scope(track_idx, clip_idx));
                self.nav.shift_copies(track_idx, clip_idx, shift);

                let track = self.nav.tracks.get_mut(track_idx).unwrap();
                let clip = track.clips.get_mut(clip_idx).unwrap();

                // Every note, hidden ones included, moves to ticks from the
                // new start — negative for those trimmed off the front —
                // and is split again; the ones outside are hidden whole.
                for n in clip.notes.iter_mut().chain(&mut clip.hidden_notes) {
                    n.start_tick += old_start - new_start;
                }
                clip.resplit(new_len);
                // The controllers ride ticks-from-clip-start, so a moved
                // start shifts them the opposite way; ones trimmed off the
                // front keep negative ticks and come back if the edge does.
                for e in &mut clip.controls {
                    e.tick += old_start - new_start;
                }
                // A recording keeps its place in time: what the clip plays
                // from moves with the edge.
                if let Some(audio) = clip.audio.as_mut() {
                    audio.shift_start(old_start, new_start, &self.nav.tempo);
                }
                clip.start_tick = new_start;
                clip.length_ticks = new_len;
                let beats = (new_len as f64 / ppq as f64).ceil() as u16;
                clip.width = beats.max(2);

                dbg::system(&format!(
                    "clip left edge: start {} → {}, len {}, {} visible, {} hidden",
                    old_start, new_start, new_len, clip.notes.len(), clip.hidden_notes.len()
                ));

                self.commit_clip_edit(undo_before, "trim clip", (track_idx, clip_idx));
                self.status_message = Some((
                    format!("clip start: beat {}", new_start / ppq + 1),
                    std::time::Instant::now(),
                ));
            }
        }
    }

    /// Yank (copy) a clip to the clipboard.
    pub(crate) fn yank_clip(&mut self, clip_idx: usize) {
        let track_idx = self.nav.track_cursor;
        if let Some(track) = self.nav.tracks.get(track_idx) {
            if let Some(clip) = track.clips.get(clip_idx) {
                self.yanked_clips = vec![clip.clone()];
                self.yanked_link = None;
                self.status_message = Some((
                    format!("clip {} yanked", clip_idx + 1),
                    std::time::Instant::now(),
                ));
                self.copied(Cut::Clip);
            }
        }
    }

    /// Yank a track's whole arrangement — every clip, with the bars each
    /// one sits on. `P` on another track then lays the lot down at the same
    /// bars, which is how a recorded part gets doubled by a second
    /// instrument without walking it over clip by clip.
    pub(crate) fn yank_all_clips(&mut self) {
        let track_idx = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        if track.clips.is_empty() {
            self.flash("nothing to yank \u{b7} this track has no clips");
            return;
        }
        // Plain copies: a linked copy is `Y` on one clip, never a whole
        // arrangement laid down linked by accident.
        self.yanked_clips = track.clips.iter().map(|c| crate::state::Clip { link: None, ..c.clone() }).collect();
        self.yanked_link = None;
        let count = self.yanked_clips.len();
        self.flash(format!(
            "{count} clip{} yanked \u{b7} P lays them on another track",
            if count == 1 { "" } else { "s" }
        ));
        self.copied(Cut::Never("a track's clips"));
    }

    /// Whether a track can take these clips at all, saying so if not.
    /// A clip pasted on a bus strip would draw on screen and never play,
    /// because the mixer's buses hold no clips — and the same goes for a
    /// recording on an instrument track, or notes on an audio track.
    fn track_takes_clips(&mut self, track_idx: usize, clips: &[crate::state::Clip]) -> bool {
        if self.refuse_clipless(track_idx) {
            return false;
        }
        let Some(words) = self.nav.tracks.get(track_idx).and_then(|track| wrong_kind(track, clips)) else { return true };
        self.flash(words);
        false
    }

    /// A track that holds no clips — a group, a bus — refused in words.
    /// The one gate every road that makes a clip goes through: a paste,
    /// the piano roll's first note, a recording. A clip there would draw
    /// and save and never play.
    pub(crate) fn refuse_clipless(&mut self, track_idx: usize) -> bool {
        let Some(track) = self.nav.tracks.get(track_idx) else { return true };
        let Some(words) = clipless(track) else { return false };
        self.flash(words);
        true
    }

    /// Why `clip` cannot be laid on track `track_idx` from `start_tick`, in
    /// the words a paste is refused in, or `None` when it can: the gate
    /// every copy and every move onto a track goes through, asked ahead
    /// too, while a dragged clip's outline shows where it would land.
    pub(crate) fn lay_refusal(&self, track_idx: usize, clip: &crate::state::Clip, start_tick: i64) -> Option<String> {
        let Some(track) = self.nav.tracks.get(track_idx) else { return Some("no track there".into()) };
        if let Some(words) = clipless(track).or_else(|| wrong_kind(track, std::slice::from_ref(clip))) {
            return Some(words.into());
        }
        let beat = start_tick / phosphor_core::transport::Transport::PPQ + 1;
        (!self.clip_room(track_idx, start_tick, clip.length_ticks))
            .then(|| format!("no room at beat {beat} \u{b7} clips cannot overlap"))
    }

    /// Whether `start_tick..start_tick + length_ticks` on this track is
    /// clear of clips. Moving, stretching, trimming, recording and pasting
    /// all obey the same law: the timeline never holds two clips on the
    /// same bars, because overlap double-fires every note.
    fn clip_room(&self, track_idx: usize, start_tick: i64, length_ticks: i64) -> bool {
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        let end_tick = start_tick + length_ticks;
        !track
            .clips
            .iter()
            .any(|c| start_tick < c.start_tick + c.length_ticks && c.start_tick < end_tick)
    }

    /// Put one clip on a track, on both sides of the fence, in song order —
    /// numbered by where it lands among the others. No checks and no undo
    /// step — the caller has already done both. Answers its place on the
    /// track.
    pub(crate) fn place_clip(&mut self, track_idx: usize, clip: crate::state::Clip) -> usize {
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return 0 };
        let (clip_index, start) = (track.clips.len(), clip.start_tick);
        track.clips.push(clip);
        if self.nav.order_track_clips(track_idx) {
            // The engine's copy is in the old order: built again whole.
            self.resync_track_clips_to_audio(track_idx, clip_index);
        } else if let Some(track) = self.nav.tracks.get(track_idx) {
            if let (Some(mixer_id), Some(clip)) = (track.mixer_id, track.clips.get(clip_index)) {
                self.send_built(|out| engine_build::new_clip(mixer_id, clip_index, clip, out));
            }
        }
        let clips = &self.nav.tracks[track_idx].clips;
        clips.iter().position(|c| c.start_tick == start).unwrap_or(clip_index)
    }

    /// A new empty clip on a track, the one the clip view shows, said on
    /// the bottom bar: drawing the first note on an empty track makes a clip
    /// out of nothing, and the only other sign of it is a block appearing in
    /// a pane the player is not looking at. No checks and no undo step — the
    /// caller has done both. Answers the new clip's place on the track.
    pub(crate) fn make_clip(&mut self, track_idx: usize, start_tick: i64, length_ticks: i64) -> usize {
        let clip = self.place_clip(track_idx, empty_clip(start_tick, length_ticks));
        self.nav.clip_view_target = Some((track_idx, clip));
        crate::debug_log::system(&format!("created clip: {length_ticks} ticks (TUI + audio)"));
        let map = &self.nav.tempo;
        let bars = phosphor_app::timeline::bars_spanned(map, start_tick, length_ticks);
        let words = format!(
            "clip {} created \u{00B7} {bars} bar{} from bar {}",
            clip + 1,
            if bars == 1 { "" } else { "s" },
            map.bar_at(start_tick) + 1,
        );
        self.flash(words);
        clip
    }

    /// A double click on an empty stretch of a track's lane: a new clip
    /// from the bar clicked, four bars as the piano roll's first note makes,
    /// fewer where the next clip comes sooner, and it opens in the piano
    /// roll. One undo step. Refused in the words a paste would get on a
    /// track that holds no notes, and asked about on a frozen one.
    pub(crate) fn make_clip_on_lane(&mut self, track_idx: usize, tick: i64) {
        const BARS: i64 = 4;
        if self.ask_unfreeze_to_edit(track_idx) {
            return;
        }
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let map = &self.nav.tempo;
        let bars = phosphor_app::timeline::free_bars(&track.clips, tick, BARS, map);
        let start = map.bar_start(map.bar_at(tick));
        let length = map.bar_start(map.bar_at(tick) + bars) - start;
        if !self.track_takes_clips(track_idx, &[empty_clip(start, length)]) {
            return;
        }
        if bars == 0 {
            return self.flash("no whole bar free here \u{00b7} move or shorten a clip");
        }
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx });
        let clip = self.make_clip(track_idx, start, length);
        self.nav.commit_undo(before, "new clip");
        self.nav.track_element = crate::state::TrackElement::Clip(clip);
        self.nav.open_clip_view(track_idx, clip);
    }

    /// Paste the yanked clip at a specific start tick on the current track.
    /// Returns whether it landed, so a caller does not announce a paste
    /// that was refused.
    fn paste_clip_at(&mut self, start_tick: i64) -> bool {
        let Some(yanked) = self.yanked_clips.first().cloned() else {
            self.flash("no clip to paste");
            return false;
        };
        // After `Y`, the group's music as it is now: it may have been
        // edited, or stretched, since the yank.
        let (clip, link) = self.link_landing(yanked);
        self.lay_clip_at(clip, link, start_tick)
    }

    /// A copy of a clip dropped on the current track at `start_tick` — a
    /// paste, or the mouse's copy-drag — refused in a paste's words where
    /// a paste would be, and one undo step. Returns whether it landed.
    pub(crate) fn lay_clip_at(
        &mut self,
        mut clip: crate::state::Clip,
        link: Option<crate::state::LinkPaste>,
        start_tick: i64,
    ) -> bool {
        use crate::debug_log as dbg;

        let track_idx = self.nav.track_cursor;
        if let Some(words) = self.lay_refusal(track_idx, &clip, start_tick) {
            self.flash(words);
            return false;
        }

        clip.start_tick = start_tick;
        let new_idx = if let Some(link) = link {
            self.place_linked(track_idx, clip, link)
        } else {
            let undo_before = self.nav.undo_checkpoint(
                crate::state::undo::UndoScope::TrackClips { track_idx },
            );
            let new_idx = self.place_clip(track_idx, clip);
            self.nav.commit_undo(undo_before, "paste clip");
            new_idx
        };
        dbg::system(&format!("pasted clip to track {} at tick {}", track_idx, start_tick));

        // Select the newly pasted clip
        self.nav.track_element = crate::state::TrackElement::Clip(new_idx);
        self.nav.open_clip_view(track_idx, new_idx);
        true
    }

    /// A clip carried to another track — the mouse's drag from one lane to
    /// another: laid on track `to` from `start_tick`, refused where a paste
    /// would be and in a paste's words, and taken off its own track. One
    /// undo step puts both tracks back. A linked clip keeps its link: its
    /// copies are the same music wherever they sit. The engine hears both
    /// halves at once, so the clip plays on its new track straight away and
    /// a note it was sounding on the old one ends there. The clip is
    /// selected where it landed. Returns whether it moved.
    pub(crate) fn move_clip_to_track(&mut self, (track_idx, clip_idx): (usize, usize), to: usize, start_tick: i64) -> bool {
        use crate::state::undo::{StateSlice, UndoScope};
        let Some(mut clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).cloned() else {
            return false;
        };
        if let Some(words) = self.lay_refusal(to, &clip, start_tick) {
            self.flash(words);
            return false;
        }
        let scopes = [track_idx, to].map(|track_idx| UndoScope::TrackClips { track_idx });
        let before = scopes.map(|scope| self.nav.undo_checkpoint(scope));
        self.take_clip_off(track_idx, clip_idx);
        clip.start_tick = start_tick;
        let landed = self.place_clip(to, clip);
        let after = scopes.map(|scope| self.nav.undo_checkpoint(scope));
        self.nav.push_undo_step(StateSlice::Group(before.into()), StateSlice::Group(after.into()), "move clip to track");
        self.select_track(to);
        self.nav.track_element = crate::state::TrackElement::Clip(landed);
        self.nav.open_clip_view(to, landed);
        self.nav.keep_cursor_in_view();
        true
    }

    /// Take a clip off its track, on both sides of the fence — the audio
    /// thread ends any note it was sounding. No undo step: the caller makes
    /// one. Answers the clip, if there was one.
    pub(crate) fn take_clip_off(&mut self, track_idx: usize, clip_idx: usize) -> Option<crate::state::Clip> {
        let track = self.nav.tracks.get_mut(track_idx).filter(|t| clip_idx < t.clips.len())?;
        if let Some(mixer_id) = track.mixer_id {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveClip { track_id: mixer_id, clip_index: clip_idx });
        }
        Some(track.clips.remove(clip_idx))
    }

    /// Paste yanked clip right after the given clip on the same track.
    pub(crate) fn paste_clip_after(&mut self, clip_idx: usize) -> bool {
        let track_idx = self.nav.track_cursor;
        let after_tick = self.nav.tracks.get(track_idx)
            .and_then(|t| t.clips.get(clip_idx))
            .map(|c| c.start_tick + c.length_ticks)
            .unwrap_or(0);

        let landed = self.paste_clip_at(after_tick);
        // A linked copy has said where it is linked to.
        if landed && self.yanked_link.is_none() {
            self.flash(format!(
                "clip pasted at beat {}",
                after_tick / phosphor_core::transport::Transport::PPQ + 1
            ));
        }
        landed
    }

    /// Lay the yanked clips onto the current track, each on the bars it was
    /// yanked from. One clip is the cross-track paste; a whole arrangement
    /// — `y` on the track label — is the layering gesture: record a part,
    /// yank the lot, put it under a different instrument in two keys.
    ///
    /// All or nothing: if any clip has no room, nothing lands and the
    /// refusal says which beat is blocked. Half an arrangement is not an
    /// arrangement.
    pub(crate) fn paste_clip_to_track(&mut self) {
        if self.yanked_clips.len() <= 1 {
            let Some(start_tick) = self.yanked_clips.first().map(|c| c.start_tick) else {
                self.flash("no clip to paste");
                return;
            };
            if self.paste_clip_at(start_tick) && self.yanked_link.is_none() {
                self.flash("clip pasted to track");
            }
            return;
        }

        let track_idx = self.nav.track_cursor;
        let clips = self.yanked_clips.clone();
        if !self.track_takes_clips(track_idx, &clips) {
            return;
        }
        for clip in &clips {
            if !self.clip_room(track_idx, clip.start_tick, clip.length_ticks) {
                let ppq = phosphor_core::transport::Transport::PPQ;
                self.flash(format!(
                    "no room at beat {} \u{b7} clips cannot overlap",
                    clip.start_tick / ppq + 1
                ));
                return;
            }
        }

        let undo_before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackClips { track_idx },
        );
        let count = clips.len();
        for clip in clips {
            self.place_clip(track_idx, clip);
        }
        self.nav.commit_undo(undo_before, "paste clips");
        self.nav.track_element = crate::state::TrackElement::Clip(0);
        self.nav.open_clip_view(track_idx, 0);
        self.flash(format!("{count} clips laid on their bars"));
    }

    /// Duplicate clip immediately after itself.
    pub(crate) fn duplicate_clip(&mut self, clip_idx: usize) {
        // Yank then paste after
        self.yank_clip(clip_idx);
        if self.paste_clip_after(clip_idx) {
            self.flash("clip duplicated");
        }
    }

    /// A recorded pass from the audio thread, landed on its track, and the
    /// engine's copy of the track rebuilt when the landing absorbed clips
    /// (the engine still holds them) or put the list in song order.
    pub(crate) fn receive_take(&mut self, snap: phosphor_core::clip::ClipSnapshot, is_recording: bool) {
        let Some((mid, absorbed)) = self.nav.receive_clip_snapshot(snap, is_recording) else { return };
        if let Some(track_idx) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(mid)) {
            let ui_len = self.nav.tracks[track_idx].clips.len();
            self.resync_track_clips_to_audio(track_idx, ui_len + absorbed);
        }
    }

    /// Make the audio thread's clip list for one track identical to the UI's.
    ///
    /// `audio_clip_count` is how many clips the audio side currently holds
    /// for this track — the caller knows, because it is the one that just
    /// diverged from it: an absorbed recording left the audio side with the
    /// UI's count plus the absorbed ones, an undo left it with the count the
    /// UI had before the slice was applied. Everything is removed from the
    /// top down and the UI's list recreated, which is the one order that
    /// cannot leave a stale clip playing under a renumbered index.
    pub(crate) fn resync_track_clips_to_audio(&self, track_idx: usize, audio_clip_count: usize) {
        use crate::debug_log as dbg;
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let Some(mixer_id) = track.mixer_id else { return };
        self.send_built(|out| {
            out.extend(
                (0..audio_clip_count)
                    .rev()
                    .map(|clip_index| MixerCommand::RemoveClip { track_id: mixer_id, clip_index }),
            );
            engine_build::clips(mixer_id, &track.clips, out);
        });
        dbg::system(&format!(
            "clip resync: track={} removed {} rebuilt {}",
            mixer_id, audio_clip_count, track.clips.len()
        ));
    }

    /// Sync a clip's data to the audio thread after editing (move, stretch, etc).
    pub(crate) fn sync_clip_to_audio(&self, track_idx: usize, clip_idx: usize) {
        use crate::debug_log as dbg;
        if let Some(track) = self.nav.tracks.get(track_idx) {
            if let (Some(mixer_id), Some(clip)) = (track.mixer_id, track.clips.get(clip_idx)) {
                // Update position and length
                let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::UpdateClipPosition {
                    track_id: mixer_id,
                    clip_index: clip_idx,
                    start_tick: clip.start_tick,
                    length_ticks: clip.length_ticks,
                });
                // Update events
                let events = clip.events_for_audio();
                let event_count = events.len();
                let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::UpdateClip {
                    track_id: mixer_id,
                    clip_index: clip_idx,
                    events,
                });
                // ...and the recording, whose trim follows the left edge.
                self.send_built(|out| engine_build::clip_audio(mixer_id, clip_idx, clip, out));
                dbg::system(&format!(
                    "sync clip audio: track={} clip={} start={} len={} events={}",
                    mixer_id, clip_idx, clip.start_tick, clip.length_ticks, event_count
                ));
            }
        }
    }

    /// Run dedup on TUI clips and sync removals + updates to the audio thread.
    pub(crate) fn sync_dedup_to_audio(&mut self) {
        use crate::debug_log as dbg;
        let removed = self.nav.dedup_clips();

        // Send RemoveClip for each absorbed phantom (process in reverse index order
        // so indices stay valid)
        for &(mixer_id, clip_index) in removed.iter().rev() {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveClip {
                track_id: mixer_id,
                clip_index,
            });
            dbg::system(&format!("dedup audio: removed clip {} on mixer {}", clip_index, mixer_id));
        }

        // After removals, resync all remaining clips on affected tracks
        // (positions and events may have changed from absorption)
        let affected_mixers: Vec<usize> = removed.iter().map(|&(mid, _)| mid).collect();
        for track in &self.nav.tracks {
            if let Some(mid) = track.mixer_id {
                if !affected_mixers.contains(&mid) { continue; }
                for (ci, clip) in track.clips.iter().enumerate() {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::UpdateClipPosition {
                        track_id: mid,
                        clip_index: ci,
                        start_tick: clip.start_tick,
                        length_ticks: clip.length_ticks,
                    });
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::UpdateClip {
                        track_id: mid,
                        clip_index: ci,
                        events: clip.events_for_audio(),
                    });
                    self.send_built(|out| engine_build::clip_audio(mid, ci, clip, out));
                }
                dbg::system(&format!("dedup audio: resynced {} clips on mixer {}", track.clips.len(), mid));
            }
        }
    }
}

/// Why a track holds no clips — a group, a bus — or `None` when it does.
fn clipless(track: &crate::state::TrackState) -> Option<&'static str> {
    if track.is_live() {
        None
    } else if track.is_group() {
        Some("a group holds no clips \u{00b7} its tracks play the music")
    } else {
        Some("clips live on instrument and audio tracks")
    }
}

/// Why these clips are the wrong kind for the track — a recording on an
/// instrument track, notes on an audio one — or `None` when they are not.
fn wrong_kind(track: &crate::state::TrackState, clips: &[crate::state::Clip]) -> Option<&'static str> {
    let audio_track = track.is_audio();
    clips.iter().any(|c| c.audio.is_some() != audio_track).then_some(if audio_track {
        "notes go on instrument tracks \u{b7} this one plays recordings"
    } else {
        "recordings go on audio tracks \u{b7} Space A makes one"
    })
}

/// A MIDI clip with nothing in it yet, `length_ticks` long from
/// `start_tick`: what a note drawn on an empty track and a double click on
/// an empty lane both start from.
fn empty_clip(start_tick: i64, length_ticks: i64) -> crate::state::Clip {
    let beats = (length_ticks as f64 / phosphor_core::transport::Transport::PPQ as f64).ceil() as u16;
    crate::state::Clip {
        number: 0,
        width: beats.max(2),
        has_content: true,
        start_tick,
        length_ticks,
        notes: Vec::new(),
        hidden_notes: Vec::new(),
        controls: Vec::new(),
        audio: None,
        loop_ticks: None,
        link: None,
    }
}
