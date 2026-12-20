//! App methods: linked clips — `Y` on a held clip yanks a linked copy, `D`
//! lays one straight after it, `c` makes a copy a clip of its own — and the
//! glue an edit to a linked clip goes through on its way to the engine.
//! The links themselves are `phosphor_app::state::clip_link`'s.

use super::*;
use crate::state::undo::StateSlice;
use crate::state::{LinkCensus, LinkedYank};

impl App {
    /// `Y`: yank the held clip so that `p` or `P` lays down a copy linked
    /// to it. Returns whether it did.
    pub(crate) fn yank_linked_clip(&mut self, clip_idx: usize) -> bool {
        let track_idx = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        let (Some(clip), Some(track_id)) = (track.clips.get(clip_idx), track.mixer_id) else { return false };
        if clip.audio.is_some() {
            self.flash("audio clips can't link yet \u{b7} y copies it");
            return false;
        }
        let link = LinkCensus::of(&self.nav.tracks).live(clip);
        self.yanked_link = Some(LinkedYank { link, track_id, start_tick: clip.start_tick });
        self.yanked_clips = vec![clip.clone()];
        let number = clip.number;
        self.flash(format!("linked copy of clip {number} \u{b7} p or P lays it down"));
        true
    }

    /// `D`: a linked copy of the held clip, straight after it — `d`'s
    /// linked twin.
    pub(crate) fn duplicate_linked_clip(&mut self, clip_idx: usize) {
        if self.yank_linked_clip(clip_idx) {
            self.paste_clip_after(clip_idx);
        }
    }

    /// `c`: the held clip leaves its group, keeping the music it has. A
    /// group left with one clip is a clip of its own without being told.
    pub(crate) fn unlink_clip(&mut self, clip_idx: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)) else { return };
        let number = clip.number;
        if LinkCensus::of(&self.nav.tracks).live(clip).is_none() {
            self.flash(format!("clip {number} isn't linked \u{b7} Y yanks a linked copy"));
            return;
        }
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx });
        self.nav.tracks[track_idx].clips[clip_idx].link = None;
        self.nav.commit_undo(before, "unlink clip");
        self.flash(format!("clip {number} is its own now \u{b7} its edits stay here"));
    }

    /// The clip a paste lays down: a plain copy of the yanked one, or —
    /// after `Y` — one with its group's music and id as they are now, and
    /// where they came from. A linked yank whose clip and group have both
    /// gone since is a plain yank from then on, and says so as one.
    pub(crate) fn link_landing(&mut self, mut clip: crate::state::Clip) -> (crate::state::Clip, Option<crate::state::LinkPaste>) {
        clip.link = None;
        let link = self.yanked_link.and_then(|yank| self.nav.link_paste(&yank));
        if link.is_none() {
            self.yanked_link = None;
        }
        if let Some(paste) = link {
            let (t, c) = paste.source;
            clip.take_content(&self.nav.tracks[t].clips[c]);
            clip.link = Some(paste.id);
        }
        (clip, link)
    }

    /// Lay `clip` down on `track_idx` as [`Self::link_landing`] resolved
    /// it, in one undo step — the song's, when the clip it was yanked from
    /// joins its group from another track. Says where it is linked to.
    pub(crate) fn place_linked(&mut self, track_idx: usize, clip: crate::state::Clip, link: crate::state::LinkPaste) -> usize {
        let (t, c) = link.source;
        let scope = if link.fresh && t != track_idx {
            crate::state::undo::UndoScope::Song
        } else {
            crate::state::undo::UndoScope::TrackClips { track_idx }
        };
        let before = self.nav.undo_checkpoint(scope);
        if link.fresh {
            self.nav.tracks[t].clips[c].link = Some(link.id);
        }
        // The source keeps its start, not always its place: the new clip
        // may land before it on the same track.
        let source_start = self.nav.tracks[t].clips[c].start_tick;
        let new_idx = self.place_clip(track_idx, clip);
        self.nav.commit_undo(before, "paste linked clip");
        let c = self.nav.tracks[t].clips.iter().position(|x| x.start_tick == source_start).unwrap_or(c);
        let size = self.nav.link_copies(track_idx, new_idx).len() + 1;
        let number = self.nav.tracks[track_idx].clips[new_idx].number;
        // On the same track the clip it is linked to; on another, that
        // track — a clip number alone would name a clip on this one.
        let all = if size == 2 { "both".to_string() } else { format!("all {size}") };
        let words = |to: &str| format!("clip {number} linked to {to} \u{b7} edits show in {all}");
        let words = if t == track_idx {
            words(&format!("clip {}", self.nav.tracks[t].clips[c].number))
        } else {
            phosphor_app::state::clip_link::fit_name(&self.nav.tracks[t].name, words)
        };
        self.flash(words);
        new_idx
    }

    /// Whether an edit moving this clip's start by `shift` and making it
    /// `length` long can be made to every copy of it, saying why not —
    /// `verb` is what was refused — when it cannot.
    pub(crate) fn refuse_link_room(&mut self, (track_idx, clip_idx): (usize, usize), shift: i64, length: i64, verb: &str) -> bool {
        match self.nav.link_room(track_idx, clip_idx, shift, length) {
            Ok(()) => false,
            Err(block) => {
                self.flash(block.words(verb));
                true
            }
        }
    }

    /// Commit an edit to one clip's music: its copies take it, the undo
    /// step covers them all, and the engine hears every one.
    pub(crate) fn commit_clip_edit(&mut self, before: StateSlice, label: &'static str, (track_idx, clip_idx): (usize, usize)) {
        let copies = self.nav.spread_link(track_idx, clip_idx);
        self.nav.commit_undo(before, label);
        self.sync_clip_to_audio(track_idx, clip_idx);
        for (t, c) in copies {
            self.sync_clip_to_audio(t, c);
        }
    }

    /// After a take landed on the track with mixer id `track_id`: the
    /// engine hears it in the linked copies it spread to. The take is the
    /// track's newest clip.
    pub(crate) fn sync_take_copies(&mut self, track_id: usize) {
        let Some(t) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(track_id)) else { return };
        let Some(c) = self.nav.tracks[t].clips.len().checked_sub(1) else { return };
        for (t, c) in self.nav.link_copies(t, c) {
            self.sync_clip_to_audio(t, c);
        }
    }

    /// A key that edits, in the piano roll of a clip with a copy on a
    /// frozen track: refused, naming the track. The clip view's other tabs
    /// are the track's own, and go on as ever.
    pub(crate) fn refuse_frozen_copy(&mut self) -> bool {
        let cv = &self.nav.clip_view;
        if cv.focus != ClipViewFocus::PianoRoll || cv.clip_tab != ClipTab::PianoRoll {
            return false;
        }
        let Some((t, c)) = self.nav.clip_view_target else { return false };
        let Some(name) = self.nav.frozen_copy(t, c) else { return false };
        let words = phosphor_app::freeze::frozen_words(name);
        self.flash(words);
        true
    }
}
