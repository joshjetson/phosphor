//! The player's fades on an audio clip, as the clip reader finds them: the
//! neighbours a crossfade is made with, looked up in the track's clips, and
//! the ramps [`crate::fade::Ramps`] works out from them.
//!
//! A crossfade is stored on the clip after the seam (its fade-in marked to
//! cross) and found from either side the same way — the clip ending on a
//! clip's first tick, the clip starting on its last — so the two sides of
//! one crossfade are worked out from the same numbers and meet exactly.
//! Nothing here allocates.

use crate::clip::MidiClip;
use crate::fade::{Placed, Ramps, MAX_CROSS_TICKS};

use super::audio_clips::{run_ends, Clock};

/// `clip`, one of the run from `head` to `tail`, as its fades see it.
fn placed<'a>(clip: &'a MidiClip, head: &MidiClip, tail: &MidiClip) -> Option<Placed<'a>> {
    Some(Placed {
        start: clip.start_tick,
        length: clip.length_ticks,
        audio: clip.audio.as_ref()?,
        run_start: head.start_tick,
        run_end: tail.start_tick + tail.length_ticks,
    })
}

/// A neighbour as its fades see it, its own run's ends found.
fn neighbour<'a>(clips: &'a [MidiClip], clip: &'a MidiClip, clock: Clock, rate: u32) -> Option<Placed<'a>> {
    let (head, tail) = run_ends(clips, clip, clock, rate);
    placed(clip, head, tail)
}

/// The ramps of the run of the track's `clips` from `head` to `tail` —
/// the razor's pieces of one recording, or one clip alone — in frames
/// from the head's first tick.
pub(super) fn ramps(head: &MidiClip, tail: &MidiClip, clips: &[MidiClip], clock: Clock, rate: u32) -> Ramps {
    let (Some(first), Some(last)) = (placed(head, head, tail), placed(tail, head, tail)) else { return Ramps::default() };
    // The clip before matters only to a fade-in that crosses: no lookup
    // for the rest.
    let left = if first.audio.fades.crosses() { before(clips, head).and_then(|c| neighbour(clips, c, clock, rate)) } else { None };
    let right = after(clips, tail).and_then(|c| neighbour(clips, c, clock, rate));
    Ramps::of(first, left, last, right, |a, b| clock.frames(a, b, rate), rate)
}

/// Whether `clip` could reach a run of frames lying wholly outside it,
/// the run starting `ticks_before` ticks before the clip does (or
/// `ticks_after` after it ends) — which only a crossfade does, and never
/// further than the longest one. Cheap, so a clip nowhere near the run is
/// passed by without a lookup. Twice the longest, so a run's own length
/// can never put a crossfade out of reach.
/// Only a run's first piece crosses into the clip before it and only its
/// last out of it, so the pieces between — however many there are — are
/// passed by.
pub(super) fn may_reach(clip: &MidiClip, ticks_before: i64, ticks_after: i64) -> bool {
    let near = |gap: i64| gap <= 2 * MAX_CROSS_TICKS;
    let end = clip.start_tick + clip.length_ticks;
    if ticks_before > 0 {
        let head = clip.run.is_none_or(|run| run.start == clip.start_tick);
        head && clip.audio.as_ref().is_some_and(|a| a.fades.crosses()) && near(ticks_before)
    } else {
        let tail = clip.run.is_none_or(|run| run.end == end);
        tail && near(ticks_after)
    }
}

/// The clip ending on `clip`'s first tick — the neighbour a razor join and
/// a crossfade both look for — found by halving the track's clips, which
/// the front end keeps in order of their start. Out of order, the search
/// may miss one: the edge then fades as any other, never joins wrongly.
pub(super) fn before<'a>(clips: &'a [MidiClip], clip: &MidiClip) -> Option<&'a MidiClip> {
    let at = clips.partition_point(|c| c.start_tick < clip.start_tick);
    clips[..at].last().filter(|c| !std::ptr::eq(*c, clip) && c.start_tick + c.length_ticks == clip.start_tick)
}

/// The clip starting on `clip`'s last tick: the next one along, when it
/// starts there.
pub(super) fn after<'a>(clips: &'a [MidiClip], clip: &MidiClip) -> Option<&'a MidiClip> {
    let at = clips.partition_point(|c| c.start_tick <= clip.start_tick);
    clips.get(at).filter(|c| !std::ptr::eq(*c, clip) && c.start_tick == clip.start_tick + clip.length_ticks)
}
