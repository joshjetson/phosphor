//! Audio clips, played: the sound on an audio track's timeline, read into
//! the track's own buffers in pass one — where an instrument track's
//! instrument plays. Everything after that point (inserts, fader, pan,
//! sends, meters, solo and mute) is the strip every track already has.
//!
//! # Time
//!
//! A clip starts at a tick, so it moves with its bar when the tempo
//! changes; its sound then plays at its own rate — a recording is not
//! stretched. So the one question asked of the song's clock is "how many
//! frames from the clip's first tick to this frame", answered through the
//! tempo map in seconds, and every frame after that is one more frame of
//! the recording.
//!
//! The playhead reads the transport's own position *and* its carried
//! fraction of a tick at the top of every block, so it is never a tick
//! adrift of the transport — and it moves through the block with the
//! transport's own exact arithmetic ([`Clock::advance`]), which is what
//! places the loop wrap on the very frame the transport takes it. The block
//! is split there, so the pass after the wrap carries straight on from the
//! frame where the one before it stopped. The block's `PlaybackWindow`
//! cannot serve: it ends a block at the loop end and starts the next at the
//! loop start, which is the right answer for events and a gap for sound.
//!
//! # Edges
//!
//! Every edge of what a clip plays gets a short fade — its start and end,
//! the loop's seams where a clip runs across them, the first frames after
//! playback starts mid-clip or jumps, and the frames after a stop that is
//! not a panic (a panic is a hard cut, see `Mixer::reset_all`) — so a
//! recording cut anywhere never clicks. The same idea as the sampler
//! voice's edge fade, at the length a clip edge wants. A region whose ends
//! are not cuts — a frozen track's render, which begins with the song —
//! says so (`MidiClip::edge_fades`), and keeps only the transport's fades:
//! a start inside it, a jump, a seam, a stop. Nor does the edge between
//! two clips the razor cut from one recording, where the second plays on
//! from the frame the first stops — see [`joins`].
//!
//! The player's own fades and crossfades ([`crate::fade`]) ride on top, as
//! ramps over a clip's frames (`clip_fades`): the edge fade stays under
//! them as a floor, and a crossfade carries a clip past its own ends into
//! the audio it hides. A clip with none plays exactly as it did before
//! fades existed.

use crate::clip::MidiClip;
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

use super::clip_fades;
use super::tempo_history::TempoHistory;

/// The fade at every edge of what a clip plays, in milliseconds.
pub(crate) const CLIP_FADE_MS: f64 = 5.0;

/// The song's clock, as audio clips read it: one tempo — the transport's
/// own, which the player can nudge while the song plays — or the map; or,
/// while the song follows a MIDI clock, the tempos it has played at (see
/// [`super::tempo_history`]).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Clock<'a> {
    Steady(u32),
    Map(&'a TempoMap),
    Followed(&'a TempoHistory),
}

impl Clock<'_> {
    fn centibpm_at(self, tick: i64) -> u32 {
        match self {
            Self::Steady(c) => c,
            Self::Map(map) => map.centibpm_at(tick),
            Self::Followed(history) => history.centibpm_at(tick),
        }
    }

    /// Seconds from the top of the song to `tick`. One binary search on a
    /// map or a followed clock's history; a division on one tempo.
    pub(super) fn seconds(self, tick: i64) -> f64 {
        match self {
            Self::Steady(c) => tick as f64 * 6000.0 / (f64::from(c.max(1)) * Transport::PPQ as f64),
            Self::Map(map) => map.seconds_at(tick),
            Self::Followed(history) => history.seconds_at(tick),
        }
    }

    /// Frames, fractional, from tick `from` to tick `to`.
    pub(crate) fn frames(self, from: i64, to: i64, rate: u32) -> f64 {
        (self.seconds(to) - self.seconds(from)) * f64::from(rate)
    }

    /// A carried fraction of a tick at `tick`, as frames.
    fn residual_frames(self, tick: i64, residual: u64) -> f64 {
        residual as f64 / (f64::from(self.centibpm_at(tick).max(1)) * Transport::PPQ as f64)
    }

    /// Where a playhead at `position`, carrying `residual`, is `frames`
    /// later — the transport's own arithmetic, round the loop when one is
    /// given, so the two can never disagree about where the playhead is.
    pub(crate) fn advance(
        self,
        position: i64,
        residual: u64,
        frames: u64,
        rate: u32,
        looped: Option<(i64, i64)>,
    ) -> (i64, u64) {
        match self {
            Self::Map(map) => {
                let (pos, residual) = map.advance_looping(position, residual, frames, rate, looped);
                (fold(pos, looped), residual)
            }
            // The playhead moves on at the tempo it is playing at now.
            Self::Followed(history) => Self::Steady(history.current()).advance(position, residual, frames, rate, looped),
            Self::Steady(c) => {
                let unit = 6000u128 * u128::from(rate.max(1));
                let numer = u128::from(frames) * u128::from(c) * Transport::PPQ as u128 + u128::from(residual);
                let delta = (numer / unit).min(i64::MAX as u128) as i64;
                (fold(position.saturating_add(delta), looped), (numer % unit) as u64)
            }
        }
    }

    /// The fewest frames that take a playhead at `position`, carrying
    /// `residual`, to `target` or past it — guessed from the clock and
    /// settled against [`Clock::advance`], so it is the frame the transport
    /// arrives on. The guess is all but always right; settling it gallops
    /// out from it and halves back in, so even a wild guess costs a few
    /// dozen steps rather than one per frame it was out.
    pub(crate) fn frames_until(self, position: i64, residual: u64, target: i64, rate: u32) -> u64 {
        if target <= position {
            return 0;
        }
        // No frames never reach a target ahead; `hi` always does.
        let reaches = |n: u64| n > 0 && self.advance(position, residual, n, rate, None).0 >= target;
        let guess = (self.frames(position, target, rate) - self.residual_frames(position, residual)).ceil();
        let guess = guess.max(1.0) as u64;
        let (mut lo, mut hi) = (guess - 1, guess);
        let mut step = 1u64;
        if reaches(lo) {
            while reaches(lo) {
                hi = lo;
                step = step.saturating_mul(2);
                lo = lo.saturating_sub(step);
            }
        } else {
            while !reaches(hi) {
                lo = hi;
                step = step.saturating_mul(2);
                hi = hi.saturating_add(step);
            }
        }
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if reaches(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }
}

/// The transport's fold of a playhead past the loop's end back into it.
pub(super) fn fold(pos: i64, looped: Option<(i64, i64)>) -> i64 {
    match looped {
        Some((start, end)) if pos >= end && end > start => start + (pos - end) % (end - start),
        _ => pos,
    }
}

/// The facts about one block that audio clips are read against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AudioBlock<'a> {
    pub frames: usize,
    pub playing: bool,
    /// The transport's position when the block began...
    pub position: i64,
    /// ...and the fraction of a tick it was carrying.
    pub residual: u64,
    pub clock: Clock<'a>,
    /// The loop's `(start, end)` when the transport is looping.
    pub loop_region: Option<(i64, i64)>,
    pub sample_rate: u32,
    /// The record switch is on — whether or not this block records.
    pub recording: bool,
    /// The punch's `(in, out)`, when the punch is on: what an armed track
    /// hears while it punches in. See `track_input::AutoInput`.
    pub punch: Option<(i64, i64)>,
}

impl AudioBlock<'_> {
    /// The frame, inside `frames` frames from a playhead at `position`
    /// carrying `residual`, on which the loop wraps — if it does.
    pub(crate) fn wrap_within(&self, position: i64, residual: u64, frames: usize) -> Option<usize> {
        let (_, end) = self.loop_region?;
        if position >= end {
            return None;
        }
        let at = self.clock.frames_until(position, residual, end, self.sample_rate) as usize;
        (at < frames).then_some(at)
    }
}

/// Where an audio track is reading its clips.
#[derive(Debug, Default)]
pub(crate) struct AudioPlayhead {
    /// Where the next block starts if nothing moves the transport — and,
    /// after a stop, where the fade-out reads on from. `None` when nothing
    /// is being read.
    cursor: Option<(i64, u64)>,
    /// Frames read since playback last started from a standstill or a
    /// jump — what fades a start in the middle of a clip.
    since_start: f64,
    /// Frames of fade still owed after a stop.
    tail: f64,
}

impl AudioPlayhead {
    /// Forget where it was, at once: a panic.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Add this block of the track's audio clips into `out_l`/`out_r`.
    ///
    /// `ring_from`: a stop at or after this tick lets the clips play on to
    /// their end instead of fading — a frozen track's region, where past
    /// the track's last note all that is left is the ring its instrument
    /// and inserts would go on making live. `None` on recordings.
    ///
    /// The clip scan is linear in the track's clips, once per block — the
    /// same walk MIDI clip playback makes — with a few binary searches of
    /// the tempo map each; then constant work per frame for each clip
    /// actually sounding.
    pub(crate) fn render(
        &mut self,
        clips: &[MidiClip],
        block: &AudioBlock,
        ring_from: Option<i64>,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let fade = (CLIP_FADE_MS * 1e-3 * f64::from(block.sample_rate)).max(1.0);
        let frames = block.frames.min(out_l.len()).min(out_r.len());
        if frames == 0 {
            return;
        }

        if block.playing {
            let start = (block.position, block.residual);
            if self.cursor != Some(start) {
                // A jump while playing: where it was fades out under where
                // it lands fading in, rather than being cut mid-waveform.
                // Only on a jump, and only the fade's few milliseconds.
                if let Some(old) = self.cursor {
                    let owed = fade.min(frames as f64).ceil() as usize;
                    self.read(clips, block, old, owed, fade, Some(fade), out_l, out_r);
                }
                self.since_start = 0.0;
            }
            let end = self.read(clips, block, start, frames, fade, None, out_l, out_r);
            // Stopped from here, the ring plays out whole; anywhere else,
            // a few milliseconds of fade.
            self.tail = if ring_from.is_some_and(|from| end.0 >= from) { f64::INFINITY } else { fade };
            self.cursor = Some(end);
            return;
        }

        // Stopped. A clip that was sounding fades out over the next few
        // milliseconds from where the playhead was, rather than being cut
        // mid-waveform by the stop.
        let Some(start) = self.cursor else { return };
        let owed = self.tail.min(frames as f64).ceil() as usize;
        if owed == 0 {
            self.cursor = None;
            return;
        }
        let end = self.read(clips, block, start, owed, fade, Some(self.tail), out_l, out_r);
        self.tail -= owed as f64;
        // A ring ends where the clips do. One clip on a frozen track, so
        // the walk is one comparison.
        let rung_out = self.tail.is_infinite()
            && clips.iter().all(|c| end.0 >= c.start_tick + c.length_ticks);
        self.cursor = (self.tail > 0.0 && !rung_out).then_some(end);
    }

    /// Read `frames` frames from `start`, splitting at the loop wrap, and
    /// answer where the playhead is after them. `tail` is the stop fade
    /// still owed, when this is one; a fade-out does not go round the loop.
    #[allow(clippy::too_many_arguments)]
    fn read(
        &mut self,
        clips: &[MidiClip],
        block: &AudioBlock,
        start: (i64, u64),
        frames: usize,
        fade: f64,
        tail: Option<f64>,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> (i64, u64) {
        let looped = block.loop_region.filter(|&(s, e)| e > s && tail.is_none());
        let (mut tick, mut residual) = start;
        let mut done = 0usize;
        while done < frames {
            let left = frames - done;
            let run = if looped.is_some() {
                block.wrap_within(tick, residual, left).map_or(left, |at| at.max(1))
            } else {
                left
            };
            let span = Span { first: done, frames: run, tick, residual, since_start: self.since_start, tail };
            for clip in clips {
                span.read_clip(clip, clips, block, looped, fade, out_l, out_r);
            }
            self.since_start += run as f64;
            (tick, residual) = block.clock.advance(tick, residual, run as u64, block.sample_rate, looped);
            done += run;
        }
        (tick, residual)
    }
}

/// A track's audio clips played off the audio thread, a stretch at a time
/// — exactly what the engine plays, crossfades, fades and razor joins
/// included, because it is the engine's own reader, its playhead carried
/// from one stretch to the next as the engine carries it from block to
/// block. For printing a comp.
pub struct ClipRender<'a> {
    clock: Clock<'a>,
    rate: u32,
    playhead: AudioPlayhead,
    position: i64,
    residual: u64,
}

impl<'a> ClipRender<'a> {
    /// Playing from song tick `from` at `rate` through `map`.
    #[must_use]
    pub fn new(map: &'a TempoMap, rate: u32, from: i64) -> Self {
        let clock = if map.is_constant() { Clock::Steady(map.base_centibpm()) } else { Clock::Map(map) };
        Self { clock, rate, playhead: AudioPlayhead::default(), position: from, residual: 0 }
    }

    /// The next frames of `clips` — in order of their start, as the engine
    /// holds them — added into `out_l`/`out_r`.
    pub fn render(&mut self, clips: &[MidiClip], out_l: &mut [f32], out_r: &mut [f32]) {
        const BLOCK: usize = 512;
        let frames = out_l.len().min(out_r.len());
        let mut done = 0;
        while done < frames {
            let n = BLOCK.min(frames - done);
            let block = AudioBlock {
                frames: n,
                playing: true,
                position: self.position,
                residual: self.residual,
                clock: self.clock,
                loop_region: None,
                sample_rate: self.rate,
                recording: false,
                punch: None,
            };
            self.playhead.render(clips, &block, None, &mut out_l[done..done + n], &mut out_r[done..done + n]);
            (self.position, self.residual) = self.clock.advance(self.position, self.residual, n as u64, self.rate, None);
            done += n;
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many times [`joins`] has been asked on this thread: what a test
    /// counts to see the run walk's work stay flat as a run grows.
    pub(super) static JOINS_ASKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Whether clip `after` plays on from the very frame clip `before` stops:
/// it starts on `before`'s last tick and [`ClipAudio::plays_on`] from it.
///
/// [`ClipAudio::plays_on`]: crate::clip::ClipAudio::plays_on
fn joins(before: &MidiClip, after: &MidiClip, clock: Clock, rate: u32) -> bool {
    #[cfg(test)]
    JOINS_ASKED.with(|n| n.set(n.get() + 1));
    if std::ptr::eq(before, after) {
        return false;
    }
    let (Some(a), Some(b)) = (&before.audio, &after.audio) else { return false };
    let seam = before.start_tick + before.length_ticks;
    after.start_tick == seam && a.plays_on(clock.frames(before.start_tick, seam, rate), b, rate)
}

/// The clip `clip` plays on from — the one ending on its first tick that
/// [`joins`] it — found by halving the track's clips, which the front end
/// keeps in order of their start. Out of order, the search may miss one:
/// the edge then fades as any other, never joins wrongly.
fn joined_before<'a>(clips: &'a [MidiClip], clip: &MidiClip, clock: Clock, rate: u32) -> Option<&'a MidiClip> {
    clip_fades::before(clips, clip).filter(|before| joins(before, clip, clock, rate))
}

/// The clip that plays on from `clip`, the other way round.
fn joined_after<'a>(clips: &'a [MidiClip], clip: &MidiClip, clock: Clock, rate: u32) -> Option<&'a MidiClip> {
    clip_fades::after(clips, clip).filter(|after| joins(clip, after, clock, rate))
}

/// The first and last clips of the run of razor pieces `clip` plays in
/// (itself twice, alone). Read in constant time from the run the front end
/// worked out when the clips last changed (`MidiClip::run`), checked
/// against the clips as they are; only a clip not told yet, or told
/// before a change it has not caught up with, is found the old way — a
/// walk of [`joins`] out from it, one lookup each way for a clip alone.
pub(super) fn run_ends<'a>(clips: &'a [MidiClip], clip: &'a MidiClip, clock: Clock, rate: u32) -> (&'a MidiClip, &'a MidiClip) {
    if let Some(run) = clip.run {
        if let (Some(head), Some(tail)) = (clips.get(run.head), clips.get(run.tail)) {
            let fits = head.start_tick == run.start
                && tail.start_tick + tail.length_ticks == run.end
                && head.start_tick <= clip.start_tick
                && clip.start_tick + clip.length_ticks <= run.end
                && head.audio.is_some()
                && tail.audio.is_some();
            if fits {
                return (head, tail);
            }
        }
    }
    let (mut head, mut tail) = (clip, clip);
    for _ in 0..clips.len() {
        match joined_before(clips, head, clock, rate) {
            Some(before) => head = before,
            None => break,
        }
    }
    for _ in 0..clips.len() {
        match joined_after(clips, tail, clock, rate) {
            Some(next) => tail = next,
            None => break,
        }
    }
    (head, tail)
}

/// A run of frames inside one block with no loop wrap in it.
struct Span {
    /// The first frame of the run in the block.
    first: usize,
    frames: usize,
    /// The playhead at the first frame: a tick and the fraction carried.
    tick: i64,
    residual: u64,
    since_start: f64,
    tail: Option<f64>,
}

impl Span {
    /// Read one of the track's `clips` into the run.
    #[allow(clippy::too_many_arguments)]
    fn read_clip(
        &self,
        clip: &MidiClip,
        clips: &[MidiClip],
        block: &AudioBlock,
        looped: Option<(i64, i64)>,
        fade: f64,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let Some(audio) = clip.audio.as_ref() else { return };
        let pcm = &audio.pcm;
        let total = pcm.frames() as f64;
        let source_start = audio.source_start as f64;
        if source_start >= total || clip.length_ticks <= 0 {
            return;
        }
        let rate = block.sample_rate;
        let clock = block.clock;
        // Source frames per engine frame: a 48 kHz file on a 44.1 kHz
        // device reads a little faster, or it plays sharp and long.
        let ratio = f64::from(pcm.sample_rate) / f64::from(rate.max(1));
        if ratio <= 0.0 {
            return;
        }

        // Everything in frames since the clip's first tick: where the run
        // starts, and the stretch of the clip that sounds.
        let (clip_start, clip_end) = (clip.start_tick, clip.start_tick + clip.length_ticks);
        let residual = clock.residual_frames(self.tick, self.residual);
        let own_frames = clock.frames(clip_start, clip_end, rate);
        // A clip the run cannot reach — give or take the frame a join below
        // can move an edge by — is passed by before anything is looked up.
        let rough = clock.frames(clip_start, self.tick, rate) + residual;
        if (rough >= own_frames + 2.0 || rough + self.frames as f64 <= -2.0)
            && !clip_fades::may_reach(clip, clip_start - self.tick, self.tick - clip_end)
        {
            return;
        }
        // Clips the razor cut from one recording play it as one: each is
        // read through the first of the run of them (`head`), so every
        // piece rounds the playhead the same way and the boundary between
        // two is one frame of the take — never a frame played twice or
        // skipped — and no fade marks it. The run's ends are read in
        // constant time from what the front end worked out (`run_ends`),
        // however many pieces it has.
        let (head, tail) = run_ends(clips, clip, clock, rate);
        let head_audio = head.audio.as_ref().unwrap_or(audio);
        let mut at = clock.frames(head.start_tick, self.tick, rate) + residual;
        // A recording at the device's own rate is read sample for sample:
        // the playhead's fraction of a frame is rounded away rather than
        // interpolated, which would soften the top end of every take.
        if ratio == 1.0 {
            at = at.round();
        }
        let shift = (source_start - head_audio.source_start as f64) / ratio;
        // The run's fades are read where the head's clock puts the frame,
        // before the piece's own shift, so every piece of a cut fade
        // evaluates the curve at the very number the uncut clip did.
        let head_at = at;
        at -= shift;
        // The transport's loop wrapping on the boundary is a cut after all.
        let loop_at = |tick: i64, edge: fn((i64, i64)) -> i64| looped.is_some_and(|l| edge(l) == tick);
        let joined_in = !std::ptr::eq(head, clip) && !loop_at(clip_start, |l| l.0);
        let after = joined_after(clips, clip, clock, rate).filter(|_| !loop_at(clip_end, |l| l.1));
        let clip_frames = match after.and_then(|a| a.audio.as_ref()) {
            Some(next) => (next.source_start as f64 - source_start) / ratio,
            // Its own end, where the head's clock puts it: the end the
            // recording had before it was cut.
            None if !std::ptr::eq(head, clip) => clock.frames(head.start_tick, clip_end, rate) - shift,
            None => own_frames,
        };
        let joined_out = after.is_some();
        // The run's fades — the fade-in its head's, the fade-out its
        // tail's — and how far a crossfade carries its first or
        // last piece past the run's ends into the audio it hides.
        let ramps = clip_fades::ramps(head, tail, clips, clock, rate);
        let reaches_before = std::ptr::eq(head, clip) && ramps.from < 0.0;
        let reaches_after = std::ptr::eq(tail, clip) && ramps.to - shift > clip_frames;
        let mut from = if reaches_before { ramps.from } else { 0.0 };
        let mut to = if reaches_after { ramps.to - shift } else { clip_frames };
        // The recording runs out before the clip does when the clip was
        // drawn longer than the take...
        to = to.min((total - source_start) / ratio);
        // ...and begins after the clip does when it is a later take
        // stacked on an earlier one: silence until it starts. Nor does a
        // crossfade reach before the recording's first frame.
        from = from.max(-source_start / ratio);
        // The interpolator reads no earlier than the first frame heard: the
        // head of a run of razor cuts, or where a crossfade reaches back to.
        let first_heard = (head_audio.source_start as f64).min(source_start + from * ratio).max(0.0);
        // A clip running across a loop seam is faded at the seam, so the
        // wrap is a seam rather than a click.
        //
        // Which of the two ends is a seam is remembered: a seam always
        // fades, a region's own edge only when the region asks for it.
        let (mut seam_from, mut seam_to) = (false, false);
        // A crossfade's reach counts: the loop's start falling in the audio
        // a clip plays before its own start is a seam too.
        if let Some((loop_start, loop_end)) = looped {
            let inside = |seam: f64, from: f64, to: f64| from < seam && seam < to;
            if clip_start < loop_start && clip_end > loop_start
                || reaches_before && inside(clock.frames(clip_start, loop_start, rate), from, to)
            {
                let seam = clock.frames(clip_start, loop_start, rate);
                seam_from = seam >= from;
                from = from.max(seam);
            }
            if clip_end > loop_end && clip_start < loop_end
                || reaches_after && inside(clock.frames(clip_start, loop_end, rate), from, to)
            {
                let seam = clock.frames(clip_start, loop_end, rate);
                seam_to = seam <= to;
                to = to.min(seam);
            }
        }
        if to <= at || from >= at + self.frames as f64 {
            return;
        }
        // A join is an edge of the clip itself: not one a later take, a
        // take run out or a loop seam has moved.
        let fades_in = clip.edge_fades && !(joined_in && from == 0.0);
        let fades_out = clip.edge_fades && !(joined_out && to == clip_frames);

        for i in 0..self.frames {
            let offset = at + i as f64;
            if offset < from || offset >= to {
                continue;
            }
            let into = if fades_in || seam_from { offset - from } else { f64::INFINITY };
            let left = if fades_out || seam_to { to - offset } else { f64::INFINITY };
            // A start of playback fades in — unless, on a region with no
            // edge fades, it started on the region's own first frame,
            // where nothing was cut.
            let since = self.since_start + i as f64;
            let cut_in = clip.edge_fades || offset - since > from;
            let started = if cut_in { since } else { f64::INFINITY };
            let mut edge = into.min(left).min(started) / fade;
            if let Some(tail) = self.tail {
                edge = edge.min((tail - i as f64) / fade);
            }
            // The anti-click fade stays a floor under the player's own — the
            // quieter of the two — so even a fade a tick long cannot click,
            // and a long one is heard as drawn. With no fades of the
            // player's the ramps are exactly one.
            let gain = (edge.clamp(0.0, 1.0) as f32).min(ramps.gain_at(head_at + i as f64)) * audio.gain;
            if gain == 0.0 {
                continue;
            }
            let source = source_start + offset * ratio;
            let (l, r) = pcm.read_cubic(source, first_heard, total);
            let at = self.first + i;
            out_l[at] += l * gain;
            out_r[at] += r * gain;
        }
    }
}
