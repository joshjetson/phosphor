//! Fades on audio clips: the player's own fade-in and fade-out at a clip's
//! ends, and the crossfade where one clip hands over to the next.
//!
//! A fade is a length in song ticks — it moves with the bars, as a clip's
//! edges do — and a shape. A length of nothing is no fade of the player's:
//! the clip's edge keeps the few milliseconds of anti-click fade every
//! recording's edge gets (see `mixer::audio_clips`).
//!
//! # Shapes and the crossfade law
//!
//! Each shape is a rise from 0 to 1; a fade-out is the same rise played
//! backwards in time, so a crossfade of one shape is symmetric about its
//! middle. What a crossfade does to the level depends on what crosses:
//!
//! * **Equal power** (a quarter of a sine, the fall a quarter of a cosine):
//!   the squares of the two gains sum to one at every point, so two
//!   *different* sounds — uncorrelated, their powers adding — keep their
//!   level through the crossfade. The same sound crossing itself rises
//!   +3 dB at the middle, where both gains are 0.707.
//! * **Linear** and **S-curve** (raised cosine): the gains themselves sum
//!   to one, so the *same* take crossing itself is perfectly flat, and two
//!   different sounds dip −3 dB at the middle.
//! * **Log** and **exp** (the automation lanes' bend, early and late) are
//!   for single fades; crossing, they are neither law.
//!
//! Everything here is closed-form arithmetic on plain numbers, shared by
//! the engine (per sample, only for frames inside a fade), the screen and
//! the tests, so the curve drawn is the curve heard.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::clip::ClipAudio;
use crate::envelope::shaped;

/// How a fade rises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FadeShape {
    /// A straight line — what is drawn is what is heard. Equal gain.
    #[default]
    Linear,
    /// A quarter of a sine: equal power, the crossfade for two different
    /// sounds.
    EqualPower,
    /// Rises early, as a log curve does: the automation bend up a half.
    Log,
    /// Rises late, as an exponential does: the bend down a half.
    Exp,
    /// A raised cosine: slow at both ends, equal gain.
    SCurve,
}

/// The longest crossfade, in ticks: sixteen beats. Bounded so the engine
/// knows how far past a clip's end a crossfade can reach without looking
/// at every clip in the song.
pub const MAX_CROSS_TICKS: i64 = 16 * crate::transport::Transport::PPQ;

/// The bend `Log` and `Exp` take on the automation lanes' curve: an
/// exponent of two.
const BEND: f32 = 0.5;

impl FadeShape {
    /// Every shape, in the order `j`/`k` steps through them.
    pub const ALL: [FadeShape; 5] = [Self::Linear, Self::EqualPower, Self::Log, Self::Exp, Self::SCurve];

    /// The gain `x` of the way through a fade-in, 0 to 1. Exactly 0 at the
    /// start and 1 at the end for every shape, so a fade never clicks on
    /// its way in and never leaves a step where it meets the clip.
    #[inline]
    #[must_use]
    pub fn rise(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EqualPower => (x * FRAC_PI_2).sin(),
            Self::Log => shaped(x, BEND),
            Self::Exp => shaped(x, -BEND),
            Self::SCurve => 0.5 - 0.5 * (x * PI).cos(),
        }
    }

    /// The gain `x` of the way through a fade-out: the rise backwards.
    #[inline]
    #[must_use]
    pub fn fall(self, x: f32) -> f32 {
        self.rise(1.0 - x)
    }

    /// The shape `steps` along [`Self::ALL`], round.
    #[must_use]
    pub fn cycle(self, steps: i32) -> Self {
        let n = Self::ALL.len() as i32;
        let at = Self::ALL.iter().position(|&s| s == self).unwrap_or(0) as i32;
        Self::ALL[(at + steps).rem_euclid(n) as usize]
    }

    /// Its name, as the player reads it and the session stores it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::EqualPower => "equal power",
            Self::Log => "log",
            Self::Exp => "exp",
            Self::SCurve => "S-curve",
        }
    }

    /// The shape a stored name names; `None` for a name this build does
    /// not know, which the loader reads as linear.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// What it is for, in a few words: on a crossfade the material its law
    /// suits, on a fade how it rises.
    #[must_use]
    pub fn use_words(self, crossing: bool) -> &'static str {
        match self {
            Self::EqualPower if crossing => "for different sounds",
            Self::Linear | Self::SCurve if crossing => "for the same take",
            Self::EqualPower => "smooth, holds level",
            Self::Linear => "straight",
            Self::SCurve => "slow at both ends",
            Self::Log => "rises early",
            Self::Exp => "rises late",
        }
    }
}

/// One fade: how long, in song ticks, and how it rises. Nothing long is
/// no fade at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fade {
    pub ticks: i64,
    pub shape: FadeShape,
}

impl Fade {
    /// Whether there is a fade here at all.
    #[must_use]
    pub fn is_on(self) -> bool {
        self.ticks > 0
    }
}

/// An audio clip's two fades, and whether its fade-in crosses with the
/// clip that ends on its first tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClipFades {
    pub fade_in: Fade,
    pub fade_out: Fade,
    /// The fade-in is a crossfade with the clip before, when one ends
    /// exactly where this one starts; with none there it is a plain
    /// fade-in.
    pub cross: bool,
}

impl ClipFades {
    /// No fades: the clip's edges keep their anti-click fade alone.
    pub const NONE: Self = Self { fade_in: Fade { ticks: 0, shape: FadeShape::Linear }, fade_out: Fade { ticks: 0, shape: FadeShape::Linear }, cross: false };

    /// Whether the player has faded this clip at all.
    #[must_use]
    pub fn any(self) -> bool {
        self.fade_in.is_on() || self.fade_out.is_on()
    }

    /// Whether the fade-in is a crossfade, when the clip before is there.
    #[must_use]
    pub fn crosses(self) -> bool {
        self.cross && self.fade_in.is_on()
    }
}

/// Where a crossfade of `before + after` sits around its seam, given how
/// much it would like on each side and how much hidden audio each side has:
/// centred while both have room, slid towards the side that has it when one
/// is short, as short as the two together when both are. Any unit — the
/// engine asks in frames, the screen in ticks.
#[must_use]
pub fn cross_split(want_before: f64, want_after: f64, room_before: f64, room_after: f64) -> (f64, f64) {
    let (room_before, room_after) = (room_before.max(0.0), room_after.max(0.0));
    let mut before = want_before.max(0.0).min(room_before);
    let mut after = want_after.max(0.0).min(room_after);
    // What one side could not take, the other takes, as far as it can.
    let short_before = want_before.max(0.0) - before;
    let short_after = want_after.max(0.0) - after;
    after = (after + short_before).min(room_after);
    before = (before + short_after).min(room_before);
    (before, after)
}

/// One clip as its fades see it: where it is, what it plays, and the ticks
/// its run of razor pieces starts and ends on (its own, alone).
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub start: i64,
    pub length: i64,
    pub audio: &'a ClipAudio,
    pub run_start: i64,
    pub run_end: i64,
}

impl Placed<'_> {
    fn end(&self) -> i64 {
        self.start + self.length
    }
}

/// One fade over the frames `from..to` of a clip, counted from its first
/// tick: a rise on a fade-in, a fall on a fade-out. Frames at whatever
/// rate the asker counts in — the engine's device rate, or the screen's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ramp {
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
    #[must_use]
    pub fn rise_at(&self, offset: f64) -> f32 {
        if offset >= self.to { 1.0 } else { self.shape.rise(self.through(offset)) }
    }

    /// The fade-out's gain at `offset`: whole until it begins.
    #[inline]
    #[must_use]
    pub fn fall_at(&self, offset: f64) -> f32 {
        if offset <= self.from { 1.0 } else { self.shape.fall(self.through(offset)) }
    }
}

/// The two ramps of a run of clips that play one recording on from each
/// other — the pieces the razor cut from one clip, or a clip alone — in
/// frames from the run's first tick.
///
/// A fade belongs to the end of the run it was made on, never to a piece:
/// the fade-in to the run's first clip and the fade-out to its last, each
/// at its stored length, cut short wherever a piece ends inside it. So a
/// cut inside a fade leaves the left piece the curve up to the cut and the
/// right piece the curve from it, and the two play exactly what the clip
/// played. Nor is a fade ever squeezed to fit a clip shrunk under it: where
/// a fade-in and a fade-out overlap, both gains apply.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ramps {
    pub rise: Option<Ramp>,
    pub fall: Option<Ramp>,
    /// How far before the run's first tick a crossfade into it is heard —
    /// zero, or less, in frames.
    pub from: f64,
    /// Where the run is heard to: its last tick, or further when it
    /// crosses into the clip after.
    pub to: f64,
}

impl Ramps {
    /// The ramps of the run from `head` to `tail` (the same clip for a clip
    /// alone); `before` is the clip ending on the head's first tick and
    /// `after` the one starting on the tail's last, where there are such.
    /// `frames` answers the frames between two ticks at `rate`. A crossfade
    /// with the clip before replaces the fade-in, one with the clip after
    /// the fade-out. The engine and the screen both ask here, so the fade
    /// drawn is the fade heard.
    #[must_use]
    pub fn of(
        head: Placed,
        before: Option<Placed>,
        tail: Placed,
        after: Option<Placed>,
        frames: impl Fn(i64, i64) -> f64 + Copy,
        rate: u32,
    ) -> Self {
        let (fade_in, fade_out) = (head.audio.fades.fade_in, tail.audio.fades.fade_out);
        // The tail's last tick, counted from the head's first.
        let end = frames(head.start, tail.end());
        let crossed = before.filter(|_| head.audio.fades.crosses()).and_then(|left| crossing(left, head, frames, rate));
        let (rise, from) = match crossed {
            Some((ahead, behind, shape)) => (Ramp::over(-ahead, behind, shape), -ahead),
            None if fade_in.is_on() => (Ramp::over(0.0, frames(head.start, head.start + fade_in.ticks), fade_in.shape), 0.0),
            None => (None, 0.0),
        };
        let (fall, to) = match after.and_then(|right| crossing(tail, right, frames, rate)) {
            Some((ahead, behind, shape)) => (Ramp::over(end - ahead, end + behind, shape), end + behind),
            None if fade_out.is_on() => {
                (Ramp::over(end - frames(tail.end() - fade_out.ticks, tail.end()), end, fade_out.shape), end)
            }
            None => (None, end),
        };
        Self { rise, fall, from, to }
    }

    /// The gain of both ramps at `offset`, in frames from the run's first
    /// tick: exactly one outside them.
    #[inline]
    #[must_use]
    pub fn gain_at(&self, offset: f64) -> f32 {
        let rise = self.rise.map_or(1.0, |r| r.rise_at(offset));
        let fall = self.fall.map_or(1.0, |f| f.fall_at(offset));
        rise * fall
    }
}

/// The crossfade on the seam where `left` ends and `right` begins, when
/// `right`'s fade-in crosses: how many frames of it lie before the seam,
/// how many after, and its shape. Centred on the seam while both sides
/// have audio hidden past it — before the right clip's first frame, after
/// the left clip's last — and slid towards the side that has it when one
/// is short; `None` when neither has any.
#[must_use]
pub fn crossing(left: Placed, right: Placed, frames: impl Fn(i64, i64) -> f64, rate: u32) -> Option<(f64, f64, FadeShape)> {
    let (l, r) = (left.audio, right.audio);
    let seam = right.start;
    if !r.fades.crosses() || left.end() != seam {
        return None;
    }
    let ratio = |pcm: &phosphor_plugin::sample::SamplePcm| f64::from(pcm.sample_rate) / f64::from(rate.max(1));
    let (left_ratio, right_ratio) = (ratio(&l.pcm), ratio(&r.pcm));
    if left_ratio <= 0.0 || right_ratio <= 0.0 {
        return None;
    }
    let ticks = r.fades.fade_in.ticks.min(MAX_CROSS_TICKS);
    let half = ticks / 2;
    let want_before = frames(seam - half, seam);
    let want_after = frames(seam, seam + ticks - half);
    // The audio each side hides, no further than the other side's run goes:
    // nothing is heard before the left run starts or past the right run's
    // end. Runs, not pieces, so a cut inside the reach moves nothing.
    let room_before = (r.source_start.max(0) as f64 / right_ratio).min(frames(left.run_start, seam));
    let reached = l.source_start as f64 + frames(left.start, seam) * left_ratio;
    let room_after = ((l.pcm.frames() as f64 - reached) / left_ratio).min(frames(seam, right.run_end));
    let (ahead, behind) = cross_split(want_before, want_after, room_before, room_after);
    (ahead + behind >= 1.0).then_some((ahead, behind, r.fades.fade_in.shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_starts_silent_ends_whole_and_never_falls_on_the_way() {
        for shape in FadeShape::ALL {
            assert_eq!(shape.rise(0.0), 0.0, "{}", shape.name());
            assert!((shape.rise(1.0) - 1.0).abs() < 1e-6, "{}", shape.name());
            let mut last = 0.0;
            for i in 0..=1000 {
                let g = shape.rise(i as f32 / 1000.0);
                assert!(g + 1e-6 >= last, "{} falls at {i}", shape.name());
                last = g;
            }
            assert!((shape.fall(0.25) - shape.rise(0.75)).abs() < 1e-6, "the fall is not the rise backwards");
        }
    }

    /// The laws the module's notes state, at every point of a crossfade.
    #[test]
    fn equal_power_keeps_power_and_equal_gain_keeps_gain() {
        for i in 0..=100 {
            let x = i as f32 / 100.0;
            let (rise, fall) = (FadeShape::EqualPower.rise(x), FadeShape::EqualPower.fall(x));
            assert!((rise * rise + fall * fall - 1.0).abs() < 1e-5, "power at {x}");
            for shape in [FadeShape::Linear, FadeShape::SCurve] {
                assert!((shape.rise(x) + shape.fall(x) - 1.0).abs() < 1e-5, "{} gain at {x}", shape.name());
            }
        }
        assert!(FadeShape::Log.rise(0.5) > 0.5 && FadeShape::Exp.rise(0.5) < 0.5);
    }

    #[test]
    fn names_round_trip_and_the_cycle_goes_round() {
        for shape in FadeShape::ALL {
            assert_eq!(FadeShape::from_name(shape.name()), Some(shape));
        }
        assert_eq!(FadeShape::SCurve.cycle(1), FadeShape::Linear);
        assert_eq!(FadeShape::Linear.cycle(-1), FadeShape::SCurve);
        assert_eq!(FadeShape::from_name("swoosh"), None);
    }

    /// A clip shrunk under its fades plays them at their own lengths, cut
    /// short: where they overlap both apply, nothing is squeezed.
    #[test]
    fn fades_that_overlap_multiply_and_keep_their_lengths() {
        let pcm = std::sync::Arc::new(phosphor_plugin::sample::SamplePcm { data: vec![0.0; 10], channels: 1, sample_rate: 1.0 });
        let mut audio = ClipAudio::plain(pcm, 0, 1.0);
        audio.fades = ClipFades { fade_in: Fade { ticks: 300, ..Fade::default() }, fade_out: Fade { ticks: 100, ..Fade::default() }, cross: false };
        let clip = Placed { start: 0, length: 200, audio: &audio, run_start: 0, run_end: 200 };
        // A frame a tick.
        let ramps = Ramps::of(clip, None, clip, None, |a, b| (b - a) as f64, 1);
        assert_eq!(ramps.rise.map(|r| (r.from, r.to)), Some((0.0, 300.0)), "the fade-in was squeezed");
        assert_eq!(ramps.fall.map(|f| (f.from, f.to)), Some((100.0, 200.0)));
        assert!((ramps.gain_at(150.0) - 0.5 * 0.5).abs() < 1e-6, "the overlap does not multiply");
        assert_eq!((ramps.from, ramps.to), (0.0, 200.0));
    }

    #[test]
    fn a_crossfade_centres_slides_and_shrinks_with_the_room() {
        assert_eq!(cross_split(50.0, 50.0, 1000.0, 1000.0), (50.0, 50.0));
        assert_eq!(cross_split(50.0, 50.0, 10.0, 1000.0), (10.0, 90.0), "it slides after the seam");
        assert_eq!(cross_split(50.0, 50.0, 1000.0, 0.0), (100.0, 0.0), "it slides before the seam");
        assert_eq!(cross_split(50.0, 50.0, 20.0, 30.0), (20.0, 30.0));
        assert_eq!(cross_split(50.0, 50.0, 0.0, 0.0), (0.0, 0.0));
    }
}
