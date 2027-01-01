//! App methods: clips on the screen's side and the engine's — made, put
//! on a track, taken off, and the engine's copy kept the same as the
//! screen's. Moving them is `clip_ride` and `clip_place`; copying them is
//! `clip_clipboard`.

use super::*;
use crate::state::clip_place::{clipless, wrong_kind};
use crate::state::TrackElement;
use crate::ui::hit::Edge;

impl App {
    /// h/l on a held clip: it, and the clips held with it, a grid step
    /// along the lanes — see `clip_ride`.
    pub(crate) fn move_clip(&mut self, clip_idx: usize, direction: i64) {
        self.cursor_on_clip(clip_idx);
        self.ride_clips(direction, 0);
    }

    /// Shift+H/L on a held clip: its end a grid step.
    pub(crate) fn move_clip_right_edge(&mut self, clip_idx: usize, direction: i64) {
        self.cursor_on_clip(clip_idx);
        self.ride_edge(Edge::Right, direction);
    }

    /// Ctrl+H/L on a held clip: its start a grid step, the music keeping
    /// its place in time.
    pub(crate) fn move_clip_left_edge(&mut self, clip_idx: usize, direction: i64) {
        self.cursor_on_clip(clip_idx);
        self.ride_edge(Edge::Left, direction);
    }

    /// The tracks pane's cursor on clip `clip_idx` of the track it is on.
    fn cursor_on_clip(&mut self, clip_idx: usize) {
        self.nav.track_selected = true;
        self.nav.track_element = TrackElement::Clip(clip_idx);
    }

    /// Whether a track can take these clips at all, saying so if not.
    /// A clip pasted on a bus strip would draw on screen and never play,
    /// because the mixer's buses hold no clips — and the same goes for a
    /// recording on an instrument track, or notes on an audio track.
    fn track_takes_clips(&mut self, track_idx: usize, clips: &[crate::state::Clip]) -> bool {
        if self.refuse_clipless(track_idx) {
            return false;
        }
        let Some(words) = self.nav.tracks.get(track_idx).and_then(|track| wrong_kind(track, clips.iter())) else {
            return true;
        };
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
                self.send_built(|out| engine_build::new_clip(mixer_id, clip_index, clip, &self.nav.tempo, out));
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

    /// A recorded pass from the audio thread, landed on its track, and the
    /// engine's copy of the track rebuilt when the landing absorbed clips
    /// (the engine still holds them) or put the list in song order.
    pub(crate) fn receive_take(&mut self, snap: phosphor_core::clip::ClipSnapshot, is_recording: bool) {
        // The engine holds the clips the screen had before the take, and
        // the take itself — raw, as recorded — only when it is playing it
        // early. Every landing rebuilds the engine's copy of the track, so
        // the committed take replaces the raw one (or arrives, when it was
        // not played), counted exactly so the resync never takes away a
        // later pass the engine is still playing early.
        let (mid, played) = (snap.track_id, usize::from(snap.played));
        let accepted = self.nav.accepts_take(is_recording);
        // What the engine holds of the track: the screen's clips before
        // the take, whatever the landing makes of them — one clip in place
        // of those it absorbed, or nothing when a punch kept none of it.
        let held = self.nav.tracks.iter().find(|t| t.mixer_id == Some(mid)).map_or(0, |t| t.clips.len());
        self.nav.receive_clip_snapshot(snap, is_recording);
        let Some(track_idx) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(mid)) else { return };
        let ui_len = self.nav.tracks[track_idx].clips.len();
        if accepted {
            self.resync_track_clips_to_audio(track_idx, held + played);
        } else if played == 1 {
            // A stale take the engine was playing early goes from it too.
            self.resync_track_clips_to_audio(track_idx, ui_len + 1);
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
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        self.resync_clips_as(track_idx, audio_clip_count, &track.clips);
    }

    /// Where each of a track's clips is, to tell later whether an edit
    /// moved any — see [`App::tell_clips`].
    pub(crate) fn clip_spans(&self, track_idx: usize) -> Vec<(i64, i64)> {
        self.nav.tracks.get(track_idx).map_or_else(Vec::new, |t| t.clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect())
    }

    /// The engine told track `track_idx`'s clips after an edit that may
    /// have cut or joined them — a comp swiped, a take landed — the clips
    /// having been at `before`: in place, clip by clip, when every clip is
    /// where it was (a take stacked, a take picked); the whole list again
    /// when any moved, so no block hears two clips over the same stretch.
    pub(crate) fn tell_clips(&self, track_idx: usize, before: &[(i64, i64)]) {
        if self.clip_spans(track_idx) != before {
            return self.resync_track_clips_to_audio(track_idx, before.len());
        }
        for clip_idx in 0..before.len() {
            self.sync_clip_to_audio(track_idx, clip_idx);
        }
    }

    /// The engine's copy of track `track_idx` made `clips` — the track's
    /// own, or what a take heard alone plays in their place (see
    /// `takes`) — removing the `audio_clip_count` it holds first.
    pub(crate) fn resync_clips_as(&self, track_idx: usize, audio_clip_count: usize, clips: &[phosphor_app::state::Clip]) {
        use crate::debug_log as dbg;
        let Some(mixer_id) = self.nav.tracks.get(track_idx).and_then(|t| t.mixer_id) else { return };
        self.send_built(|out| {
            out.extend(
                (0..audio_clip_count)
                    .rev()
                    .map(|clip_index| MixerCommand::RemoveClip { track_id: mixer_id, clip_index }),
            );
            engine_build::clips(mixer_id, clips, &self.nav.tempo, out);
            // The clips made afresh know no runs: told the ones they are
            // in, as the run table last sent already says.
            engine_build::clip_runs(mixer_id, clips, &self.nav.tempo, out);
        });
        dbg::system(&format!(
            "clip resync: track={} removed {} rebuilt {}",
            mixer_id, audio_clip_count, clips.len()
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
                let events = clip.events_for_audio(&self.nav.tempo);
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
                        events: clip.events_for_audio(&self.nav.tempo),
                    });
                    self.send_built(|out| engine_build::clip_audio(mid, ci, clip, out));
                }
                dbg::system(&format!("dedup audio: resynced {} clips on mixer {}", track.clips.len(), mid));
            }
        }
    }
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
        groove: None,
        pattern: None,
    }
}
