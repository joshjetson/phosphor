//! App methods: the one road a clip lands by, and the one an edge takes.
//!
//! A clip moved along its lane or to another track, by a key or by a drop,
//! a paste, a duplicate, a copy dragged off with Ctrl — one clip or
//! several — goes down through [`App::land_clips`]: a frozen track asks,
//! a refusal is said in words, and what the clips land on is cut away by
//! `phosphor_app::state::clip_place`'s rule, all in one undo step that
//! puts every track touched back. An edge stretched or trimmed into a
//! neighbour goes through [`App::move_clip_edge`] and cuts by the same
//! rule. The engine hears each track touched whole, rebuilt from the
//! screen's list: a clip cut, gone or put in a new place among the others
//! cannot then leave a stale one playing, and a note it was sounding whose
//! off has gone is ended by the engine on the next block.

use super::*;
use crate::state::clip_place::{Cover, Landing};
use crate::state::undo::{StateSlice, UndoScope};
use crate::state::{LinkPaste, LoopStep, TrackElement};
use crate::ui::hit::Edge;

/// Where a landing went, and what it cut.
pub(crate) struct Landed {
    /// Each landing's place, in the order they were given.
    pub(crate) at: Vec<(usize, usize)>,
    pub(crate) cover: Cover,
}

impl App {
    /// The grid clips move on: the razor's, the finest still a column wide
    /// on the lanes as drawn, so zooming out moves them by bars and in by
    /// sixteenths. A beat when no lanes have been drawn.
    pub(crate) fn clip_grid(&self) -> LoopStep {
        self.lane_grid().unwrap_or(LoopStep::Beat)
    }

    /// Lay `landings` down, the clips at `lifted` taken up first — a move
    /// lifts what it lays, a copy lifts nothing — cutting away what they
    /// land on. A linked paste names the group it joins in `link`. One
    /// undo step, `label`, over every track touched. `Err(Some(words))`
    /// when refused, `Err(None)` when a frozen track was asked about.
    pub(crate) fn land_clips(
        &mut self,
        lifted: &[(usize, usize)],
        landings: Vec<Landing>,
        link: Option<LinkPaste>,
        label: &'static str,
    ) -> Result<Landed, Option<String>> {
        let mut tracks: Vec<usize> = lifted.iter().map(|&(t, _)| t).chain(landings.iter().map(|l| l.track)).collect();
        tracks.sort_unstable();
        tracks.dedup();
        if tracks.iter().any(|&t| self.ask_unfreeze_to_edit(t)) {
            return Err(None);
        }
        if let Some(words) = self.nav.landing_refusal(lifted, &landings) {
            return Err(Some(words));
        }
        let cover = self.nav.landing_cover(lifted, &landings);
        // A clip yanked with Y joins its group as it lands: the clip it was
        // yanked from is marked too, on whichever track it is.
        let fresh = link.filter(|l| l.fresh).map(|l| (l.source, l.id));
        if let Some(((t, _), _)) = fresh {
            if !tracks.contains(&t) {
                tracks.push(t);
            }
        }
        let at = self.edit_clips(&tracks, label, |nav| {
            if let Some(((t, c), id)) = fresh {
                nav.tracks[t].clips[c].link = Some(id);
            }
            nav.land(lifted, landings)
        });
        Ok(Landed { at, cover })
    }

    /// Change the clips of `tracks` by `edit`, in one undo step called
    /// `label` that puts all of them back, and give the engine each track
    /// whole. Answers what `edit` answered.
    pub(crate) fn edit_clips<R>(&mut self, tracks: &[usize], label: &'static str, edit: impl FnOnce(&mut NavState) -> R) -> R {
        let scopes: Vec<UndoScope> = tracks.iter().map(|&track_idx| UndoScope::TrackClips { track_idx }).collect();
        let mut before: Vec<StateSlice> = scopes.iter().map(|&s| self.nav.undo_checkpoint(s)).collect();
        let counts: Vec<usize> = tracks.iter().map(|&t| self.nav.tracks.get(t).map_or(0, |t| t.clips.len())).collect();
        let answer = edit(&mut self.nav);
        for (&t, &count) in tracks.iter().zip(&counts) {
            self.resync_track_clips_to_audio(t, count);
        }
        if before.len() == 1 {
            self.nav.commit_undo(before.remove(0), label);
        } else {
            let after: Vec<StateSlice> = scopes.iter().map(|&s| self.nav.undo_checkpoint(s)).collect();
            let (before, after) = (StateSlice::Group(before), StateSlice::Group(after));
            if !before.same_as(&after) {
                self.nav.push_undo_step(before, after, label);
            }
        }
        answer
    }

    /// The cursor on the first of `at`, the rest marked beside it: what a
    /// landing leaves selected. The clip view follows the cursor, and the
    /// lanes turn to show it.
    pub(crate) fn select_landed(&mut self, at: &[(usize, usize)]) {
        let Some(&(track, clip)) = at.first() else { return };
        if self.nav.track_cursor != track {
            self.select_track(track);
        }
        self.nav.track_selected = true;
        self.nav.track_element = TrackElement::Clip(clip);
        self.nav.open_clip_view(track, clip);
        self.nav.mark_clips(&at[1..]);
        self.nav.keep_cursor_in_view();
        let span = |&(t, c): &(usize, usize)| self.nav.tracks.get(t)?.clips.get(c).map(|c| (c.start_tick, c.end_tick()));
        let spans: Vec<(i64, i64)> = at.iter().filter_map(span).collect();
        if let (Some(start), Some(end)) = (spans.iter().map(|s| s.0).min(), spans.iter().map(|s| s.1).max()) {
            self.nav.timeline.reveal(start, end, &self.nav.tempo);
        }
    }

    /// Move one edge of clip `clip_idx` on track `track_idx` to song tick
    /// `to`: the right edge stretches or shrinks it, the left trims or
    /// extends its front, the music keeping its place in time. Never
    /// closer to the other edge than a key's step (`clip_step_at`) — a
    /// clip already shorter keeps its length — nor before the song. What it grows over
    /// is cut away, a linked copy refusing; a linked clip's copies take the
    /// edit too, or none does. Refused in words, a frozen track asking
    /// first. One undo step. Answers whether the edge moved.
    pub(crate) fn move_clip_edge(&mut self, (track_idx, clip_idx): (usize, usize), edge: Edge, to: i64) -> bool {
        let Some(clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).cloned() else { return false };
        let (start, end, number) = (clip.start_tick, clip.end_tick(), clip.number);
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let shortest = self.clip_step_at(start).min(clip.length_ticks);
        let (new_start, new_end) = match edge {
            Edge::Left => (to.clamp(0, end - shortest), end),
            Edge::Right => (start, to.max(start + shortest)),
        };
        if (new_start, new_end) == (start, end) {
            return false;
        }
        // A loop repeats from the clip's start: trimming the front would
        // move what every repeat plays from.
        if edge == Edge::Left && clip.loop_ticks.is_some() {
            self.flash(format!("clip {number} loops \u{b7} o turns it off, then trim"));
            return false;
        }
        if self.ask_unfreeze_to_edit(track_idx) {
            return false;
        }
        let verb = if edge == Edge::Left { "trim" } else { "stretch" };
        let shift = new_start - start;
        if self.refuse_link_room((track_idx, clip_idx), shift, new_end - new_start, verb) {
            return false;
        }
        if let Some(words) = self.nav.linked_in_span(track_idx, new_start, new_end, |c| c == clip_idx) {
            self.flash(words);
            return false;
        }
        let cover = self.nav.landing_cover(&[(track_idx, clip_idx)], &[Landing {
            track: track_idx,
            clip: crate::state::Clip { start_tick: new_start, length_ticks: new_end - new_start, ..clip },
        }]);
        let copies = self.nav.link_copies(track_idx, clip_idx);
        let mut tracks: Vec<usize> = copies.iter().map(|&(t, _)| t).chain([track_idx]).collect();
        tracks.sort_unstable();
        tracks.dedup();
        let label = if edge == Edge::Left { "trim clip" } else { "resize clip" };
        let placed = self.edit_clips(&tracks, label, |nav| {
            // A linked clip's copies are trimmed with it, their music
            // moving with the edge as this one's does.
            nav.shift_copies(track_idx, clip_idx, shift);
            nav.make_room(track_idx, new_start, new_end, Some(clip_idx));
            let clip = &mut nav.tracks[track_idx].clips[clip_idx];
            match edge {
                Edge::Left => clip.trim_front(new_start, &map),
                Edge::Right => clip.trim_end(new_end),
            }
            nav.spread_link(track_idx, clip_idx);
            nav.order_track_clips(track_idx);
            nav.tracks[track_idx].clips.iter().position(|c| c.start_tick == new_start).unwrap_or(clip_idx)
        });
        self.nav.track_element = TrackElement::Clip(placed);
        self.nav.open_clip_view(track_idx, placed);
        self.nav.timeline.reveal(new_start, new_end, &self.nav.tempo);
        self.say_edge((track_idx, placed), edge, &cover.done_words());
        true
    }

    /// What the bottom bar says of a clip's edge: where its start is, or
    /// how long it is and — looped — how often it plays its loop; and what
    /// moving the edge cut.
    pub(crate) fn say_edge(&mut self, (track, clip): (usize, usize), edge: Edge, cover: &str) {
        let Some(clip) = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip)) else { return };
        let words = match edge {
            Edge::Left => format!("clip start: beat {}", clip.start_tick / Transport::PPQ + 1),
            Edge::Right if clip.loop_ticks.is_some() => {
                format!("clip length: {} \u{b7} loop {}", length_words(clip.length_ticks), clip.repeats_words())
            }
            Edge::Right => format!("clip length: {}", length_words(clip.length_ticks)),
        };
        self.flash(format!("{words}{cover}"));
    }

    /// "clip moved to beat 9", "3 clips copied to C keys at beat 9" when
    /// they went `across` to another track, "clip pasted at beat 9" — the
    /// clip at `at` being the first of `count` — and what landing cut. Off
    /// the beat the place is a position instead: "clip moved to 3.1.2".
    pub(crate) fn landed_words(&self, verb: &str, count: usize, (track, clip): (usize, usize), cover: &str, across: bool) -> String {
        let start = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip)).map_or(0, |c| c.start_tick);
        let what = if count == 1 { "clip".to_string() } else { format!("{count} clips") };
        let place = self.landing_place(start);
        if across {
            format!("{what} {verb} {} at {place}{cover}", self.track_words_in(track, name_room(cover)))
        } else {
            format!("{what} {verb} {place}{cover}")
        }
    }

    /// Where a clip starting at song tick `start` lands, in the bar's
    /// words: "beat 9" on a beat; between beats — a step on a fine or
    /// triplet grid — the beat alone would read the same for every step,
    /// so the place is given to the sixteenth, as the razor gives it.
    pub(crate) fn landing_place(&self, start: i64) -> String {
        if start % Transport::PPQ == 0 {
            format!("beat {}", start / Transport::PPQ + 1)
        } else {
            phosphor_app::state::position_words(&self.nav.tempo, start)
        }
    }
}

/// How much of a track's name the bottom bar spends saying where clips
/// land: less when it also says what they cut, so the line keeps to sixty
/// columns.
pub(crate) fn name_room(cover: &str) -> usize {
    if cover.is_empty() {
        20
    } else {
        12
    }
}

/// A clip's length in the words the bottom bar uses: whole beats as they
/// always were, a part of one as sixteenths.
fn length_words(ticks: i64) -> String {
    let ppq = Transport::PPQ;
    if ticks % ppq == 0 {
        format!("{} beats", ticks / ppq)
    } else {
        format!("{} sixteenths", ticks / (ppq / 4))
    }
}
