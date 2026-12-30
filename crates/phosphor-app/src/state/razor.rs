//! The razor: a clip cut in two at a tick.
//!
//! One cut, whichever way it is asked for — `S` at the playhead on a
//! selected or held clip, or razor mode's cut line, walked by the keys or
//! put down by a click. The two halves play what the clip played: a note
//! belongs to the half its onset is in, and one that rings across the cut
//! ends there, as Ableton's split ends it; the recorded controllers go by
//! their tick; a recording keeps its sound in both, the right half playing
//! from further into the take, exactly as a trimmed front edge does.
//!
//! What a shrink or a trim had hidden stays where it can come back: notes
//! and controllers before the clip's start stay with the left half, ones
//! past its end go with the right, so dragging either outer edge back out
//! gives them back as it would have before the cut.
//!
//! Everything here is a function of the clip, the tick and the song's
//! [`TempoMap`]; the front end owns the keys, the questions, the undo step
//! (one per cut) and the engine.

use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::tempo_map::TempoMap;

use super::{position_words, Clip, LaneWindow, LinkCensus, LoopStep, NavState};

/// Razor mode, on the lanes: whether it is on, the song tick its cut line
/// stands at on the track under the cursor — where `Enter` cuts — and the
/// line under the pointer, by track, where a click would cut. Where the
/// player is looking, not part of the song: never saved, never on the
/// undo stack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Razor {
    pub on: bool,
    pub tick: i64,
    pub hover: Option<(usize, i64)>,
}

impl Clip {
    /// This clip cut at song tick `at`: the left half keeps its start, the
    /// right half starts at `at`. `None` when `at` is not strictly inside
    /// it — a cut on an edge cuts nothing. A looped clip's repeats are laid
    /// out as real notes first, as the loop brace's scissors lay them out,
    /// so both halves play what was heard. Both halves are clips of their
    /// own; whether a linked clip may be cut is the caller's to ask.
    #[must_use]
    pub fn cut_at(&self, at: i64, map: &TempoMap) -> Option<(Clip, Clip)> {
        let cut = at - self.start_tick;
        if cut <= 0 || cut >= self.length_ticks {
            return None;
        }
        let (mut left, mut right) = if self.audio.is_some() {
            let end = self.start_tick + self.length_ticks;
            (super::audio_clip::cut(self, self.start_tick, at, map)?, super::audio_clip::cut(self, at, end, map)?)
        } else {
            let mut left = Clip { link: None, ..self.clone() };
            left.unroll();
            // The groove goes with both halves: it swings on the song's
            // grid, so each plays as the whole did.
            let right = Clip { groove: self.groove, ..Clip::of_notes(at, self.length_ticks - cut, Vec::new()) };
            Self::cut_music(left, right, cut)
        };
        for half in [&mut left, &mut right] {
            half.width = Clip::width_for(half.length_ticks);
            // As a session reopened would have it.
            half.has_content = !half.notes.is_empty() || half.audio.is_some();
        }
        Some((left, right))
    }

    /// Share the notes and controllers of `left`, a clip of notes, between
    /// it and `right`, an empty clip starting `cut` ticks into it; `left`
    /// then ends there.
    fn cut_music(mut left: Clip, mut right: Clip, cut: i64) -> (Clip, Clip) {
        // Every note, shown and hidden, goes by its onset; each half then
        // splits its own against its length, which ends the ones that ring
        // past the cut and keeps the rest hidden for an edge to bring back.
        let mut notes = std::mem::take(&mut left.notes);
        notes.append(&mut left.hidden_notes);
        let (before, after): (Vec<_>, Vec<_>) = notes.into_iter().partition(|n| n.start_tick < cut);
        left.notes = before;
        left.resplit(cut);
        right.notes = after.into_iter().map(|n| NoteSnapshot { start_tick: n.start_tick - cut, ..n }).collect();
        right.resplit(right.length_ticks);
        // A controller on the cut is heard at the right half's first tick,
        // once — a clip plays the one on its own last tick too.
        let (before, after): (Vec<_>, Vec<_>) = left.controls.drain(..).partition(|e| e.tick < cut);
        left.controls = before;
        right.controls = after.into_iter().map(|e| ClipEvent { tick: e.tick - cut, ..e }).collect();
        // The right half starts where the cut left every controller — the
        // wheel and the bend where they were — so it plays the same moved
        // elsewhere, or started from on its own.
        let held = in_force(&left.controls, cut);
        let fresh = held.into_iter().filter(|e| !right.controls.iter().any(|r| r.tick == 0 && same_kind(r, e)));
        let fresh: Vec<ClipEvent> = fresh.map(|e| ClipEvent { tick: 0, ..e }).collect();
        right.controls.splice(0..0, fresh);
        left.length_ticks = cut;
        (left, right)
    }
}

impl NavState {
    /// The clip on track `track_idx` that `tick` falls in, its first tick
    /// included — where a razor line standing at `tick` would cut.
    #[must_use]
    pub fn clip_at(&self, track_idx: usize, tick: i64) -> Option<usize> {
        let clips = &self.tracks.get(track_idx)?.clips;
        clips.iter().position(|c| c.covers(tick))
    }

    /// Why clip `clip_idx` on track `track_idx` cannot be cut at `at`, in
    /// words: it is linked — a cut changes a length its copies share — or
    /// `at` is on its edge. `None` when it can be.
    #[must_use]
    pub fn cut_refusal(&self, track_idx: usize, clip_idx: usize, at: i64) -> Option<String> {
        let clip = self.tracks.get(track_idx)?.clips.get(clip_idx)?;
        let number = clip.number;
        if LinkCensus::of(&self.tracks).live(clip).is_some() {
            return Some(format!("clip {number} is linked \u{b7} Enter, c makes it its own, then cut"));
        }
        let inside = at > clip.start_tick && at < clip.start_tick + clip.length_ticks;
        (!inside).then(|| format!("{} is clip {number}'s edge \u{b7} nothing to cut", position_words(&self.tempo, at)))
    }

    /// Cut clip `clip_idx` on track `track_idx` at `at`, as
    /// [`Self::cut_refusal`] allows: the left half takes the clip's place
    /// and number, and the right half is handed back for the caller to lay
    /// on the track, where the engine hears it.
    pub fn cut_clip(&mut self, track_idx: usize, clip_idx: usize, at: i64) -> Option<Clip> {
        let clip = self.tracks.get(track_idx)?.clips.get(clip_idx)?;
        let (left, right) = clip.cut_at(at, &self.tempo)?;
        self.tracks[track_idx].clips[clip_idx] = left;
        Some(right)
    }
}

/// The last value of each controller the clip plays before tick `cut` —
/// each control change by number, the bend, the pressure, by channel.
fn in_force(controls: &[ClipEvent], cut: i64) -> Vec<ClipEvent> {
    let mut held: Vec<ClipEvent> = Vec::new();
    for e in controls.iter().filter(|e| (0..cut).contains(&e.tick)) {
        match held.iter_mut().find(|h| same_kind(h, e)) {
            Some(h) if h.tick <= e.tick => *h = *e,
            Some(_) => {}
            None => held.push(*e),
        }
    }
    held
}

/// Whether two controller events move the same thing: the same kind on
/// the same channel and, for a control change, the same controller.
fn same_kind(a: &ClipEvent, b: &ClipEvent) -> bool {
    a.status == b.status && (a.status & 0xF0 != 0xB0 || a.data1 == b.data1)
}

/// The grid the razor snaps to on lanes `width` cells across showing
/// `view`: the finest of bar, beat, eighth, sixteenth and thirty-second
/// that is still a cell wide, so every place the cut line stands is a
/// different place on screen — and zooming in with `z` makes it finer, as
/// a DAW's adaptive grid does.
#[must_use]
pub fn razor_step(view: &LaneWindow, width: usize, map: &TempoMap) -> LoopStep {
    let cell = view.ticks() / width.max(1) as i64;
    let at = view.first_tick();
    LoopStep::ALL
        .iter()
        .rev()
        .copied()
        .find(|step| step.step_at(map, at).is_some_and(|ticks| ticks >= cell))
        .unwrap_or(LoopStep::Bar)
}

/// `tick` snapped to the nearest line of `step`.
#[must_use]
pub fn snap(step: LoopStep, map: &TempoMap, tick: i64) -> i64 {
    let below = step.before(map, tick + 1);
    let above = step.after(map, below);
    if tick - below <= above - tick {
        below
    } else {
        above
    }
}

#[cfg(test)]
#[path = "razor_tests.rs"]
mod tests;
