//! App methods: several clips selected — widened by H and L, toggled by
//! Ctrl+click, gathered by a box drawn on the lanes, let go by Esc. The
//! marks themselves are `phosphor_app::state::clip_marks`'.

use super::*;
use crate::state::TrackElement;

impl App {
    /// H or L on a selected clip: the selection widened to the clip before
    /// or after it on its track, the cursor going there — or, coming back
    /// over clips already taken in, narrowed again, as Shift and an arrow
    /// do in any list.
    pub(crate) fn widen_clip_selection(&mut self, forward: bool) {
        let Some((track, clip)) = self.nav.cursor_clip() else { return };
        let count = self.nav.tracks[track].clips.len();
        let next = if forward { clip + 1 } else { clip.wrapping_sub(1) };
        if next >= count {
            return self.flash(if forward { "no clip after it on this track" } else { "no clip before it on this track" });
        }
        self.widen_to((track, clip), (track, next));
    }

    /// J or K on a selected clip, not held: the selection widened to the
    /// clip on the next track down or up that shares the most of its bars
    /// — or, none sharing any, the one starting nearest — as Shift and an
    /// arrow widen one in Live; coming back narrows it. Held, J and K move
    /// the clips instead, as held H and L move an edge.
    pub(crate) fn widen_clip_selection_across(&mut self, down: bool) {
        let Some((track, clip)) = self.nav.cursor_clip() else { return };
        let c = &self.nav.tracks[track].clips[clip];
        let (start, end) = (c.start_tick, c.end_tick());
        let lanes: Vec<usize> = self.shown_lanes().into_iter().filter(|&t| self.nav.tracks[t].is_live()).collect();
        let Some(row) = super::clip_clipboard::lane_row(&lanes, track) else { return };
        let next = if down { lanes.get(row + 1) } else { row.checked_sub(1).and_then(|r| lanes.get(r)) };
        let Some(&next) = next else {
            return self.flash(if down { "no track below with clips" } else { "no track above with clips" });
        };
        let shared = |c: &crate::state::Clip| c.end_tick().min(end) - c.start_tick.max(start);
        let clips = &self.nav.tracks[next].clips;
        let best = (0..clips.len()).max_by_key(|&i| (shared(&clips[i]).max(0), -(clips[i].start_tick - start).abs()));
        let Some(best) = best else {
            let name = &self.nav.tracks[next].name;
            return self.flash(phosphor_app::state::clip_link::fit_name(name, |n| format!("no clip on {n} to add")));
        };
        self.widen_to((track, clip), (next, best));
    }

    /// The selection widened from the cursor's clip at `from` to `to`, the
    /// cursor going there — or narrowed, `to` being in it already — and
    /// the lanes turned to show it.
    fn widen_to(&mut self, from: (usize, usize), to: (usize, usize)) {
        if self.nav.is_marked(to.0, to.1) {
            self.nav.toggle_mark(to.0, to.1);
        } else {
            self.nav.toggle_mark(from.0, from.1);
        }
        self.point_at(to.0, TrackElement::Clip(to.1));
        self.nav.keep_cursor_in_view();
        let c = &self.nav.tracks[to.0].clips[to.1];
        self.nav.timeline.reveal(c.start_tick, c.end_tick(), &self.nav.tempo);
        self.say_selection();
    }

    /// How many clips are selected, and what can be done with them.
    pub(crate) fn say_selection(&mut self) {
        let count = self.nav.selected_clips().len();
        if count > 1 {
            self.flash(format!("{count} clips selected \u{b7} y d spc+D \u{b7} esc clears"));
        }
    }

    /// Esc with several clips selected: back to the cursor's alone.
    /// Answers whether there was a selection to let go of.
    pub(crate) fn clear_clip_selection(&mut self) -> bool {
        if self.nav.clip_marks.is_empty() {
            return false;
        }
        self.nav.clip_marks.clear();
        self.flash("selection cleared");
        true
    }

    /// Ctrl+click on a clip, let go where it was pressed: it joins the
    /// selection, the clip the cursor was on staying in it — or, already
    /// in it, leaves, the cursor going back to `before`.
    pub(crate) fn toggle_clip_in_selection(&mut self, before: Option<(usize, usize)>, (track, clip): (usize, usize)) {
        let was_in = self.nav.is_marked(track, clip) || before == Some((track, clip));
        if was_in && before != Some((track, clip)) {
            self.nav.toggle_mark(track, clip);
            if let Some((t, c)) = before {
                self.point_at(t, TrackElement::Clip(c));
            }
        } else if let Some(prev) = before.filter(|&b| b != (track, clip)) {
            if !self.nav.is_marked(prev.0, prev.1) {
                self.nav.toggle_mark(prev.0, prev.1);
            }
        }
        self.say_selection();
    }

    /// The clips a box drawn on the lanes meets — rows `rows` (top and
    /// bottom, in either order) and song ticks `from..to` — selected, the
    /// first under the cursor.
    pub(crate) fn select_in_box(&mut self, rows: (usize, usize), (from, to): (i64, i64)) {
        let lanes = self.shown_lanes();
        let row = |t: usize| super::clip_clipboard::lane_row(&lanes, t);
        let (Some(a), Some(b)) = (row(rows.0), row(rows.1)) else { return };
        let (from, to) = (from.min(to), from.max(to).max(from.min(to) + 1));
        let mut found = Vec::new();
        for &t in &lanes[a.min(b)..=a.max(b)] {
            for (c, clip) in self.nav.tracks[t].clips.iter().enumerate() {
                if clip.meets(from, to) {
                    found.push((t, c));
                }
            }
        }
        if found.is_empty() {
            self.nav.clip_marks.clear();
            return;
        }
        self.select_landed(&found);
        self.say_selection();
    }
}
