//! App methods: the keys of a held clip — h/l along its lane, J/K to the
//! track below or above, Shift+H/L its end, Ctrl+H/L its start — as one
//! ride.
//!
//! A run of the same key on a held clip is one gesture, as a drag is: each
//! press is worked out from where the ride began, so a neighbour the clip
//! passes over is cut as it covers it and given back whole as it leaves,
//! never chewed away a step at a time, and one `u` takes the whole ride
//! back. The song is put back as the ride found it before each press — by
//! the undo stack's own road, the way Esc takes back a drag — and the clip
//! laid down once where the press takes it. The ride ends on anything else
//! that changes the song, on letting the clip go, or on a key of another
//! kind.
//!
//! The clip steps on the zoom's grid (see [`App::clip_grid`]), and stops
//! once on a neighbour's edge: butting two clips up is one press, and the
//! next goes in. Several clips held move together, offsets and rows kept.

use super::*;
use crate::state::clip_place::{clipless, kind_refusal, Landing};
use crate::ui::hit::Edge;

/// What a ride moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RideKind {
    /// The held clips, along their lanes and across them.
    Move,
    /// One edge of the clip under the cursor.
    Edge(Edge),
}

/// A run of one kind of key on a held clip.
#[derive(Debug, Clone)]
pub(crate) struct Ride {
    kind: RideKind,
    /// The undo stack's newest step before the ride, and after its last
    /// press: the ride goes on only while nothing else has been done since.
    mark: u64,
    last: u64,
    /// The clips held when the ride began, the cursor's first, as the song
    /// stood then; and whether the cursor's is a recording, which decides
    /// the tracks J and K can take it to.
    origin: Vec<(usize, usize)>,
    audio: bool,
    /// Recordings and clips of notes held together.
    mixed: bool,
    /// The clips were held (Enter) when the ride began, and stay so; a
    /// ride is only ever more than one press on held clips.
    held: bool,
    /// The clip the cursor was on after the last press: the ride goes on
    /// only from there, so holding another clip starts a ride of its own.
    at: Option<(usize, usize)>,
    /// How far the ride has taken them: ticks along, and lanes down.
    ticks: i64,
    rows: i64,
}

impl App {
    /// h/l (`dir` -1 or 1) or J/K (`rows` 1 or -1) on a held clip.
    pub(crate) fn ride_clips(&mut self, dir: i64, rows: i64) {
        let Some(mut ride) = self.ride(RideKind::Move) else { return };
        // Recordings and clips of notes never share a track, so held
        // together they move along their lanes, not across.
        if rows != 0 && ride.mixed {
            self.flash("audio and note clips can't share a track");
            self.clip_ride = Some(ride);
            return;
        }
        let lanes = self.lanes_for(ride.audio);
        // A track it would be taken to that is frozen asks first, before
        // anything is put back: the question is about that track.
        let onto = ride.origin.iter().filter_map(|&(t, _)| self.ride_track(&lanes, t, ride.rows + rows));
        if let Some(frozen) = onto.filter(|&t| ride.origin.iter().all(|&(o, _)| o != t)).find(|&t| self.nav.tracks[t].frozen.is_some()) {
            // The question ends the run: whatever it is answered, the
            // next press starts afresh from the song as it is then.
            self.ask_unfreeze_to_edit(frozen);
            self.end_clip_ride();
            return;
        }
        self.rewind(&ride);
        let (was_ticks, was_rows) = (ride.ticks, ride.rows);
        let mut said = None;
        if dir != 0 {
            let (to, met) = self.next_place(&ride, dir);
            said = met;
            if to == ride.ticks && rows == 0 {
                let number = self.nav.tracks[ride.origin[0].0].clips[ride.origin[0].1].number;
                said = Some(format!("clip {number} is at the song's start"));
            }
            ride.ticks = to;
        }
        ride.rows += rows;
        match self.lay_ride(&ride, &lanes) {
            Ok(words) => self.flash(said.unwrap_or(words)),
            Err(why) => {
                // Refused: the clips go back where the last press left them.
                (ride.ticks, ride.rows) = (was_ticks, was_rows);
                let _ = self.lay_ride(&ride, &lanes);
                if let Some(why) = why {
                    self.flash(why);
                }
            }
        }
        self.end_ride(ride);
    }

    /// Shift+H/L or Ctrl+H/L on a held clip: `edge` one grid step, `dir`.
    pub(crate) fn ride_edge(&mut self, edge: Edge, dir: i64) {
        let Some(mut ride) = self.ride(RideKind::Edge(edge)) else { return };
        self.rewind(&ride);
        let cursor = ride.origin[0];
        let from = self.edge_tick(cursor, edge);
        let was = ride.ticks;
        let (to, met) = self.next_place(&ride, dir);
        if to == 0 {
            self.reselect(&ride);
            self.say_edge(cursor, edge, "");
            ride.ticks = 0;
        } else if self.move_clip_edge(cursor, edge, from + to) {
            if let Some(met) = met {
                self.flash(met);
            }
            // Where the edge went: the clip keeps a grid step's length.
            if let Some(at) = self.nav.cursor_clip() {
                ride.ticks = self.edge_tick(at, edge) - from;
            }
        } else {
            // Refused, or no further: back where the last press left it,
            // the reason kept on the bar.
            let said = self.status_message.take();
            if was == 0 || !self.move_clip_edge(cursor, edge, from + was) {
                self.reselect(&ride);
                ride.ticks = 0;
            }
            self.status_message = said;
        }
        self.end_ride(ride);
    }

    /// The ride a press of `kind` goes on with, or a new one from the
    /// clips held now. `None` with nothing held.
    fn ride(&mut self, kind: RideKind) -> Option<Ride> {
        let newest = self.nav.undo_stack.newest_id();
        let held = self.nav.element_locked;
        // Only while the song is as the last press left it: a change made
        // with no step of its own would be lost to the rewind.
        let stands = self.nav.newest_step_stands();
        let cursor = self.nav.cursor_clip();
        let going = self.clip_ride.take().filter(|r| r.kind == kind && r.last == newest && held && stands && r.at == cursor);
        if going.is_some() {
            return going;
        }
        let cursor = cursor?;
        let mut origin = match kind {
            RideKind::Move => self.nav.selected_clips(),
            RideKind::Edge(_) => Vec::new(),
        };
        origin.retain(|&at| at != cursor);
        origin.insert(0, cursor);
        let is_audio = |&(t, c): &(usize, usize)| self.nav.tracks[t].clips[c].audio.is_some();
        let audio = is_audio(&cursor);
        let mixed = origin.iter().any(|at| is_audio(at) != audio);
        Some(Ride { kind, mark: newest, last: newest, origin, audio, mixed, held, at: None, ticks: 0, rows: 0 })
    }

    /// The song put back as the ride found it, ready for the press.
    fn rewind(&mut self, ride: &Ride) {
        if ride.last != ride.mark {
            self.undo_back_to(ride.mark);
        }
    }

    /// The ride's press is done: it goes on from the step it left.
    fn end_ride(&mut self, mut ride: Ride) {
        ride.last = self.nav.undo_stack.newest_id();
        ride.at = self.nav.cursor_clip();
        self.nav.element_locked = ride.held;
        self.clip_ride = Some(ride);
    }

    /// The held clips let go: the next press on a held clip is a gesture
    /// of its own, even on the same clip held again.
    pub(crate) fn end_clip_ride(&mut self) {
        self.clip_ride = None;
    }

    /// Where the cursor's clip, or its edge, goes from where the ride has
    /// it, one grid step `dir` — and, when that step would carry it over a
    /// neighbour's edge, onto that edge instead, with the words that say
    /// so. In ticks from where the ride began; a move never takes the
    /// set's earliest clip before the song.
    fn next_place(&self, ride: &Ride, dir: i64) -> (i64, Option<String>) {
        let (track, clip) = ride.origin[0];
        let clip_at = |&(t, i): &(usize, usize)| self.nav.tracks.get(t).and_then(|t| t.clips.get(i));
        let Some(c) = clip_at(&ride.origin[0]) else { return (ride.ticks, None) };
        let from = match ride.kind {
            RideKind::Move | RideKind::Edge(Edge::Left) => c.start_tick,
            RideKind::Edge(Edge::Right) => c.end_tick(),
        };
        let at = from + ride.ticks;
        let earliest = ride.origin.iter().filter_map(clip_at).map(|c| c.start_tick).min().unwrap_or(c.start_tick);
        let floor = if ride.kind == RideKind::Move { c.start_tick - earliest } else { 0 };
        let mut to = self.key_place(at, dir);
        if dir < 0 {
            to = to.max(floor);
        }
        let mut met = None;
        let mut stop_at = |edge: i64, words: &dyn Fn() -> String| {
            let between = if dir > 0 { at < edge && edge < to } else { to < edge && edge < at };
            if between {
                to = edge;
                met = Some(words());
            }
        };
        // The playhead and the brace's ends, as the magnet has them: the
        // clip's start or its end on one, or the edge itself.
        let offsets: &[i64] = if ride.kind == RideKind::Move { &[0, c.length_ticks] } else { &[0] };
        for (edge, pull) in self.key_stops(offsets) {
            stop_at(edge, &|| format!("clip {} {}", c.number, pull.words()));
        }
        // Where a neighbour's edge meets the clip's: its start against the
        // clip's end, its end against the clip's start, or the edge itself.
        // Snap off, nothing stops it.
        let lanes = self.lanes_for(ride.audio);
        let on = self.ride_track(&lanes, track, ride.rows).unwrap_or(track);
        if ride.origin.len() == 1 && self.nav.clip_snap {
            for (k, n) in self.nav.tracks[on].clips.iter().enumerate() {
                if (on, k) == (track, clip) {
                    continue;
                }
                let meets = match ride.kind {
                    RideKind::Move => [n.start_tick - c.length_ticks, n.end_tick()],
                    RideKind::Edge(_) => [n.start_tick, n.end_tick()],
                };
                for edge in meets {
                    stop_at(edge, &|| format!("clip {} meets clip {} \u{b7} {} again covers it", c.number, n.number, ride_key(ride.kind, dir)));
                }
            }
        }
        (to - from, met)
    }

    /// Where edge `edge` of a clip is.
    fn edge_tick(&self, (track, clip): (usize, usize), edge: Edge) -> i64 {
        let c = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip));
        c.map_or(0, |c| if edge == Edge::Left { c.start_tick } else { c.end_tick() })
    }

    /// The ride's clips laid where it has them now, from the song as it
    /// began, selected and held there. Answers what the bottom bar says,
    /// or why not.
    fn lay_ride(&mut self, ride: &Ride, lanes: &[usize]) -> Result<String, Option<String>> {
        if (ride.ticks, ride.rows) == (0, 0) {
            self.reselect(ride);
            return Ok(self.landed_words("moved to", ride.origin.len(), ride.origin[0], "", false));
        }
        let landings = self.shifted_landings(&ride.origin, ride.ticks, ride.rows, lanes).map_err(Some)?;
        let landed = self.land_clips(&ride.origin, landings, None, "move clip")?;
        self.select_landed(&landed.at);
        Ok(self.landed_words("moved to", landed.at.len(), landed.at[0], &landed.cover.done_words(), ride.rows != 0))
    }

    /// The ride's clips selected where they began.
    fn reselect(&mut self, ride: &Ride) {
        self.select_landed(&ride.origin);
    }

    /// The landings of the clips at `from` moved `ticks` along and `rows`
    /// down `lanes` — the rows they may move among — or why they cannot
    /// go: one would leave the lanes.
    pub(crate) fn shifted_landings(&self, from: &[(usize, usize)], ticks: i64, rows: i64, lanes: &[usize]) -> Result<Vec<Landing>, String> {
        from.iter()
            .map(|&(t, c)| {
                let mut clip = self.nav.tracks.get(t).and_then(|track| track.clips.get(c)).cloned().ok_or("no clip there")?;
                clip.start_tick += ticks;
                let track = self.ride_track(lanes, t, rows).ok_or("no track there \u{b7} the clips stay")?;
                Ok(Landing { track, clip })
            })
            .collect()
    }

    /// Track `track` moved `rows` down `lanes`.
    pub(crate) fn ride_track(&self, lanes: &[usize], track: usize, rows: i64) -> Option<usize> {
        if rows == 0 {
            return Some(track);
        }
        let at = super::clip_clipboard::lane_row(lanes, track)? as i64 + rows;
        usize::try_from(at).ok().and_then(|at| lanes.get(at).copied())
    }

    /// The rows J and K move a clip among: the tracks shown that take a
    /// recording, or a clip of notes, so a bus, a group or a track of the
    /// other kind is stepped over rather than refused.
    fn lanes_for(&self, audio: bool) -> Vec<usize> {
        (0..self.nav.tracks.len())
            .filter(|&i| !self.nav.is_folded_away(i))
            .filter(|&i| {
                let t = &self.nav.tracks[i];
                clipless(t).is_none() && kind_refusal(t, audio).is_none()
            })
            .collect()
    }
}

/// The key that takes a ride of `kind` on, `dir`, as the bottom bar names it.
fn ride_key(kind: RideKind, dir: i64) -> &'static str {
    match (kind, dir > 0) {
        (RideKind::Move, true) => "l",
        (RideKind::Move, false) => "h",
        (RideKind::Edge(Edge::Right), true) => "L",
        (RideKind::Edge(Edge::Right), false) => "H",
        (RideKind::Edge(Edge::Left), true) => "ctrl+l",
        (RideKind::Edge(Edge::Left), false) => "ctrl+h",
    }
}
