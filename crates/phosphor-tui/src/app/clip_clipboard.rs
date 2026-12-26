//! App methods: clips copied and laid down again — `y`, `p`, `P`, `d`,
//! and the deletes of several at once.
//!
//! What a paste lays down lands by the one road every clip lands by
//! (`clip_place`): what it covers is cut away, a linked copy in the way
//! refuses, one undo step. Several clips yanked from several tracks keep
//! their places against each other and the rows between their tracks, and
//! land so: the top one's track is the one pasted to.

use super::*;
use crate::state::clip_place::Landing;
use crate::state::TrackElement;

impl App {
    /// `y` on a clip: it — or, with several selected, all of them — to the
    /// clipboard.
    pub(crate) fn yank_clip(&mut self, clip_idx: usize) {
        let set = self.nav.selected_clips();
        if set.len() > 1 {
            let count = self.yank_set(&set);
            self.flash(format!("{count} clips yanked \u{b7} p lays them after"));
            self.copied(Cut::Clip);
            return;
        }
        let track_idx = self.nav.track_cursor;
        let Some(clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).cloned() else { return };
        self.yanked_clips = vec![clip];
        self.yanked_rows.clear();
        self.yanked_link = None;
        self.flash(format!("clip {} yanked", clip_idx + 1));
        self.copied(Cut::Clip);
    }

    /// The clips at `set` to the clipboard as plain copies, each with its
    /// row below the top one's. Answers how many.
    fn yank_set(&mut self, set: &[(usize, usize)]) -> usize {
        let lanes = self.shown_lanes();
        let row = |t: usize| lane_row(&lanes, t).unwrap_or(0);
        let top = set.iter().map(|&(t, _)| row(t)).min().unwrap_or(0);
        let clips = set.iter().filter_map(|&(t, c)| Some((row(t) - top, self.nav.tracks.get(t)?.clips.get(c)?)));
        // Plain copies: a linked copy is `Y` on one clip.
        (self.yanked_rows, self.yanked_clips) = clips.map(|(r, c)| (r, crate::state::Clip { link: None, ..c.clone() })).unzip();
        self.yanked_link = None;
        self.yanked_clips.len()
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
        self.yanked_rows.clear();
        self.yanked_link = None;
        let count = self.yanked_clips.len();
        self.flash(format!(
            "{count} clip{} yanked \u{b7} P lays them on another track",
            if count == 1 { "" } else { "s" }
        ));
        self.copied(Cut::Never("a track's clips"));
    }

    /// The rows of the tracks pane, folded groups' tracks left out: what
    /// several clips' rows are counted along.
    pub(crate) fn shown_lanes(&self) -> Vec<usize> {
        (0..self.nav.tracks.len()).filter(|&i| !self.nav.is_folded_away(i)).collect()
    }
}

/// Which of `lanes` — rows as `App::shown_lanes` counts them — track
/// `track` is.
pub(crate) fn lane_row(lanes: &[usize], track: usize) -> Option<usize> {
    lanes.iter().position(|&l| l == track)
}

impl App {

    /// Lay the clipboard down from track `top`: its earliest clip at `at`
    /// and the rest at their places from it — or, `at` being `None`, each
    /// on the bars it was yanked from. A clip yanked with `Y` lands linked.
    /// The clips laid are selected. Answers where they landed and what
    /// they cut, having said why when they did not.
    fn lay_yank(&mut self, top: usize, at: Option<i64>) -> Option<super::clip_place::Landed> {
        if self.yanked_clips.is_empty() {
            self.flash("no clip to paste");
            return None;
        }
        let lanes = self.shown_lanes();
        let earliest = self.yanked_clips.iter().map(|c| c.start_tick).min().unwrap_or(0);
        let mut landings = Vec::with_capacity(self.yanked_clips.len());
        for (i, clip) in self.yanked_clips.iter().enumerate() {
            let row = self.yanked_rows.get(i).copied().unwrap_or(0) as i64;
            let Some(track) = self.ride_track(&lanes, top, row) else {
                self.flash("no track there \u{b7} the clips stay");
                return None;
            };
            let start = at.map_or(clip.start_tick, |at| at + clip.start_tick - earliest);
            landings.push(Landing { track, clip: crate::state::Clip { start_tick: start, ..clip.clone() } });
        }
        // After `Y`, the group's music as it is now: it may have been
        // edited, or stretched, since the yank.
        let mut link = None;
        if let [landing] = landings.as_mut_slice() {
            let (clip, paste) = self.link_landing(landing.clip.clone());
            landing.clip = clip;
            link = paste;
        }
        let source_start = link.map(|l: crate::state::LinkPaste| self.nav.tracks[l.source.0].clips[l.source.1].start_tick);
        let label = if link.is_some() { "paste linked clip" } else { "paste clip" };
        match self.land_clips(&[], landings, link, label) {
            Ok(landed) => {
                self.select_landed(&landed.at);
                if let (Some(link), Some(start)) = (link, source_start) {
                    self.say_linked(landed.at[0], link, start);
                }
                Some(landed)
            }
            Err(why) => {
                if let Some(why) = why {
                    self.flash(why);
                }
                None
            }
        }
    }

    /// `p` on a clip: the clipboard laid straight after it. Answers whether
    /// it landed.
    pub(crate) fn paste_clip_after(&mut self, clip_idx: usize) -> bool {
        let track_idx = self.nav.track_cursor;
        let Some(after) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).map(|c| c.end_tick()) else {
            return false;
        };
        self.paste_at(track_idx, after)
    }

    /// `p` on a track's name: the clipboard laid at the playhead, on the
    /// grid — the one way to paste onto a stretch with no clip before it.
    /// With snap off, exactly at the playhead.
    pub(crate) fn paste_at_playhead(&mut self) {
        let playhead = self.engine.transport.position_ticks();
        let snapped = phosphor_app::state::razor::snap(self.clip_grid(), &self.nav.tempo, playhead);
        let at = if self.nav.clip_snap { snapped } else { playhead };
        self.paste_at(self.nav.track_cursor, at);
    }

    /// The clipboard laid from track `top` at `at`, said in words: `p` on
    /// a name, at the playhead, and the right-click menu's paste here.
    pub(crate) fn paste_at(&mut self, top: usize, at: i64) -> bool {
        let linked = self.yanked_link.is_some();
        let Some(landed) = self.lay_yank(top, Some(at)) else { return false };
        // A linked copy has said where it is linked to.
        if !linked {
            let words = self.landed_words("pasted at", landed.at.len(), landed.at[0], &landed.cover.done_words(), false);
            self.flash(words);
        }
        true
    }

    /// `P`: the clipboard laid on the track under the cursor, each clip on
    /// the bars it was yanked from — one clip, or a whole arrangement
    /// yanked from a track's name: record a part, yank the lot, put it
    /// under a different instrument in two keys. All or nothing: a linked
    /// copy in the way of any refuses them all.
    pub(crate) fn paste_clip_to_track(&mut self) {
        let linked = self.yanked_link.is_some();
        let Some(landed) = self.lay_yank(self.nav.track_cursor, None) else { return };
        if !linked {
            let cover = landed.cover.done_words();
            let count = landed.at.len();
            self.flash(if count == 1 {
                format!("clip pasted to track{cover}")
            } else {
                format!("{count} clips laid on their bars{cover}")
            });
        }
    }

    /// `d`: the clip copied straight after itself — or, with several
    /// selected, all of them after the last one's end, rows kept. The copy
    /// is selected, so `d` again makes a run.
    pub(crate) fn duplicate_clip(&mut self, clip_idx: usize) {
        let set = self.nav.selected_clips();
        if set.len() > 1 {
            let count = self.yank_set(&set);
            let lanes = self.shown_lanes();
            let top = set.iter().map(|&(t, _)| t).min_by_key(|&t| lane_row(&lanes, t)).unwrap_or(0);
            let end = set.iter().filter_map(|&(t, c)| self.nav.tracks.get(t)?.clips.get(c)).map(|c| c.end_tick()).max();
            let Some(end) = end else { return };
            if let Some(landed) = self.lay_yank(top, Some(end)) {
                self.flash(format!("{count} clips duplicated{}", landed.cover.done_words()));
            }
            self.copied(Cut::Clip);
            return;
        }
        self.yank_clip(clip_idx);
        let Some(after) = self.nav.tracks.get(self.nav.track_cursor).and_then(|t| t.clips.get(clip_idx)).map(|c| c.end_tick())
        else {
            return;
        };
        if let Some(landed) = self.lay_yank(self.nav.track_cursor, Some(after)) {
            self.flash(format!("clip duplicated{}", landed.cover.done_words()));
        }
    }

    /// Several clips selected, deleted at once after Space+D's question —
    /// one undo step. The cursor goes to the clip after the last one gone
    /// on its track, else the track's name.
    pub(crate) fn delete_selected_clips(&mut self) {
        let set = self.nav.selected_clips();
        if set.is_empty() {
            return;
        }
        let mut tracks: Vec<usize> = set.iter().map(|&(t, _)| t).collect();
        tracks.dedup();
        let track = self.nav.track_cursor;
        let after = set.iter().filter(|&&(t, _)| t == track).filter_map(|&(t, c)| self.nav.tracks[t].clips.get(c)).map(|c| c.end_tick()).max();
        let label = if set.len() == 1 { "delete clip" } else { "delete clips" };
        self.edit_clips(&tracks, label, |nav| nav.land(&set, Vec::new()));
        self.nav.clip_marks.clear();
        // A pass recorded on these tracks and not yet landed would bring
        // a deleted clip back with it: such snapshots are let go here, the
        // others landed as they would have been.
        let gone: Vec<usize> = tracks.iter().filter_map(|&t| self.nav.tracks.get(t)?.mixer_id).collect();
        let mut keep = Vec::new();
        while let Ok(snap) = self.clip_rx.try_recv() {
            if gone.contains(&snap.track_id) {
                crate::debug_log::system(&format!("discarded snapshot for track {} after clip delete", snap.track_id));
            } else {
                keep.push(snap);
            }
        }
        let is_recording = self.engine.transport.is_recording();
        for snap in keep {
            self.receive_take(snap, is_recording);
        }
        // The cursor goes on to the clip after the last one gone on its
        // track, else the one before, else the track's name.
        let clips = &self.nav.tracks[track].clips;
        let next = after.and_then(|end| clips.iter().position(|c| c.start_tick >= end)).or_else(|| clips.len().checked_sub(1));
        match next {
            Some(c) => {
                self.nav.track_element = TrackElement::Clip(c);
                self.nav.open_clip_view(track, c);
            }
            None => {
                self.nav.track_element = TrackElement::Label;
                self.nav.clip_view_visible = false;
                self.nav.clip_view_target = None;
            }
        }
        self.flash(if set.len() == 1 {
            "clip deleted (u to undo)".to_string()
        } else {
            format!("{} clips deleted (u to undo)", set.len())
        });
    }

    /// The question Space+D asks with several clips selected.
    pub(crate) fn ask_delete_selected(&mut self) -> bool {
        let count = self.nav.selected_clips().len();
        if count < 2 {
            return false;
        }
        let tracks: Vec<usize> = self.nav.selected_clips().iter().map(|&(t, _)| t).collect();
        if tracks.iter().any(|&t| self.ask_unfreeze_to_edit(t)) {
            return true;
        }
        self.nav.confirm_modal.show(ConfirmKind::DeleteClip, &format!("Delete {count} clips?  y/n"));
        true
    }
}
