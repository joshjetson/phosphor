//! A clip carried by the mouse as an outline: copied with Ctrl or Alt held,
//! or dragged by its body off its own lane onto another track.
//!
//! Along its own lane a dragged clip moves itself, as the keys move it (see
//! `mouse_lanes`). Taken up or down onto another track it cannot: the keys
//! have no such move. So what the drag did along the lane is taken back —
//! the clip waits where it was pressed — and an outline goes with the
//! pointer instead: on the track under it, at the beat under it, a beat at
//! a time, the clip keeping the place in it where it was pressed. Over a
//! track that would refuse it, the outline is red and the bottom bar says
//! why, in the words a paste is refused in. Brought back onto its own lane,
//! the clip moves itself again.
//!
//! Letting go drops it there, through the roads the keys take: a copy is
//! laid as `p` lays one, a move is that same landing with the clip taken
//! off its own track, one undo step for both. A frozen track asks first.
//! Held past the top or bottom of the tracks pane, the rows scroll under
//! the clip to bring other tracks in. Esc calls it all off.

use std::time::{Duration, Instant};

use ratatui::layout::Rect;

use super::mouse_drag::Grab;
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::Target;

/// How long a clip is held past the tracks pane's edge before the rows
/// scroll, so a hand passing over the edge on its way scrolls nothing.
const EDGE_WAIT: Duration = Duration::from_millis(150);

/// How often the rows then scroll by one while it stays there.
const EDGE_STEP: Duration = Duration::from_millis(100);

/// The most of a track's name the bottom bar spends saying where a clip
/// would land, so the line keeps to sixty columns.
const NAME_ROOM: usize = 20;

impl App {
    /// The pointer moved with a clip held: answers whether it is being
    /// carried as an outline — a copy anywhere, or the clip's body over a
    /// track that is not its own — and places the outline where it would
    /// land, `beats` from where it was pressed. `false` leaves the clip to
    /// move itself along its lane.
    pub(super) fn carry_clip(&mut self, grab: &mut Grab, clip: usize, beats: i64) -> bool {
        let home = self.nav.track_cursor;
        // Only the body carries a clip across: an edge stretches or trims.
        let body = matches!(grab.target, Target::Track(..));
        let over = if body { self.track_under(grab.at).unwrap_or(home) } else { home };
        if !grab.copy && over == home {
            // Back on its own lane, where it waits as it was pressed: the
            // keys move it again from there.
            if grab.landing.take().is_some() {
                (grab.ghost, grab.refused, grab.moved.0) = (None, false, 0);
            }
            return false;
        }
        // Off its lane: what the keys did along it is taken back first. If
        // something else has landed meanwhile — a take recorded on a loop
        // pass — that would go with it, so the clip stays on its lane.
        if !grab.copy && grab.landing.is_none() && !self.take_back(grab) {
            return false;
        }
        let Some(source) = self.nav.tracks.get(home).and_then(|t| t.clips.get(clip)) else { return false };
        let ppq = Transport::PPQ;
        // Never before the song's start, and still on the beat.
        grab.moved.0 = beats.max(-(source.start_tick / ppq));
        let landing = (over, source.start_tick + grab.moved.0 * ppq);
        if grab.landing != Some(landing) {
            let refusal = self.lay_refusal(over, source, landing.1);
            grab.refused = refusal.is_some();
            let words = refusal.unwrap_or_else(|| self.landing_words(grab.copy, landing));
            grab.landing = Some(landing);
            self.flash(words);
        }
        grab.ghost = self.clip_ghost(grab);
        true
    }

    /// The track whose row is under the pointer, or the nearest above or
    /// below it: off the top of the rows is the first shown, off the bottom
    /// the last, and the headers beside the lanes are their tracks' too.
    fn track_under(&self, (x, y): (u16, u16)) -> Option<usize> {
        let row = |t: Target| matches!(t, Target::Track(_, TrackElement::Label));
        match self.mouse.hits.nearest(x, y, row)? {
            (_, Target::Track(track, _)) => Some(track),
            _ => None,
        }
    }

    /// What the bottom bar says while a clip is carried somewhere it can
    /// land.
    fn landing_words(&self, copy: bool, (track, start): (usize, i64)) -> String {
        format!(
            "{} to {} at beat {} \u{00b7} esc cancels",
            if copy { "copy" } else { "move" },
            self.track_words(track),
            start / Transport::PPQ + 1,
        )
    }

    /// A track as the bottom bar names it: its row's letter and its name,
    /// so two tracks both called "synth" are told apart.
    fn track_words(&self, track: usize) -> String {
        let name = self.nav.tracks.get(track).map_or("", |t| t.name.as_str());
        format!("{} {}", crate::ui::row_letter(track), phosphor_app::state::elide_right(name, NAME_ROOM))
    }

    /// Where a carried clip would land, on its track's rows: through the
    /// lanes' window as it is now, so it keeps its place when the lanes
    /// turn the page under a running playhead. `None` while that place is
    /// off the screen, which only hides the outline: the drop still lands.
    fn clip_ghost(&self, grab: &Grab) -> Option<Rect> {
        let (track, start) = grab.landing?;
        let TrackElement::Clip(clip) = self.nav.track_element else { return None };
        let length = self.nav.current_track()?.clips.get(clip)?.length_ticks;
        let row = self.mouse.hits.tallest(Target::Track(track, TrackElement::Label))?;
        let (ruler, view) = self.lane_view()?;
        let (a, b) = crate::ui::span_columns(&view, start, start + length, usize::from(ruler.width))?;
        Some(Rect { x: ruler.x + a as u16, width: (b - a) as u16, ..row })
    }

    /// Before each frame: a carried clip's outline placed afresh, the lanes
    /// having perhaps moved since the pointer last did.
    pub(crate) fn refresh_copy_ghost(&mut self) {
        let Some(mut grab) = self.mouse.grab.take() else { return };
        if grab.travelled && grab.landing.is_some() {
            grab.ghost = self.clip_ghost(&grab);
        }
        self.mouse.grab = Some(grab);
    }

    /// The button come up on a clip carried as an outline: dropped where
    /// the outline is. A copy is laid by the paste's own road and leaves
    /// the y/p clipboard as it was; a move to another track is that landing
    /// with the clip taken off its own. Refused as `p` is, a frozen track
    /// asking first, and one undo step. A Ctrl+click that never moved lays
    /// nothing.
    pub(super) fn drop_carried_clip(&mut self, grab: &Grab) {
        let Some(landing) = grab.landing.filter(|_| grab.travelled) else { return };
        self.drop_at(grab.copy, landing);
        // The rows may have scrolled under the clip away from the track it
        // left; they come back to wherever the cursor is now.
        self.nav.keep_cursor_in_view();
    }

    fn drop_at(&mut self, copy: bool, (to, start): (usize, i64)) {
        let (home, TrackElement::Clip(clip)) = (self.nav.track_cursor, self.nav.track_element) else { return };
        let Some(source) = self.nav.tracks.get(home).and_then(|t| t.clips.get(clip)).cloned() else { return };
        // A clip moved off a frozen track changes it too.
        if !copy && self.ask_unfreeze_to_edit(home) {
            return;
        }
        // The question about the track it would land on is asked there, as
        // every unfreeze question is, with nothing else selected anew: the
        // cursor goes onto the track's name, not onto a clip of its that
        // happens to share the held clip's number.
        if self.ask_unfreeze_to_edit(to) {
            if to != home {
                self.nav.track_element = TrackElement::Label;
            }
            return;
        }
        let beat = start / Transport::PPQ + 1;
        let name = self.track_words(to);
        if !copy {
            if self.move_clip_to_track((home, clip), to, start) {
                self.flash(format!("clip moved to {name} at beat {beat}"));
            }
            return;
        }
        // A plain copy, as `y` and `p` make of a linked clip, laid on the
        // track the cursor is on — so the cursor goes where it lands, once
        // it is sure to.
        let copy = crate::state::Clip { link: None, ..source };
        if to != home {
            if let Some(words) = self.lay_refusal(to, &copy, start) {
                return self.flash(words);
            }
            self.select_track(to);
        }
        if self.lay_clip_at(copy, None, start) {
            self.flash(if to == home {
                format!("clip copied to beat {beat}")
            } else {
                format!("clip copied to {name} at beat {beat}")
            });
        }
    }

    /// A clip held past the top or bottom of the tracks pane: the rows
    /// scrolled by one, after a moment and then on a steady beat, to bring
    /// the tracks out of sight under it. Answers whether they scrolled.
    pub(super) fn edge_scroll(&mut self, grab: &mut Grab) -> bool {
        let carried = matches!(grab.target, Target::Track(_, TrackElement::Clip(_)));
        let Some(down) = carried.then(|| self.past_the_rows(grab.at.1)).flatten() else {
            grab.edge_due = None;
            return false;
        };
        let now = Instant::now();
        if now < *grab.edge_due.get_or_insert(now + EDGE_WAIT) {
            return false;
        }
        grab.edge_due = Some(now + EDGE_STEP);
        self.nav.scroll_rows(down)
    }

    /// Which way the tracks pane scrolls for a pointer on screen row `y`:
    /// down below its last row, up above its first, when there are rows
    /// that way to bring in. Read off the rows the last frame drew — a
    /// pane's worth, once a pass while a clip is held.
    fn past_the_rows(&self, y: u16) -> Option<bool> {
        let shown = self.nav.shown_rows();
        let row = |track: Option<&usize>| self.mouse.hits.tallest(Target::Track(*track?, TrackElement::Label));
        let (first, last) = (row(shown.first())?, row(shown.last())?);
        if y < first.y && self.nav.can_scroll_up() {
            Some(false)
        } else if y >= last.bottom() && self.nav.more_rows_below() {
            Some(true)
        } else {
            None
        }
    }
}

impl super::mouse::Mouse {
    /// The outline where a carried clip would land, over the frame just
    /// drawn: its cells reversed, as a selection is — or red, where it would
    /// be refused. Its rows are read from this frame's map, the tracks
    /// having perhaps scrolled under it since it was placed.
    pub(crate) fn paint_ghost(&self, buf: &mut ratatui::buffer::Buffer) {
        let Some(grab) = self.grab.as_ref() else { return };
        let (Some(ghost), Some((track, _))) = (grab.ghost, grab.landing) else { return };
        let Some(row) = self.hits.tallest(Target::Track(track, TrackElement::Label)) else { return };
        let area = Rect { y: row.y, height: row.height, ..ghost }.intersection(buf.area);
        let red = crate::theme::rec_active_val();
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    if grab.refused {
                        cell.set_bg(red);
                    } else {
                        cell.modifier.insert(ratatui::style::Modifier::REVERSED);
                    }
                }
            }
        }
    }
}
