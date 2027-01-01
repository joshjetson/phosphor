//! Linked clips: one clip in several places — `D` or `Y` on a held clip.
//!
//! Every clip in a group carries the same [`Clip::link`] id and holds the
//! same music: notes, hidden notes, controllers, loop, groove and length. Where each
//! copy sits is its own. The engine never hears of a link — each copy is an
//! ordinary clip with its own events — so a link is kept true here, on the
//! edit side: an edit to one copy is spread to the rest by
//! [`NavState::spread_link`] before its undo step is taken, so one `u` puts
//! every copy back, on however many tracks.
//!
//! A group down to one clip — its copies deleted, cut by the loop brace, or
//! unlinked — is a clip of its own. Nothing goes round clearing its id: it
//! is simply never counted as linked, drawn as linked or saved as linked,
//! which keeps every road that deletes or absorbs a clip free of link
//! bookkeeping.

use std::sync::atomic::{AtomicU32, Ordering};

use super::undo::UndoScope;
use super::{Clip, NavState, TrackState};

impl Clip {
    /// Whether two clips hold the same music: what linked copies share.
    #[must_use]
    pub fn same_content(&self, other: &Self) -> bool {
        self.length_ticks == other.length_ticks
            && self.loop_ticks == other.loop_ticks
            && self.notes == other.notes
            && self.hidden_notes == other.hidden_notes
            && self.controls == other.controls
            && self.groove == other.groove
            && self.pattern == other.pattern
    }

    /// Take `source`'s music, keeping this clip's place, number and link.
    pub fn take_content(&mut self, source: &Self) {
        self.length_ticks = source.length_ticks;
        self.width = source.width;
        self.has_content = source.has_content;
        self.loop_ticks = source.loop_ticks;
        self.notes.clone_from(&source.notes);
        self.hidden_notes.clone_from(&source.hidden_notes);
        self.controls.clone_from(&source.controls);
        self.groove = source.groove;
        self.pattern.clone_from(&source.pattern);
    }
}

/// How many clips hold each link id, counted once — for a frame's drawing
/// or a save, which ask it of every clip.
#[derive(Debug, Default)]
pub struct LinkCensus {
    /// `(id, clips holding it)`, sorted by id.
    sizes: Vec<(u32, usize)>,
}

impl LinkCensus {
    /// One pass over every clip in the song. A frame draws every clip
    /// anyway; this is one more pass of the same length, so a clip's
    /// question is then a binary search rather than another walk.
    #[must_use]
    pub fn of(tracks: &[TrackState]) -> Self {
        let mut ids: Vec<u32> = tracks.iter().flat_map(|t| &t.clips).filter_map(|c| c.link).collect();
        ids.sort_unstable();
        let mut sizes: Vec<(u32, usize)> = Vec::new();
        for id in ids {
            match sizes.last_mut() {
                Some((last, n)) if *last == id => *n += 1,
                _ => sizes.push((id, 1)),
            }
        }
        Self { sizes }
    }

    /// How many clips are in this clip's group, itself included: one or
    /// none for a clip of its own.
    #[must_use]
    pub fn size(&self, clip: &Clip) -> usize {
        clip.link
            .and_then(|id| self.sizes.binary_search_by_key(&id, |&(i, _)| i).ok())
            .map_or(0, |at| self.sizes[at].1)
    }

    /// The id a clip is saved and drawn with: its link when it has a copy
    /// somewhere, else none.
    #[must_use]
    pub fn live(&self, clip: &Clip) -> Option<u32> {
        clip.link.filter(|_| self.size(clip) > 1)
    }
}

/// The letters a group is drawn with, `≡A` on each copy: A to Z, then AA,
/// AB and on, the way spreadsheet columns go, so no two groups share them.
#[must_use]
pub fn letters(id: u32) -> String {
    let mut n = id.max(1);
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    out.iter().rev().collect()
}

/// How wide a message may be: whole beside the mode tag on the smallest
/// screen.
const MESSAGE_ROOM: usize = 44;

/// Words built around a track's name, the name cut short — with an
/// ellipsis — so the whole fits [`MESSAGE_ROOM`].
#[must_use]
pub fn fit_name(name: &str, words: impl Fn(&str) -> String) -> String {
    let room = MESSAGE_ROOM.saturating_sub(words("").chars().count()).max(1);
    words(&super::elide_right(name, room))
}

/// The last id handed out. Never reused while the app runs: a group whose
/// copies were all deleted can come back with undo, and must not come back
/// into a newer group that took its id.
static LAST_ID: AtomicU32 = AtomicU32::new(0);

/// A linked yank: what `Y` remembers so that `p` or `P` can lay down a
/// copy of the clip that is linked to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkedYank {
    /// The group the clip was in, if it was linked already.
    pub link: Option<u32>,
    /// The clip, by where it was: its track's mixer id and its start. A
    /// clip not yet linked has no other name, and no two clips on a track
    /// start on the same tick.
    pub track_id: usize,
    pub start_tick: i64,
}

/// Where a linked copy being laid down gets its music: a clip of the group
/// (`source`), and the group's id — new when `source` is joining one only
/// now, in which case it takes the id too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkPaste {
    pub source: (usize, usize),
    pub id: u32,
    pub fresh: bool,
}

/// A linked clip a take may land on: where it is, its number, and the
/// frozen track under one of its copies, if one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedClip {
    span: (i64, i64),
    number: usize,
    frozen: Option<String>,
}

/// What a take that landed as a clip of its own over a linked clip says:
/// the first of `linked` inside the take's `span` left its group, because
/// the take ran past it or a copy of it is frozen. `None` when it reached
/// no linked clip.
#[must_use]
pub fn take_left_words(linked: &[LinkedClip], (start, end): (i64, i64)) -> Option<String> {
    let clip = linked.iter().find(|l| l.span.0 < end && start < l.span.1)?;
    let number = clip.number;
    Some(match &clip.frozen {
        Some(name) => fit_name(name, |n| format!("clip {number} is its own now \u{b7} '{n}' is frozen")),
        None => format!("clip {number} is its own now \u{b7} the take ran past it"),
    })
}

/// Why an edit that changes a group's length or place cannot be made to
/// every copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkBlock {
    /// A copy is on a frozen track, named.
    Frozen(String),
    /// Clip `clip` on `track` is where a copy would go.
    InTheWay { clip: usize, track: String },
    /// Clip `clip` on `track` would start before the song does.
    AtStart { clip: usize, track: String },
}

impl LinkBlock {
    /// The refusal in words, `verb` being what was refused.
    #[must_use]
    pub fn words(&self, verb: &str) -> String {
        match self {
            Self::Frozen(name) => fit_name(name, crate::freeze::frozen_words),
            Self::InTheWay { clip, track } => {
                fit_name(track, |t| format!("clip {clip} on {t} in the way \u{b7} can't {verb}"))
            }
            Self::AtStart { clip, track } => fit_name(track, |t| format!("clip {clip} on {t} hits bar 1 \u{b7} can't {verb}")),
        }
    }
}

impl NavState {
    /// The other clips linked to the clip at `(track_idx, clip_idx)`, as
    /// `(track, clip)` positions — none for a clip of its own. A walk of
    /// the song's clips, taken once per edit: the undo step the edit takes
    /// copies at least as many.
    #[must_use]
    pub fn link_copies(&self, track_idx: usize, clip_idx: usize) -> Vec<(usize, usize)> {
        let Some(id) = self.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).and_then(|c| c.link) else {
            return Vec::new();
        };
        self.tracks
            .iter()
            .enumerate()
            .flat_map(|(t, track)| track.clips.iter().enumerate().map(move |(c, clip)| (t, c, clip)))
            .filter(|&(t, c, clip)| clip.link == Some(id) && (t, c) != (track_idx, clip_idx))
            .map(|(t, c, _)| (t, c))
            .collect()
    }

    /// What an edit to this clip's music has to capture for undo: its
    /// track's clips, or every track's when a copy lives on another — the
    /// song-wide slice the loop brace's scissors take, so one `u` puts back
    /// every copy at once.
    #[must_use]
    pub fn clip_edit_scope(&self, track_idx: usize, clip_idx: usize) -> UndoScope {
        if self.link_copies(track_idx, clip_idx).iter().any(|&(t, _)| t != track_idx) {
            UndoScope::Song
        } else {
            UndoScope::TrackClips { track_idx }
        }
    }

    /// Give every copy of this clip its music, after an edit to it. Returns
    /// the copies, for the caller to send to the engine. The one road an
    /// edit reaches the rest of a group by.
    pub fn spread_link(&mut self, track_idx: usize, clip_idx: usize) -> Vec<(usize, usize)> {
        let copies = self.link_copies(track_idx, clip_idx);
        if copies.is_empty() {
            return copies;
        }
        let source = self.tracks[track_idx].clips[clip_idx].clone();
        for &(t, c) in &copies {
            self.tracks[t].clips[c].take_content(&source);
        }
        copies
    }

    /// The first track frozen under a copy of this clip: an edit to the
    /// clip would change music its frozen audio goes on playing.
    #[must_use]
    pub fn frozen_copy(&self, track_idx: usize, clip_idx: usize) -> Option<&str> {
        self.link_copies(track_idx, clip_idx)
            .into_iter()
            .map(|(t, _)| &self.tracks[t])
            .find(|t| t.frozen.is_some())
            .map(|t| t.name.as_str())
    }

    /// Whether every copy of this clip can move its start by `shift` and be
    /// `length` long — a trim or a stretch made to one, made to all —
    /// without starting before the song or running into a clip that is not
    /// moving with it. The first copy that cannot is the answer.
    pub fn link_room(&self, track_idx: usize, clip_idx: usize, shift: i64, length: i64) -> Result<(), LinkBlock> {
        if let Some(name) = self.frozen_copy(track_idx, clip_idx) {
            return Err(LinkBlock::Frozen(name.to_string()));
        }
        let mut members = self.link_copies(track_idx, clip_idx);
        if members.is_empty() {
            return Ok(());
        }
        members.push((track_idx, clip_idx));
        let span = |t: usize, c: usize| {
            let clip = &self.tracks[t].clips[c];
            if members.contains(&(t, c)) {
                (clip.start_tick + shift, clip.start_tick + shift + length)
            } else {
                (clip.start_tick, clip.start_tick + clip.length_ticks)
            }
        };
        for &(t, c) in &members {
            let track = &self.tracks[t];
            let (start, end) = span(t, c);
            if start < 0 {
                return Err(LinkBlock::AtStart { clip: track.clips[c].number, track: track.name.clone() });
            }
            let hit = (0..track.clips.len()).filter(|&k| k != c).find(|&k| {
                let (s, e) = span(t, k);
                s < end && start < e
            });
            if let Some(k) = hit {
                return Err(LinkBlock::InTheWay { clip: track.clips[k].number, track: track.name.clone() });
            }
        }
        Ok(())
    }

    /// The linked clip a take on this track lands wholly inside — its
    /// index, its span and its group — when an overdub there can be the
    /// group's. A take that reaches past it, or one whose copies include a
    /// frozen track, leaves the clip a clip of its own; the take lands
    /// either way. The span lets the caller check the take absorbed only
    /// that clip.
    #[must_use]
    pub(super) fn take_into_link(&self, track_idx: usize, start: i64, end: i64) -> Option<(usize, (i64, i64), u32)> {
        let clips = &self.tracks.get(track_idx)?.clips;
        let c = clips.iter().position(|c| c.start_tick <= start && end <= c.start_tick + c.length_ticks)?;
        let clip = &clips[c];
        let id = LinkCensus::of(&self.tracks).live(clip)?;
        self.frozen_copy(track_idx, c).is_none().then_some((c, (clip.start_tick, clip.length_ticks), id))
    }

    /// The linked clips on this track, as a take landing on them sees them.
    #[must_use]
    pub(super) fn linked_on(&self, track_idx: usize) -> Vec<LinkedClip> {
        let census = LinkCensus::of(&self.tracks);
        let Some(track) = self.tracks.get(track_idx) else { return Vec::new() };
        (0..track.clips.len())
            .filter(|&c| census.live(&track.clips[c]).is_some())
            .map(|c| {
                let clip = &track.clips[c];
                LinkedClip {
                    span: (clip.start_tick, clip.start_tick + clip.length_ticks),
                    number: clip.number,
                    frozen: self.frozen_copy(track_idx, c).map(str::to_string),
                }
            })
            .collect()
    }

    /// Move every copy of this clip — not the clip itself — by `shift`
    /// ticks: the other half of a trim at the front, whose music moves with
    /// the edge.
    pub fn shift_copies(&mut self, track_idx: usize, clip_idx: usize, shift: i64) {
        for (t, c) in self.link_copies(track_idx, clip_idx) {
            self.tracks[t].clips[c].start_tick += shift;
        }
    }

    /// An id no group has had while the app has run.
    #[must_use]
    pub fn fresh_link_id(&self) -> u32 {
        let highest = self.tracks.iter().flat_map(|t| &t.clips).filter_map(|c| c.link).max().unwrap_or(0);
        LAST_ID.fetch_max(highest, Ordering::Relaxed);
        LAST_ID.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Where a linked copy of `yank` gets its music and its group: the
    /// clip it was yanked from, while that is still in the group it was in
    /// — else any clip left in that group. `None` when both are gone.
    #[must_use]
    pub fn link_paste(&self, yank: &LinkedYank) -> Option<LinkPaste> {
        let yanked = self.tracks.iter().position(|t| t.mixer_id == Some(yank.track_id)).and_then(|t| {
            let c = self.tracks[t].clips.iter().position(|c| c.start_tick == yank.start_tick && c.audio.is_none())?;
            let link = self.tracks[t].clips[c].link;
            (yank.link.is_none() || link == yank.link).then_some(((t, c), link))
        });
        if let Some((source, link)) = yanked {
            return Some(LinkPaste { source, id: link.unwrap_or_else(|| self.fresh_link_id()), fresh: link.is_none() });
        }
        let id = yank.link?;
        let source = self.tracks.iter().enumerate().find_map(|(t, track)| {
            track.clips.iter().position(|clip| clip.link == Some(id)).map(|c| (t, c))
        })?;
        Some(LinkPaste { source, id, fresh: false })
    }

    /// How many clips in the song are linked to another: what an arranging
    /// move compares before and after, to say when it cut a link.
    #[must_use]
    pub fn linked_clip_count(&self) -> usize {
        let census = LinkCensus::of(&self.tracks);
        self.tracks.iter().flat_map(|t| &t.clips).filter(|c| census.live(c).is_some()).count()
    }

    /// Take every clip on this track out of its group — before something
    /// rewrites the track's music in a way its copies elsewhere should not
    /// follow. Returns how many left.
    pub fn unlink_track(&mut self, track_idx: usize) -> usize {
        let census = LinkCensus::of(&self.tracks);
        let Some(track) = self.tracks.get_mut(track_idx) else { return 0 };
        let mut count = 0;
        for clip in &mut track.clips {
            if census.live(clip).is_some() {
                count += 1;
            }
            clip.link = None;
        }
        count
    }

    /// `J`/`K` keeps links: on a track whose clips in `start..end` each lie
    /// wholly inside one of the two sections being swapped, and one of
    /// which is linked, those clips are lifted out whole and moved, rather
    /// than cut into notes and pasted as new clips. Returns them, already at
    /// their new places, for [`Self::land_swapped`] once the rest of the
    /// song has been swapped.
    pub(super) fn lift_for_swap(&mut self, (start, middle, end): (i64, i64, i64)) -> Vec<(usize, Vec<Clip>)> {
        let census = LinkCensus::of(&self.tracks);
        let mut lifted = Vec::new();
        for (index, track) in self.tracks.iter_mut().enumerate() {
            let touches = |c: &Clip| c.start_tick < end && start < c.start_tick + c.length_ticks;
            let inside = |c: &Clip, a: i64, b: i64| c.start_tick >= a && c.start_tick + c.length_ticks <= b;
            let clean = track
                .clips
                .iter()
                .filter(|c| touches(c))
                .all(|c| inside(c, start, middle) || inside(c, middle, end));
            if !clean || !track.clips.iter().any(|c| touches(c) && census.live(c).is_some()) {
                continue;
            }
            let (mut moving, kept): (Vec<Clip>, Vec<Clip>) = std::mem::take(&mut track.clips).into_iter().partition(touches);
            track.clips = kept;
            for clip in &mut moving {
                clip.start_tick += if clip.start_tick < middle { end - middle } else { start - middle };
            }
            lifted.push((index, moving));
        }
        lifted
    }

    /// Put back what [`Self::lift_for_swap`] lifted, in start order, and
    /// add its tracks to `touched`.
    pub(super) fn land_swapped(&mut self, lifted: Vec<(usize, Vec<Clip>)>, touched: &mut Vec<usize>) {
        for (index, clips) in lifted {
            let track = &mut self.tracks[index];
            track.clips.extend(clips);
            track.order_clips();
            if !touched.contains(&index) {
                touched.push(index);
            }
        }
    }
}

/// A song just read from a file: a copy whose music differs from its
/// group's first copy — a file edited by hand — is a clip of its own, and
/// so is a recording, which cannot link. Groups of one are cleared.
pub fn verify(tracks: &mut [TrackState]) {
    let mut first: Vec<(u32, Clip)> = Vec::new();
    for clip in tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
        let Some(id) = clip.link else { continue };
        if clip.audio.is_some() {
            clip.link = None;
        } else if let Some((_, model)) = first.iter().find(|(i, _)| *i == id) {
            if !clip.same_content(model) {
                clip.link = None;
            }
        } else {
            first.push((id, clip.clone()));
        }
    }
    // What is left, numbered 1, 2, 3 in the order the song meets them, so
    // a song's groups read A, B, C however long the app that saved it ran;
    // ids handed out from here on start past them.
    let census = LinkCensus::of(tracks);
    let mut order: Vec<u32> = Vec::new();
    for clip in tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
        clip.link = census.live(clip).map(|id| {
            let at = order.iter().position(|&o| o == id).unwrap_or_else(|| {
                order.push(id);
                order.len() - 1
            });
            at as u32 + 1
        });
    }
    LAST_ID.fetch_max(order.len() as u32, Ordering::Relaxed);
}

#[cfg(test)]
#[path = "clip_link_tests.rs"]
mod tests;
