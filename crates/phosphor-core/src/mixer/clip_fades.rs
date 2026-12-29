//! The player's fades on an audio clip, as the clip reader hears them: each
//! fade a ramp over a stretch of frames counted from the clip's first tick,
//! and a crossfade a ramp that reaches past the clip's end into the audio
//! it hides, or before its start.
//!
//! A crossfade is stored on the clip after the seam (its fade-in marked to
//! cross) and found from either side the same way — the clip ending on a
//! clip's first tick, the clip starting on its last — so the two sides of
//! one crossfade are worked out from the same numbers and meet exactly.
//! Nothing here allocates; a ramp's gain is one closed-form curve per frame
//! inside it (see [`crate::fade`]).

use crate::clip::MidiClip;
use crate::fade::{cross_split, FadeShape, MAX_CROSS_TICKS};

use super::audio_clips::Clock;

/// One fade over the frames `from..to` of a clip, counted from its first
/// tick: a rise on a fade-in, a fall on a fade-out.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ramp {
    pub from: f64,
    pub to: f64,
    pub shape: FadeShape,
}

impl Ramp {
    /// A ramp over `from..to`, or none when it has no length to ramp over.
    fn over(from: f64, to: f64, shape: FadeShape) -> Option<Self> {
        (to - from > 1e-9).then_some(Self { from, to, shape })
    }

    fn through(&self, offset: f64) -> f32 {
        ((offset - self.from) / (self.to - self.from)) as f32
    }

    /// The fade-in's gain at `offset`: whole once past it.
    #[inline]
    pub fn rise_at(&self, offset: f64) -> f32 {
        if offset >= self.to { 1.0 } else { self.shape.rise(self.through(offset)) }
    }

    /// The fade-out's gain at `offset`: whole until it begins.
    #[inline]
    pub fn fall_at(&self, offset: f64) -> f32 {
        if offset <= self.from { 1.0 } else { self.shape.fall(self.through(offset)) }
    }
}

/// A clip's two ramps, where it has them.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Ramps {
    pub rise: Option<Ramp>,
    pub fall: Option<Ramp>,
}

impl Ramps {
    /// The ramps of `clip`, one of the track's `clips`, whose end is
    /// `clip_frames` frames from its first tick. A crossfade with the clip
    /// before replaces its fade-in, one with the clip after its fade-out;
    /// the rest are its own fades, scaled to meet when the clip has been
    /// shrunk under them.
    pub fn of(clip: &MidiClip, clips: &[MidiClip], clock: Clock, rate: u32, clip_frames: f64) -> Self {
        let Some(audio) = clip.audio.as_ref() else { return Self::default() };
        let fades = audio.fades;
        let (clip_start, clip_end) = (clip.start_tick, clip.start_tick + clip.length_ticks);
        let (fit_in, fit_out) = fades.fitted(clip.length_ticks);
        let crossed = if fades.crosses() { before(clips, clip).and_then(|left| crossing(left, clip, clock, rate)) } else { None };
        let rise = match crossed {
            Some((ahead, behind, shape)) => Ramp::over(-ahead, behind, shape),
            None if fit_in > 0 => Ramp::over(0.0, clock.frames(clip_start, clip_start + fit_in, rate), fades.fade_in.shape),
            None => None,
        };
        let fall = match after(clips, clip).and_then(|right| crossing(clip, right, clock, rate)) {
            Some((ahead, behind, shape)) => Ramp::over(clip_frames - ahead, clip_frames + behind, shape),
            None if fit_out > 0 => {
                Ramp::over(clip_frames - clock.frames(clip_end - fit_out, clip_end, rate), clip_frames, fades.fade_out.shape)
            }
            None => None,
        };
        Self { rise, fall }
    }

    /// Whether `clip` could reach a run of frames lying wholly outside it,
    /// the run starting `ticks_before` ticks before the clip does (or
    /// `ticks_after` after it ends) — which only a crossfade does, and
    /// never further than the longest one. Cheap, so a clip nowhere near
    /// the run is passed by without a lookup. Twice the longest, so a run's
    /// own length can never put a crossfade out of reach.
    pub fn may_reach(clip: &MidiClip, ticks_before: i64, ticks_after: i64) -> bool {
        let near = |gap: i64| gap <= 2 * MAX_CROSS_TICKS;
        if ticks_before > 0 {
            clip.audio.as_ref().is_some_and(|a| a.fades.crosses()) && near(ticks_before)
        } else {
            near(ticks_after)
        }
    }

    /// The gain of both ramps at `offset`.
    #[inline]
    pub fn gain_at(&self, offset: f64) -> f32 {
        let rise = self.rise.map_or(1.0, |r| r.rise_at(offset));
        let fall = self.fall.map_or(1.0, |f| f.fall_at(offset));
        rise * fall
    }

    /// Where the clip is heard from and to, once its crossfades reach past
    /// its own ends: `0..clip_frames` without them.
    pub fn reach(&self, clip_frames: f64) -> (f64, f64) {
        let from = self.rise.map_or(0.0, |r| r.from.min(0.0));
        let to = self.fall.map_or(clip_frames, |f| f.to.max(clip_frames));
        (from, to)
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

/// The crossfade on the seam where `left` ends and `right` begins, when
/// `right`'s fade-in crosses: how many frames of it lie before the seam,
/// how many after, and its shape. Centred on the seam while both sides
/// have audio hidden past it — before the right clip's first frame, after
/// the left clip's last — and slid towards the side that has it when one
/// is short; `None` when neither has any.
pub(super) fn crossing(left: &MidiClip, right: &MidiClip, clock: Clock, rate: u32) -> Option<(f64, f64, FadeShape)> {
    let (l, r) = (left.audio.as_ref()?, right.audio.as_ref()?);
    let seam = right.start_tick;
    if !r.fades.crosses() || left.start_tick + left.length_ticks != seam {
        return None;
    }
    let ratio = |pcm: &phosphor_plugin::sample::SamplePcm| f64::from(pcm.sample_rate) / f64::from(rate.max(1));
    let (left_ratio, right_ratio) = (ratio(&l.pcm), ratio(&r.pcm));
    if left_ratio <= 0.0 || right_ratio <= 0.0 {
        return None;
    }
    let ticks = r.fades.fade_in.ticks.min(MAX_CROSS_TICKS);
    let half = ticks / 2;
    let want_before = clock.frames(seam - half, seam, rate);
    let want_after = clock.frames(seam, seam + ticks - half, rate);
    let left_frames = clock.frames(left.start_tick, seam, rate);
    let right_frames = clock.frames(seam, right.start_tick + right.length_ticks, rate);
    // No further into either clip than the clip itself goes.
    let room_before = (r.source_start.max(0) as f64 / right_ratio).min(left_frames);
    let reached = l.source_start as f64 + left_frames * left_ratio;
    let room_after = ((l.pcm.frames() as f64 - reached) / left_ratio).clamp(0.0, right_frames);
    let (ahead, behind) = cross_split(want_before, want_after, room_before, room_after);
    (ahead + behind >= 1.0).then_some((ahead, behind, r.fades.fade_in.shape))
}
