//! The player's fades on a track's audio clips, as the front end edits and
//! draws them: which stored fade an end of a clip is, how long it may be,
//! where a crossfade sits, and the words for each.
//!
//! The fades themselves live on [`super::AudioClip::fades`] — the shapes
//! and the crossfade law are `phosphor_core::fade`'s — and the engine plays
//! them from the clips alone. What this adds is the editing: an end of a
//! clip whose neighbour crosses into it *is* that crossfade, so its length
//! and shape are the neighbour's fade-in; and a crossfade whose join has
//! broken is that clip's plain fade-in again.

use phosphor_core::clip::{ClipAudio, ClipRun};
use phosphor_core::fade::{crossing, ClipFades, Fade, FadeShape, Placed, Ramp, Ramps, MAX_CROSS_TICKS};
use phosphor_core::tempo_map::TempoMap;

use super::{tick_after_frames, Clip, TrackState};

/// One end of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeEnd {
    In,
    Out,
}

impl FadeEnd {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::In => "fade in",
            Self::Out => "fade out",
        }
    }
}

/// The fades mode, `-- FADES --` (`f` on a held audio clip): which end of
/// the clip the keys are on, and the undo step the run of keys folds back
/// to, so the whole visit is one press of `u`. Where the player is, not
/// part of the song: never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FadeMode {
    pub end: FadeEnd,
    pub mark: u64,
}

/// The stored fade an end of clip `idx` is: its own, or — on an end a
/// neighbour crosses into — that neighbour's fade-in, as a crossfade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FadeSlot {
    /// The clip that holds it.
    pub clip: usize,
    pub end: FadeEnd,
    /// It is a crossfade with the clip before `clip`.
    pub cross: bool,
}

/// The audio clip ending exactly where clip `idx` starts. Found by halving
/// the track's clips, which are kept in order of their start — the search
/// the engine makes, so the two always find the same neighbour; asked for
/// every clip drawn, every frame.
#[must_use]
pub fn butting_before(clips: &[Clip], idx: usize) -> Option<usize> {
    let clip = clips.get(idx)?;
    let at = clips.partition_point(|c| c.start_tick < clip.start_tick);
    let before = at.checked_sub(1)?;
    let c = &clips[before];
    (before != idx && c.audio.is_some() && c.start_tick + c.length_ticks == clip.start_tick).then_some(before)
}

/// The audio clip starting exactly where clip `idx` ends — the next one
/// along, as the engine finds it.
#[must_use]
pub fn butting_after(clips: &[Clip], idx: usize) -> Option<usize> {
    let clip = clips.get(idx)?;
    let at = clips.partition_point(|c| c.start_tick <= clip.start_tick);
    let c = clips.get(at)?;
    (at != idx && c.audio.is_some() && c.start_tick == clip.start_tick + clip.length_ticks).then_some(at)
}

fn fades(clips: &[Clip], idx: usize) -> Option<ClipFades> {
    Some(clips.get(idx)?.audio.as_ref()?.fades)
}

/// Whether clip `idx`'s fade-in is a crossfade now: marked so, with a clip
/// ending on its first tick. Marked even while it is dragged down to
/// nothing, so a drag through zero stays a crossfade's drag; the engine
/// plays one only while it has a length.
#[must_use]
pub fn crossing_in(clips: &[Clip], idx: usize) -> bool {
    fades(clips, idx).is_some_and(|f| f.cross) && butting_before(clips, idx).is_some()
}

/// The fade the `end` of clip `idx` is.
#[must_use]
pub fn slot(clips: &[Clip], idx: usize, end: FadeEnd) -> FadeSlot {
    match end {
        FadeEnd::In => FadeSlot { clip: idx, end, cross: crossing_in(clips, idx) },
        FadeEnd::Out => match butting_after(clips, idx).filter(|&next| crossing_in(clips, next)) {
            Some(next) => FadeSlot { clip: next, end: FadeEnd::In, cross: true },
            None => FadeSlot { clip: idx, end, cross: false },
        },
    }
}

/// The fade in a slot, as stored.
#[must_use]
pub fn fade_of(clips: &[Clip], slot: FadeSlot) -> Fade {
    fades(clips, slot.clip).map_or_else(Fade::default, |f| match slot.end {
        FadeEnd::In => f.fade_in,
        FadeEnd::Out => f.fade_out,
    })
}

/// The longest a slot's fade may be: a plain fade as far as the clip's
/// other fade leaves room for, a crossfade as far as the audio hidden
/// past the two clips' edges reaches — and never past the longest.
#[must_use]
pub fn longest(clips: &[Clip], slot: FadeSlot, map: &TempoMap) -> i64 {
    if slot.cross {
        return reach(clips, slot.clip, map, Some(MAX_CROSS_TICKS)).map_or(0, |(ahead, behind)| (ahead + behind).min(MAX_CROSS_TICKS));
    }
    let Some(clip) = clips.get(slot.clip) else { return 0 };
    let f = fades(clips, slot.clip).unwrap_or_default();
    let other = match slot.end {
        FadeEnd::In => slot_ticks_out(clips, slot.clip),
        FadeEnd::Out => if crossing_in(clips, slot.clip) { 0 } else { f.fade_in.ticks },
    };
    (clip.length_ticks - other).max(0)
}

/// What the clip's own fade-out takes of it, or a crossfade out of it
/// takes of the far side — none, for the room a fade-in may have: a
/// crossfade lives mostly in hidden audio.
fn slot_ticks_out(clips: &[Clip], idx: usize) -> i64 {
    match slot(clips, idx, FadeEnd::Out) {
        FadeSlot { cross: true, .. } => 0,
        s => fade_of(clips, s).ticks,
    }
}

/// Write `fade` into a slot. Nothing for a clip that is not a recording.
pub fn set(clips: &mut [Clip], slot: FadeSlot, fade: Fade) {
    let Some(audio) = clips.get_mut(slot.clip).and_then(|c| c.audio.as_mut()) else { return };
    match slot.end {
        FadeEnd::In => audio.fades.fade_in = fade,
        FadeEnd::Out => audio.fades.fade_out = fade,
    }
}

/// A fade as the screen draws it: from and to, in song ticks — a
/// crossfade's reach past the clip's ends included — and its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawnFade {
    pub from: i64,
    pub to: i64,
    pub shape: FadeShape,
    /// The stretch of it drawn on this clip: all of it, or cut short where
    /// the clip ends inside it — the next piece draws the rest.
    pub lo: i64,
    pub hi: i64,
}

impl DrawnFade {
    /// How far through it `tick` is, 0 to 1.
    #[must_use]
    pub fn through(&self, tick: i64) -> f32 {
        ((tick - self.from) as f64 / (self.to - self.from).max(1) as f64).clamp(0.0, 1.0) as f32
    }
}

/// What the engine plays for clip `idx`, placed where it is.
fn heard(clips: &[Clip], idx: usize) -> Option<(i64, i64, ClipAudio)> {
    let clip = clips.get(idx)?;
    Some((clip.start_tick, clip.length_ticks, clip.audio.as_ref()?.engine()?))
}

/// Clip `idx` as its fades see it: heard, with the ticks its run starts
/// and ends on.
struct Seen {
    heard: (i64, i64, ClipAudio),
    run: (i64, i64),
}

impl Seen {
    fn of(clips: &[Clip], idx: usize, map: &TempoMap) -> Option<Self> {
        let heard = heard(clips, idx)?;
        let (head, tail) = run_ends(clips, idx, map);
        let run = (clips.get(head)?.start_tick, clips.get(tail).map(|c| c.start_tick + c.length_ticks)?);
        Some(Self { heard, run })
    }

    fn placed(&self) -> Placed<'_> {
        Placed { start: self.heard.0, length: self.heard.1, audio: &self.heard.2, run_start: self.run.0, run_end: self.run.1 }
    }
}

/// Whether clip `right` plays on from clip `left` — the razor's two pieces
/// of one recording, untouched — by the engine's own test
/// ([`ClipAudio::plays_on`]), at the recording's rate.
fn joined(clips: &[Clip], left: usize, right: usize, map: &TempoMap) -> bool {
    let (Some(l), Some(r)) = (heard(clips, left), heard(clips, right)) else { return false };
    let rate = l.2.pcm.sample_rate;
    l.0 + l.1 == r.0 && l.2.plays_on(frames_at(map, rate)(l.0, r.0), &r.2, rate as u32)
}

/// The first and last clips of the run clip `idx` plays in — the pieces
/// the razor cut from one recording, which share their fades as the
/// engine plays them: the fade-in is the first piece's, the fade-out the
/// last's. Both `idx` for a clip alone.
#[must_use]
pub fn run_ends(clips: &[Clip], idx: usize, map: &TempoMap) -> (usize, usize) {
    let (mut head, mut tail) = (idx, idx);
    for _ in 0..clips.len() {
        match butting_before(clips, head).filter(|&b| joined(clips, b, head, map)) {
            Some(b) => head = b,
            None => break,
        }
    }
    for _ in 0..clips.len() {
        match butting_after(clips, tail).filter(|&a| joined(clips, tail, a, map)) {
            Some(a) => tail = a,
            None => break,
        }
    }
    (head, tail)
}

/// The run of razor pieces each of a track's clips plays in, as the
/// engine is told it (`MidiClip::run`) so the audio thread reads it rather
/// than walking the pieces: `None` for a clip alone. Worked out here, on
/// the screen's side, whenever the clips change. Each run is walked once.
#[must_use]
pub fn runs(clips: &[Clip], map: &TempoMap) -> Vec<Option<ClipRun>> {
    let mut table = vec![None; clips.len()];
    let mut idx = 0;
    while idx < clips.len() {
        let (head, tail) = run_ends(clips, idx, map);
        if head != tail {
            let run = ClipRun {
                head,
                tail,
                start: clips[head].start_tick,
                end: clips[tail].start_tick + clips[tail].length_ticks,
            };
            for slot in &mut table[head..=tail] {
                *slot = Some(run);
            }
        }
        idx = tail.max(idx) + 1;
    }
    table
}

/// The fade-in and fade-out clip `idx` plays — its run's, see
/// [`run_ends`] — worked out by the engine's own [`Ramps::of`] in the
/// recording's frames and laid back on the song's ticks for the screen, so
/// the curve drawn is the one heard. A fade reaching past the clip's ends
/// is drawn cut short there.
#[must_use]
pub fn drawn(clips: &[Clip], idx: usize, map: &TempoMap) -> (Option<DrawnFade>, Option<DrawnFade>) {
    let (head_idx, tail_idx) = run_ends(clips, idx, map);
    let (Some(head), Some(tail)) = (Seen::of(clips, head_idx, map), Seen::of(clips, tail_idx, map)) else { return (None, None) };
    let left = butting_before(clips, head_idx).filter(|_| head.heard.2.fades.crosses()).and_then(|i| Seen::of(clips, i, map));
    let right = butting_after(clips, tail_idx).and_then(|i| Seen::of(clips, i, map));
    let rate = head.heard.2.pcm.sample_rate;
    let ramps = Ramps::of(head.placed(), left.as_ref().map(Seen::placed), tail.placed(), right.as_ref().map(Seen::placed), frames_at(map, rate), rate as u32);
    let tick = |frame: f64| tick_after_frames(map, head.heard.0, frame.round() as i64, rate);
    // Shown on this clip only — but past its ends where it is heard there:
    // a crossfade into the run before the first piece, out of it after the
    // last.
    let (start, end) = clips.get(idx).map_or((0, 0), |c| (c.start_tick, c.start_tick + c.length_ticks));
    let lay = |r: Ramp, early: bool, late: bool| {
        let (from, to) = (tick(r.from), tick(r.to));
        let lo = if early { from } else { from.max(start) };
        let hi = if late { to } else { to.min(end) };
        DrawnFade { from, to, shape: r.shape, lo, hi }
    };
    let rise = ramps.rise.map(|r| lay(r, idx == head_idx, false));
    let fall = ramps.fall.map(|f| lay(f, false, idx == tail_idx));
    (rise, fall)
}

/// Where the crossfade on clip `idx`'s first tick sits, in ticks before
/// the seam and after it, or `None` when it has none or no hidden audio to
/// make one of.
#[must_use]
pub fn crossing_ticks(clips: &[Clip], idx: usize, map: &TempoMap) -> Option<(i64, i64)> {
    if !crossing_in(clips, idx) {
        return None;
    }
    reach(clips, idx, map, None)
}

/// Where a crossfade on clip `idx`'s first tick reaches, in ticks before
/// the seam and after it, by the engine's own [`crossing`]: as long as
/// it is set, or — `ticks` — as long as that.
fn reach(clips: &[Clip], idx: usize, map: &TempoMap, ticks: Option<i64>) -> Option<(i64, i64)> {
    let (left, mut right) = (Seen::of(clips, butting_before(clips, idx)?, map)?, Seen::of(clips, idx, map)?);
    if let Some(ticks) = ticks {
        right.heard.2.fades.cross = true;
        right.heard.2.fades.fade_in.ticks = ticks;
    }
    let rate = right.heard.2.pcm.sample_rate;
    let (ahead, behind, _) = crossing(left.placed(), right.placed(), frames_at(map, rate), rate as u32)?;
    let seam = right.heard.0;
    let tick = |frames: f64| tick_after_frames(map, seam, frames.round() as i64, rate);
    Some((seam - tick(-ahead), tick(behind) - seam))
}

/// Frames at `rate` between two song ticks, through the tempo map.
fn frames_at(map: &TempoMap, rate: f32) -> impl Fn(i64, i64) -> f64 + Copy + '_ {
    move |a, b| (map.seconds_at(b) - map.seconds_at(a)) * f64::from(rate)
}

/// Why clip `idx`'s fade-in cannot cross with the clip before it, in
/// words — or `None` when it can.
#[must_use]
pub fn cross_refusal(clips: &[Clip], idx: usize, map: &TempoMap) -> Option<&'static str> {
    let Some(left_idx) = butting_before(clips, idx) else {
        return Some("no clip ends where this one starts");
    };
    let (Some(left), Some(mut right)) = (Seen::of(clips, left_idx, map), Seen::of(clips, idx, map)) else {
        return Some("a recording here is missing");
    };
    // The engine's own test, at the recording's rate so a frame is a
    // frame, on the two as cut — the fades being set here aside.
    let rate = left.heard.2.pcm.sample_rate;
    let frames = frames_at(map, rate);
    let bare = |a: &ClipAudio| ClipAudio::plain(a.pcm.clone(), a.source_start, a.gain);
    if bare(&left.heard.2).plays_on(frames(left.heard.0, right.heard.0), &bare(&right.heard.2), rate as u32) {
        return Some("these pieces already join seamlessly");
    }
    right.heard.2.fades.cross = true;
    right.heard.2.fades.fade_in.ticks = right.heard.2.fades.fade_in.ticks.max(FIRST_TICKS);
    crossing(left.placed(), right.placed(), frames, rate as u32)
        .is_none()
        .then_some("no audio past the edges \u{b7} trim a clip first")
}

/// Clear the crossfade mark on every clip of `track` whose join has
/// broken — moved, trimmed or deleted away from the clip before — so it is
/// its own plain fade-in again, and a clip laid there later does not cross
/// unasked. Answers the clips changed.
pub fn settle(track: &mut TrackState) -> Vec<usize> {
    let broken: Vec<usize> = (0..track.clips.len())
        .filter(|&i| fades(&track.clips, i).is_some_and(|f| f.cross) && butting_before(&track.clips, i).is_none())
        .collect();
    for &i in &broken {
        if let Some(a) = track.clips[i].audio.as_mut() {
            a.fades.cross = false;
        }
    }
    broken
}

/// What a fade is, in words for the bottom bar: "fade in 1 beat · 500 ms ·
/// linear", "crossfade 1/8 · 62 ms · equal power". `edge` is the end of the
/// clip it is on — its first tick for a fade-in or a crossfade, its last
/// for a fade-out. Within the sixty columns of the smallest screen.
#[must_use]
pub fn words(end: FadeEnd, cross: bool, fade: Fade, edge: i64, map: &TempoMap) -> String {
    let what = if cross { "crossfade" } else { end.words() };
    if !fade.is_on() {
        return format!("{what} off");
    }
    let (from, to) = match end {
        FadeEnd::In => (edge, edge + fade.ticks),
        FadeEnd::Out => (edge - fade.ticks, edge),
    };
    let ms = (map.seconds_at(to) - map.seconds_at(from)) * 1000.0;
    let time = if ms < 1000.0 { format!("{ms:.0} ms") } else { format!("{:.1} s", ms / 1000.0) };
    format!("{what} {} \u{b7} {time} \u{b7} {}", length_words(map, from, to), fade.shape.name())
}

/// A fade's length the way a musician counts one: bars, then beats with a
/// beat's part as a fraction — "1¾ beats", "2 bars ½ beat" — and, off the
/// grid, beats to two places. Never in thirty-seconds.
fn length_words(map: &TempoMap, from: i64, to: i64) -> String {
    let sig = map.signature_at(from);
    let (bar, beat) = (sig.bar_ticks().max(1), sig.beat_ticks().max(1));
    let len = (to - from).max(0);
    let bars = len / bar;
    let rest = len % bar;
    let (whole, part) = (rest / beat, rest % beat);
    let glyph = [(1, 4, "\u{bc}"), (1, 2, "\u{bd}"), (3, 4, "\u{be}"), (1, 3, "\u{2153}"), (2, 3, "\u{2154}")]
        .into_iter()
        .find(|&(n, d, _)| part * d == beat * n)
        .map(|(_, _, g)| g);
    let beats = match (part, glyph) {
        (0, _) if whole == 0 => String::new(),
        (0, _) => format!("{whole} {}", if whole == 1 { "beat" } else { "beats" }),
        (_, Some(g)) if whole == 0 => format!("{g} beat"),
        (_, Some(g)) => format!("{whole}{g} beats"),
        (_, None) => format!("{:.2} beats", rest as f64 / beat as f64),
    };
    match (bars, beats.is_empty()) {
        (0, _) => beats,
        (_, true) => format!("{bars} {}", if bars == 1 { "bar" } else { "bars" }),
        (_, false) => format!("{bars} {} {beats}", if bars == 1 { "bar" } else { "bars" }),
    }
}

/// The shape a new crossfade takes: equal power — the right law for two
/// different sounds, which is what a crossfade usually joins.
pub const CROSS_SHAPE: FadeShape = FadeShape::EqualPower;

/// The length a fade or crossfade starts at when it had none: a beat.
pub const FIRST_TICKS: i64 = phosphor_core::transport::Transport::PPQ;

#[cfg(test)]
#[path = "audio_fade_tests.rs"]
mod tests;
