//! A clip carried by the mouse as an outline: dragged by its body along
//! its lane or onto another track, or copied with Ctrl or Alt held.
//!
//! The clip waits where it was pressed and an outline goes with the
//! pointer: on the track under it, at the grid line under it, the clip
//! keeping the place in it where it was pressed — or, an edge of it within
//! a column of another clip's edge, the playhead or the brace, pulled onto
//! that, and the bar says so (the magnet: `clip_snap`). It passes over other
//! clips freely — only where it would land counts. Clips selected with it
//! go with it, their places and rows kept, each with its outline. The
//! bottom bar says where it would land and what it would cut there; over a
//! track that would refuse it, the outline is red and the bar says why.
//!
//! Letting go lands it there once, by the road every clip lands by
//! (`clip_place`): what it covers is cut away, a frozen track asks first,
//! one undo step. A copy leaves the y/p clipboard as it was. Held past the
//! top or bottom of the tracks pane the rows scroll under the clip, and
//! past either end of the lanes the song does. Esc calls it all off.

use std::time::{Duration, Instant};

use ratatui::layout::Rect;

use super::clip_clipboard::lane_row;
use super::mouse_drag::Grab;
use super::*;
use crate::state::clip_place::Landing;
use crate::state::TrackElement;
use crate::ui::hit::Target;

/// How long a clip is held past the tracks pane's edge before the rows
/// scroll, so a hand passing over the edge on its way scrolls nothing.
const EDGE_WAIT: Duration = Duration::from_millis(150);

/// How often the rows then scroll by one while it stays there.
const EDGE_STEP: Duration = Duration::from_millis(100);

impl App {
    /// The pointer moved with a clip held by its body: its outline placed
    /// where it would land.
    pub(super) fn carry_clip(&mut self, grab: &mut Grab) {
        let Some(&(id, from)) = grab.set.first() else { return };
        let Some((home, pressed)) = self.nav.named_clip((id, from)) else { return };
        let over = self.track_under(grab.at).unwrap_or(home);
        // Where the carried clips are now, looked up once for the magnet
        // and the words.
        let carried = self.carried_clips(grab);
        // Off the lanes — over the track headers — the clip keeps the beat
        // it has, and only the row under the pointer counts.
        let (start, pull) = match self.lane_tick_within(grab.at.0) {
            Some(tick) => {
                // On the grid, or pulled onto an edge near the pressed
                // clip's start or end: the magnet, which a copy's own
                // original pulls as well.
                let length = self.nav.tracks[home].clips[pressed].length_ticks;
                let moving: &[(usize, usize)] = match (&carried, grab.copy) {
                    (Ok(set), false) => set,
                    _ => &[],
                };
                let (to, pull) = self.snap_place(from + tick - grab.origin.0, &[0, length], over, moving);
                // Never before the song's start, for any clip carried.
                let earliest = grab.set.iter().map(|&(_, start)| start).min().unwrap_or(from);
                (to.max(from - earliest), pull.filter(|_| to >= from - earliest))
            }
            None => (grab.landing.map_or(from, |(_, start)| start), grab.pull),
        };
        let landing = (over, start);
        if grab.landing != Some(landing) || grab.pull != pull {
            grab.landing = Some(landing);
            grab.pull = pull;
            let words = match carried.and_then(|set| Ok((self.carried_landings(grab, &set)?, set))) {
                Ok((landings, set)) => {
                    let lifted = if grab.copy { Vec::new() } else { set };
                    match self.nav.landing_refusal(&lifted, &landings) {
                        Some(why) => Err(why),
                        None => {
                            let said = format!("{}{}", super::clip_snap::pull_words(pull), self.nav.landing_cover(&lifted, &landings).words());
                            Ok(self.landing_words(grab.copy, landing, &said))
                        }
                    }
                }
                Err(why) => Err(why),
            };
            grab.refused = words.is_err();
            self.flash(words.unwrap_or_else(|why| why));
        }
        self.place_ghosts(grab);
    }

    /// Where the carried clips would land, the pressed one first: moved
    /// as far along as the outline is from it, and as many rows down. A
    /// copy is a clip of its own, as `y` and `p` make of a linked one.
    fn carried_landings(&self, grab: &Grab, set: &[(usize, usize)]) -> Result<Vec<Landing>, String> {
        let (Some(&(home, clip)), Some((over, start))) = (set.first(), grab.landing) else { return Ok(Vec::new()) };
        let from = self.nav.tracks.get(home).and_then(|t| t.clips.get(clip)).map_or(start, |c| c.start_tick);
        let lanes = self.shown_lanes();
        let rows = lane_row(&lanes, over).zip(lane_row(&lanes, home)).map_or(0, |(o, h)| o as i64 - h as i64);
        let mut landings = self.shifted_landings(set, start - from, rows, &lanes)?;
        if grab.copy {
            landings.iter_mut().for_each(|l| l.clip.link = None);
        }
        Ok(landings)
    }

    /// Where the carried clips are now, found by name: a take landing
    /// mid-drag may have renumbered them, or swallowed one, which ends
    /// the carry in words rather than lifting another clip.
    fn carried_clips(&self, grab: &Grab) -> Result<Vec<(usize, usize)>, String> {
        grab.set
            .iter()
            .map(|&name| self.nav.named_clip(name).ok_or_else(|| "a take changed the clip \u{b7} drag it again".to_string()))
            .collect()
    }

    /// The track whose row is under the pointer, or the nearest above or
    /// below it: off the top of the rows is the first shown, off the bottom
    /// the last, and the headers beside the lanes are their tracks' too.
    pub(super) fn track_under(&self, (x, y): (u16, u16)) -> Option<usize> {
        let row = |t: Target| matches!(t, Target::Track(_, TrackElement::Label));
        match self.mouse.hits.nearest(x, y, row)? {
            (_, Target::Track(track, _)) => Some(track),
            _ => None,
        }
    }

    /// What the bottom bar says while a clip is carried somewhere it can
    /// land, with `cover`: what it would meet and cut there.
    fn landing_words(&self, copy: bool, (track, start): (usize, i64), cover: &str) -> String {
        // Esc's reminder gives way to what is met and cut.
        let esc = if cover.is_empty() { " \u{00b7} esc cancels" } else { "" };
        format!(
            "{} to {} at {}{cover}{esc}",
            if copy { "copy" } else { "move" },
            self.track_words_in(track, super::clip_place::name_room(cover)),
            self.landing_place(start),
        )
    }

    /// A track as the bottom bar names it: its row's number and its name,
    /// so two tracks both called "synth" are told apart — the name kept to
    /// `room` characters.
    pub(crate) fn track_words_in(&self, track: usize, room: usize) -> String {
        let name = self.nav.tracks.get(track).map_or("", |t| t.name.as_str());
        format!("{} {}", self.nav.row_tag(track), phosphor_app::state::elide_right(name, room))
    }

    /// The outlines of where the carried clips would land, on their
    /// tracks' rows: through the lanes' window as it is now, so they keep
    /// their place when the lanes turn the page under a running playhead.
    /// One off the screen is only hidden: the drop still lands.
    fn place_ghosts(&self, grab: &mut Grab) {
        let landings = self.carried_clips(grab).and_then(|set| self.carried_landings(grab, &set)).unwrap_or_default();
        let ghost = |l: &Landing| self.clip_ghost(l.track, l.clip.start_tick, l.clip.length_ticks).map(|r| (l.track, r));
        let mut ghosts = landings.iter().map(ghost);
        grab.ghost = ghosts.next().flatten().map(|(_, r)| r);
        grab.others = ghosts.flatten().collect();
    }

    /// Where a clip `length` long from `start` would sit on `track`'s row.
    fn clip_ghost(&self, track: usize, start: i64, length: i64) -> Option<Rect> {
        let row = self.mouse.hits.tallest(Target::Track(track, TrackElement::Label))?;
        let (ruler, view) = self.lane_view()?;
        let (a, b) = crate::ui::span_columns(&view, start, start + length, usize::from(ruler.width))?;
        Some(Rect { x: ruler.x + a as u16, width: (b - a) as u16, ..row })
    }

    /// Before each frame: a carried clip's outlines placed afresh, the
    /// lanes having perhaps moved since the pointer last did.
    pub(crate) fn refresh_copy_ghost(&mut self) {
        let Some(mut grab) = self.mouse.grab.take() else { return };
        if grab.travelled && grab.landing.is_some() {
            self.place_ghosts(&mut grab);
        }
        self.mouse.grab = Some(grab);
    }

    /// The button come up on a clip carried by its body: landed where the
    /// outline is, in one undo step. A Ctrl+click that never moved — a
    /// Shift+ or Option+click on a Mac, whose Ctrl+click is the menu —
    /// adds the clip to the selection instead, and a press let go where
    /// it was pressed lays nothing.
    pub(super) fn drop_carried_clip(&mut self, grab: &Grab) {
        if !matches!(grab.target, Target::Track(_, TrackElement::Clip(_))) {
            return;
        }
        if !grab.travelled {
            if grab.toggle {
                let at = grab.set.first().and_then(|&name| self.nav.named_clip(name));
                at.into_iter().for_each(|at| self.toggle_clip_in_selection(grab.before, at));
            } else if grab.set.len() > 1 {
                // A plain click on one of several selected: it alone now.
                self.nav.clip_marks.clear();
            }
            return;
        }
        let Some((to, start)) = grab.landing else { return };
        let set = match self.carried_clips(grab) {
            Ok(set) => set,
            Err(why) => return self.flash(why),
        };
        let Some(&(home, clip)) = set.first() else { return };
        let unmoved = self.nav.tracks.get(home).and_then(|t| t.clips.get(clip)).is_some_and(|c| (home, c.start_tick) == (to, start));
        if !grab.copy && unmoved {
            return;
        }
        let landings = match self.carried_landings(grab, &set) {
            Ok(landings) => landings,
            Err(why) => return self.flash(why),
        };
        let lifted = if grab.copy { Vec::new() } else { set };
        let label = if grab.copy { "copy clip" } else { "move clip" };
        match self.land_clips(&lifted, landings, None, label) {
            Ok(landed) => {
                self.select_landed(&landed.at);
                let verb = if grab.copy { "copied to" } else { "moved to" };
                let said = format!("{}{}", super::clip_snap::pull_words(grab.pull), landed.cover.done_words());
                let words = self.landed_words(verb, landed.at.len(), landed.at[0], &said, to != home);
                self.flash(words);
            }
            Err(Some(why)) => self.flash(why),
            // The question about the track it would land on is asked there,
            // as every unfreeze question is, with nothing else selected
            // anew: the cursor goes onto the track's name, not onto a clip
            // of its that happens to share the held clip's number.
            Err(None) => {
                if self.nav.track_cursor != home {
                    self.nav.track_element = TrackElement::Label;
                }
            }
        }
        // The rows may have scrolled under the clip away from the track it
        // left; they come back to wherever the cursor is now.
        self.nav.keep_cursor_in_view();
    }

    /// A clip or a box held past the top or bottom of the tracks pane, or
    /// at either end of the lanes: the rows scrolled by one, or the song a
    /// bar, after a moment and then on a steady beat, to bring in what is
    /// out of sight. Answers whether anything scrolled.
    pub(super) fn edge_scroll(&mut self, grab: &mut Grab) -> bool {
        let carried = matches!(grab.target, Target::Track(..) | Target::ClipEdge(..));
        let rows = carried.then(|| self.past_the_rows(grab.at.1)).flatten();
        // Only once the pointer has moved: a press held still on a clip at
        // the lanes' end is a press, not a scroll.
        let bars = (carried && grab.travelled).then(|| self.past_the_lanes(grab.at.0)).flatten();
        if rows.is_none() && bars.is_none() {
            grab.edge_due = None;
            return false;
        }
        let now = Instant::now();
        if now < *grab.edge_due.get_or_insert(now + EDGE_WAIT) {
            return false;
        }
        grab.edge_due = Some(now + EDGE_STEP);
        let scrolled = rows.is_some_and(|down| self.nav.scroll_rows(down));
        if let Some(bars) = bars {
            let was = self.nav.timeline.first_bar;
            self.nav.timeline.scroll_bars(bars);
            return scrolled || self.nav.timeline.first_bar != was;
        }
        scrolled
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

    /// Which way the song scrolls for a pointer in column `x`: a bar on
    /// from the lanes' last column, a bar back from their first — once the
    /// song has bars that way to bring in.
    fn past_the_lanes(&self, x: u16) -> Option<i64> {
        let (ruler, _) = self.lane_view()?;
        if x + 1 >= ruler.right() {
            Some(1)
        } else if x == ruler.x && self.nav.timeline.first_bar > 0 {
            Some(-1)
        } else {
            None
        }
    }
}

impl super::mouse::Mouse {
    /// The outlines where carried clips would land, over the frame just
    /// drawn: their cells reversed, as a selection is — or red, where they
    /// would be refused. Their rows are read from this frame's map, the
    /// tracks having perhaps scrolled under them since they were placed.
    /// And the box being drawn on the lanes, in the brace's band colour.
    pub(crate) fn paint_ghost(&self, buf: &mut ratatui::buffer::Buffer) {
        let Some(grab) = self.grab.as_ref() else { return };
        // The box: filled in the theme's selection colour — the piano
        // roll's highlight, made to read in every theme — and framed in
        // reversed cells, so it shows on clips and on empty lane alike.
        if let Some(band) = grab.band.filter(|_| crate::pixels::on()) {
            // In a window the box is see-through, the clips under it in
            // sight, and framed in the selection's accent.
            let area = band.intersection(buf.area);
            crate::pixels::add(buf, area, crate::pixels::Takes::Nothing, |pen| {
                use crate::pixels::{Ink, Shape};
                let at = [f32::from(area.x), f32::from(area.y), f32::from(area.right()), f32::from(area.bottom())];
                let accent = crate::theme::amber_val();
                pen.shape(Shape::Box { at, inset: 0.0, round: 2.0, hollow: 0.0, ink: Ink::faded(accent, 45) });
                pen.shape(Shape::Box { at, inset: 0.0, round: 2.0, hollow: 1.5, ink: Ink::faded(accent, 210) });
            });
        } else if let Some(band) = grab.band {
            let area = band.intersection(buf.area);
            let fill = crate::theme::selection_bg();
            for y in area.top()..area.bottom() {
                for x in area.left()..area.right() {
                    let Some(cell) = buf.cell_mut((x, y)) else { continue };
                    let edge = y == area.top() || y + 1 == area.bottom() || x == area.left() || x + 1 == area.right();
                    if edge {
                        cell.modifier.insert(ratatui::style::Modifier::REVERSED);
                    } else {
                        cell.set_bg(fill);
                    }
                }
            }
        }
        let Some((track, _)) = grab.landing else { return };
        let red = crate::theme::rec_active_val();
        let ghosts = grab.ghost.map(|g| (track, g)).into_iter().chain(grab.others.iter().copied());
        for (track, ghost) in ghosts {
            let Some(row) = self.hits.tallest(Target::Track(track, TrackElement::Label)) else { continue };
            let area = Rect { y: row.y, height: row.height, ..ghost }.intersection(buf.area);
            paint(buf, area, |cell| {
                if grab.refused {
                    cell.set_bg(red);
                } else {
                    cell.modifier.insert(ratatui::style::Modifier::REVERSED);
                }
            });
        }
    }
}

/// Every cell of `area` changed by `change`.
fn paint(buf: &mut ratatui::buffer::Buffer, area: Rect, mut change: impl FnMut(&mut ratatui::buffer::Cell)) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                change(cell);
            }
        }
    }
}
