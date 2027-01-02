//! Joining clips: several clips on one track made one, as Logic's Join and
//! Ableton's Consolidate make them (`g` on the lanes, "join clips" on the
//! menu of several selected).
//!
//! The clip made runs from the first one's start to the last one's end,
//! and plays what they played, where they played it: the stretches between
//! them are silence in it, as they were on the lane. Clips of notes are
//! joined here, at once — through [`super::clip_union`], the one road a
//! take and a paste take too. Each clip's repeats are laid out and its
//! notes are cut at its own end, as the clip end cut them when they played;
//! a groove they all share stays the new clip's groove, and clips that
//! swing differently are written in as heard. A pattern clip's notes stay
//! as notes, as a print leaves them, and a linked copy joined leaves its
//! group: the join is this place's, the other copies keep their link.
//! What a clip's edge hid inside the new clip's span was never heard, and
//! is not brought into it, where a later stretch would give it back.
//!
//! Recordings are joined by rendering what they play into one new
//! recording — gain, fades, takes and stretching printed in — on a thread
//! of the front end's, through the bounce's render (see
//! `crate::bounce::Purpose::Join`).
//!
//! Refused in words: fewer than two clips, clips on two tracks, notes with
//! a recording, and a clip left out between the ones picked, which the new
//! clip would have to cover.

use super::{Clip, NavState};

/// What a join is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinKind {
    Notes,
    Audio,
}

/// A join that can go ahead: the track, the clips picked on it in song
/// order, and what they hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinPlan {
    pub track: usize,
    pub clips: Vec<usize>,
    pub kind: JoinKind,
}

/// What the status bar says when fewer than two clips are picked.
pub const PICK_TWO: &str = "select two or more clips to join \u{00b7} H/L widens the selection";

impl NavState {
    /// Whether `picked` — `(track, clip)` pairs — can be joined, and how;
    /// why not, in words.
    pub fn join_plan(&self, picked: &[(usize, usize)]) -> Result<JoinPlan, String> {
        let Some(&(track, _)) = picked.first() else { return Err(PICK_TWO.into()) };
        if picked.iter().any(|&(t, _)| t != track) {
            return Err("join works on one track \u{00b7} select clips on one track".into());
        }
        let clips_of = &self.tracks.get(track).ok_or("no track here")?.clips;
        let mut clips: Vec<usize> = picked.iter().map(|&(_, c)| c).filter(|&c| c < clips_of.len()).collect();
        clips.sort_unstable();
        clips.dedup();
        if clips.len() < 2 {
            return Err(PICK_TWO.into());
        }
        let audio = clips.iter().filter(|&&c| clips_of[c].audio.is_some()).count();
        let kind = match audio {
            0 => JoinKind::Notes,
            n if n == clips.len() => JoinKind::Audio,
            _ => return Err("notes and recordings don't join \u{00b7} select one kind".into()),
        };
        // Clips never overlap and are kept in song order, so the ones
        // between the first and the last picked are the ones whose places
        // in the list fall between theirs.
        let (first, last) = (clips[0], clips[clips.len() - 1]);
        if let Some(left_out) = (first..=last).find(|c| !clips.contains(c)) {
            let n = clips_of[left_out].number;
            return Err(format!("clip {n} sits between them \u{00b7} select it too (L) or move it"));
        }
        // A crossfade with a clip left out cannot be printed: rendered
        // alone, the joined clips would fade against nothing, and the clip
        // beside them would lose the audio it crossed into.
        if kind == JoinKind::Audio {
            let crosses = |c: &Clip| c.audio.as_ref().is_some_and(|a| a.fades.cross && a.fades.fade_in.is_on());
            let (head, tail) = (&clips_of[first], &clips_of[last]);
            let before = first.checked_sub(1).map(|i| &clips_of[i]).filter(|b| b.end_tick() == head.start_tick && crosses(head));
            let after = clips_of.get(last + 1).filter(|a| a.start_tick == tail.end_tick() && crosses(a));
            if let Some((other, with)) = before.map(|b| (b, head)).or(after.map(|a| (a, tail))) {
                return Err(format!(
                    "clip {} crossfades with clip {} \u{00b7} select it too, or take the crossfade off (f)",
                    with.number, other.number
                ));
            }
        }
        Ok(JoinPlan { track, clips, kind })
    }

    /// Join `clips` — clips of notes on track `track`, in song order, with
    /// nothing between them — into one. Answers the joined clip's place in
    /// the track's list. The caller has the undo step and the engine.
    pub fn join_note_clips(&mut self, track: usize, clips: &[usize]) -> Option<usize> {
        let map = std::sync::Arc::clone(&self.tempo);
        let list = &mut self.tracks.get_mut(track)?.clips;
        let mut parts: Vec<Clip> = clips.iter().filter_map(|&c| list.get(c).cloned()).collect();
        let (start, end) = (parts.first()?.start_tick, parts.iter().map(Clip::end_tick).max()?);
        let groove = super::clip_union::Union::shared_groove(parts.iter());
        // In ticks from the new clip's start.
        let outside = |at: i64| at < 0 || at >= end - start;
        let mut union = super::clip_union::Union::default();
        for part in &mut parts {
            part.unroll();
            let (shift, len) = (part.start_tick - start, part.length_ticks);
            // Cut at its own end, where the clip's end cut it.
            for n in &mut part.notes {
                n.duration_ticks = n.duration_ticks.min(len - n.start_tick).max(1);
            }
            // Only what would stay out of hearing in the new clip too.
            part.hidden_notes.retain(|n| outside(n.start_tick + shift));
            part.controls.retain(|e| (0..=len).contains(&e.tick) || outside(e.tick + shift));
            union.absorb(part, start, &map, groove.is_some());
        }
        let joined = union.into_clip(start, end - start, groove);
        let mut gone = clips.to_vec();
        gone.sort_unstable_by(|a, b| b.cmp(a));
        for c in gone {
            if c < list.len() {
                list.remove(c);
            }
        }
        list.push(joined);
        self.order_track_clips(track);
        self.tracks[track].clips.iter().position(|c| c.start_tick == start)
    }
}

#[cfg(test)]
#[path = "clip_join_tests.rs"]
mod tests;
