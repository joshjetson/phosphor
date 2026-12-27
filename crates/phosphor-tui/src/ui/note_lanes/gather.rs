//! What the lanes show: which tracks get a lane, and the notes coming down
//! each one in the bar ahead of the playhead.
//!
//! The work is bounded whatever the song: at most [`MAX_LANES`] tracks, a
//! look at each one's clips, and for each clip in the window two binary
//! searches of its notes in start order (see [`NoteOrder`]) and the notes
//! between them, stopping at [`MAX_NOTES`]. The order is sorted once per
//! edit, not per frame, and the notes land in a buffer sized once.

use std::cell::{Cell, RefCell};

use phosphor_app::state::note_order::NoteOrder;
use phosphor_app::state::{Clip, NavState, TrackState};
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::TransportSnapshot;

/// The most lanes the box has room for: a four-letter label and a gap
/// each, across its width.
pub(super) const MAX_LANES: usize = 5;

/// The most notes one frame draws. A dense bar of five busy tracks is well
/// under it; past it the rest of the bar is left out rather than slowing
/// the screen — a Pi over SSH keeps its frame rate.
pub(super) const MAX_NOTES: usize = 384;

/// How far behind the playhead notes are still gathered, in seconds: long
/// enough for a lane's label to finish lighting and fading after a short
/// note (see `super::label_level`).
const BEHIND_SECS: f64 = 0.25;

/// A track's lane.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Lane {
    pub track: usize,
    pub label: [char; 4],
    pub colour_index: usize,
    /// Whether the track is heard — not muted, not left out by a solo. A
    /// lane that is not draws its notes faded and never lights.
    pub heard: bool,
    /// Whether the keys play this track and some are held now.
    pub live: bool,
}

/// The lanes, left to right in track order.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Lanes {
    pub list: [Lane; MAX_LANES],
    pub count: usize,
}

impl Lanes {
    pub(super) fn as_slice(&self) -> &[Lane] {
        &self.list[..self.count]
    }
}

/// A note in a lane, placed against the playhead.
#[derive(Debug, Clone, Copy)]
pub(super) struct LaneNote {
    pub lane: usize,
    /// Ticks from the playhead to the note's start and end: negative once
    /// the playhead has passed them.
    pub from: i64,
    pub to: i64,
    /// For a note the playhead has reached: how long ago it began and how
    /// long it lasts, in milliseconds of the song's tempo.
    pub since_ms: f32,
    pub length_ms: f32,
}

impl LaneNote {
    /// Whether the note is sounding at the playhead.
    pub(super) fn sounding(&self) -> bool {
        self.from <= 0 && self.to > 0
    }
}

/// The stretch of song the lanes show.
#[derive(Debug, Clone, Copy)]
pub(super) struct Window {
    /// The playhead.
    pub at: i64,
    /// Ticks ahead of it: the bar it is in, as long as that bar is.
    pub ahead: i64,
    /// Ticks behind it still gathered.
    pub behind: i64,
}

impl Window {
    pub(super) fn of(tempo: &TempoMap, at: i64) -> Self {
        let bar = tempo.bar_at(at);
        let ahead = (tempo.bar_start(bar + 1) - tempo.bar_start(bar)).max(1);
        let behind = (at - tempo.tick_at_seconds(tempo.seconds_at(at) - BEHIND_SECS)).max(1);
        Self { at, ahead, behind }
    }

    /// The song stretches the window covers, each with what is added to a
    /// tick in it to place it on the road: the window itself, cut at the
    /// loop's end when the transport loops, and the loop's start after it,
    /// so the notes after the wrap come down behind the ones before it.
    fn spans(self, snap: &TransportSnapshot) -> ([(i64, i64, i64); 2], usize) {
        let (from, to) = (self.at - self.behind, self.at + self.ahead);
        let (start, end) = (snap.loop_start_ticks, snap.loop_end_ticks);
        if snap.looping && end > start && (start..end).contains(&self.at) && to > end {
            ([(from, end, 0), (start, start + (to - end), end - start)], 2)
        } else {
            ([(from, to, 0), (0, 0, 0)], 1)
        }
    }
}

/// Whether a track can have a lane: one that plays notes.
fn has_notes(track: &TrackState) -> bool {
    !track.is_audio() && !track.is_bus() && !track.is_group()
}

/// Whether any clip of notes on `track` reaches into the window. A look at
/// each clip's two ends, never its notes: the outward search below asks it
/// of each track until five lanes are found, so a frame's cost is the
/// song's clip count in compares — hundreds at most.
fn plays_in(track: &TrackState, window: Window, snap: &TransportSnapshot) -> bool {
    let (spans, n) = window.spans(snap);
    track.clips.iter().filter(|c| c.audio.is_none() && !c.notes.is_empty()).any(|c| {
        spans[..n].iter().any(|&(from, to, _)| c.start_tick < to && c.start_tick + c.length_ticks > from)
    })
}

/// A lane's label: the track's name in four capitals, its number kept when
/// it ends in one — `Synth 2` is `SYN2`, so two synths read apart.
pub(super) fn label(name: &str) -> [char; 4] {
    let mut out = [' '; 4];
    let alnum = || name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase());
    let total = alnum().count();
    let digits = name.chars().rev().take_while(char::is_ascii_digit).count().min(2);
    let head = if total <= 4 { 4 } else { 4 - digits };
    for (slot, c) in out.iter_mut().zip(alnum().take(head)) {
        *slot = c;
    }
    for (slot, c) in out[head..].iter_mut().zip(alnum().skip(total - digits)) {
        *slot = c;
    }
    out
}

/// The lanes: the open clip's track always, the track the keys play while
/// keys are held, then the tracks with notes in the window nearest the open
/// one, up to [`MAX_LANES`], laid out in track order.
pub(super) fn lanes(nav: &NavState, snap: &TransportSnapshot, window: Window, live: bool) -> Lanes {
    let mut out = Lanes::default();
    let tracks = &nav.tracks;
    let Some(open) = nav.clip_view_target.map(|(t, _)| t).filter(|&t| t < tracks.len()) else { return out };
    let mut picked = [usize::MAX; MAX_LANES];
    let mut count = 0;
    let mut pick = |i: usize, count: &mut usize| {
        if *count < MAX_LANES && !picked[..*count].contains(&i) {
            picked[*count] = i;
            *count += 1;
        }
    };
    pick(open, &mut count);
    let keys_track = tracks.iter().position(|t| t.is_midi_target() && has_notes(t));
    if let Some(k) = keys_track.filter(|_| live) {
        pick(k, &mut count);
    }
    // Outward from the open track, a step each side at a time.
    for step in 1..tracks.len() {
        for i in [open.checked_sub(step), Some(open + step)].into_iter().flatten() {
            if tracks.get(i).is_some_and(|t| has_notes(t) && plays_in(t, window, snap)) {
                pick(i, &mut count);
            }
        }
        if count == MAX_LANES {
            break;
        }
    }
    picked[..count].sort_unstable();
    for (slot, &i) in out.list.iter_mut().zip(&picked[..count]) {
        let t = &tracks[i];
        *slot = Lane {
            track: i,
            label: label(&t.name),
            colour_index: t.color_index,
            heard: phosphor_app::state::groups::heard(tracks, i),
            live: live && Some(i) == keys_track,
        };
    }
    out.count = count;
    out
}

// ── The notes, in start order, cached ──

/// Which clip, as it stands, an order was sorted for: the clip's place in
/// memory, its notes' buffer and count, and the song's edit id, which moves
/// with every edit, undo and redo — so a note moved, added or taken away
/// sorts again, and a frame with nothing changed sorts nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    clip: usize,
    notes: usize,
    len: usize,
    edit: u64,
}

/// Enough orders for every lane's clips in a window, with room over.
const KEPT: usize = 16;

thread_local! {
    static ORDERS: RefCell<Vec<(Key, NoteOrder)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// How many sorts this thread has done: a test proves frames that
    /// change nothing sort nothing.
    static SORTS: Cell<usize> = const { Cell::new(0) };
}

/// Sorts done on this thread so far.
#[cfg(test)]
pub(super) fn sorts() -> usize {
    SORTS.with(Cell::get)
}

/// `f` with `clip`'s notes in start order — sorted when the clip has
/// changed since it was last asked about, else as it was.
pub(crate) fn with_order<R>(nav: &NavState, clip: &Clip, f: impl FnOnce(&NoteOrder) -> R) -> R {
    let key = Key {
        clip: std::ptr::from_ref(clip) as usize,
        notes: clip.notes.as_ptr() as usize,
        len: clip.notes.len(),
        edit: nav.undo_stack.edit_id(),
    };
    ORDERS.with(|cell| {
        let mut kept = cell.borrow_mut();
        let slot = match kept.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                let i = if kept.len() < KEPT {
                    kept.push((key, NoteOrder::default()));
                    kept.len() - 1
                } else {
                    // The oldest goes, round the ring.
                    NEXT.with(|n| {
                        let i = n.get() % KEPT;
                        n.set(i + 1);
                        i
                    })
                };
                kept[i].0 = key;
                kept[i].1.rebuild(&clip.notes);
                #[cfg(test)]
                SORTS.with(|n| n.set(n.get() + 1));
                i
            }
        };
        f(&kept[slot].1)
    })
}

thread_local! {
    /// The frame's notes: sized once, refilled each frame.
    static NOTES: RefCell<Vec<LaneNote>> = RefCell::new(Vec::with_capacity(MAX_NOTES));
}

/// `f` with the notes of `lanes` in `window`, gathered into the frame's
/// buffer.
pub(super) fn with_notes<R>(
    nav: &NavState,
    snap: &TransportSnapshot,
    lanes: &Lanes,
    window: Window,
    f: impl FnOnce(&[LaneNote]) -> R,
) -> R {
    NOTES.with(|cell| {
        let mut out = cell.borrow_mut();
        out.clear();
        let (spans, n) = window.spans(snap);
        let now = nav.tempo.seconds_at(window.at);
        'lanes: for (lane, l) in lanes.as_slice().iter().enumerate() {
            for clip in nav.tracks[l.track].clips.iter().filter(|c| c.audio.is_none() && !c.notes.is_empty()) {
                for &(from, to, offset) in &spans[..n] {
                    if !gather_clip(nav, clip, lane, (from, to, offset), window, now, &mut out) {
                        break 'lanes;
                    }
                }
            }
        }
        f(&out)
    })
}

/// The most times round a looped clip's loop one window walks: a loop a
/// beat long is four in a bar of 4/4, and a loop of a few ticks — which
/// nobody plays — cannot make the frame walk thousands.
const MAX_ROUNDS: i64 = 32;

/// `clip`'s notes in the song stretch `from..to`, placed with `offset`,
/// into `out`. Answers false once `out` is full.
fn gather_clip(
    nav: &NavState,
    clip: &Clip,
    lane: usize,
    (from, to, offset): (i64, i64, i64),
    window: Window,
    now: f64,
    out: &mut Vec<LaneNote>,
) -> bool {
    let end = clip.start_tick + clip.length_ticks;
    if clip.start_tick >= to || end <= from {
        return true;
    }
    let period = clip.content_ticks().max(1);
    let looped = clip.loop_ticks.is_some();
    let first_round = ((from - clip.start_tick).max(0)) / period;
    with_order(nav, clip, |order| {
        for round in first_round..first_round + MAX_ROUNDS {
            let round_start = clip.start_tick + round * period;
            if round_start >= to.min(end) {
                break;
            }
            let (lo, hi) = (from - round_start, (to - round_start).min(period));
            for i in order.sounding_in(&clip.notes, lo, hi) {
                let n = &clip.notes[i];
                if n.muted || (looped && !(0..period).contains(&n.start_tick)) {
                    continue;
                }
                let start = round_start + n.start_tick;
                // Cut where the clip plays it to: the loop's end, the
                // clip's end, and the transport loop's end.
                let mut length = n.duration_ticks.min(end - start);
                if looped {
                    length = length.min(period - n.start_tick);
                }
                let stop = (start + length).min(to.max(start + 1));
                if start >= to || stop <= from {
                    continue;
                }
                if out.len() == MAX_NOTES {
                    return false;
                }
                let begun = offset == 0 && start <= window.at;
                let (since_ms, length_ms) = if begun {
                    let s = nav.tempo.seconds_at(start);
                    (((now - s) * 1000.0) as f32, ((nav.tempo.seconds_at(stop) - s) * 1000.0) as f32)
                } else {
                    (0.0, 0.0)
                };
                out.push(LaneNote {
                    lane,
                    from: start + offset - window.at,
                    to: stop + offset - window.at,
                    since_ms,
                    length_ms,
                });
            }
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_keep_a_track_number() {
        assert_eq!(label("Synth 2"), ['S', 'Y', 'N', '2']);
        assert_eq!(label("Drums"), ['D', 'R', 'U', 'M']);
        assert_eq!(label("FX"), ['F', 'X', ' ', ' ']);
        assert_eq!(label("Pad 12"), ['P', 'A', '1', '2']);
        assert_eq!(label("A1"), ['A', '1', ' ', ' ']);
    }
}
