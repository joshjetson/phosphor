//! Audio clips, played: the sound on an audio track's timeline, read into
//! the track's own buffers in pass one — where an instrument track's
//! instrument plays. Everything after that point (inserts, fader, pan,
//! sends, meters, solo and mute) is the strip every track already has.
//!
//! # Time
//!
//! The playhead keeps its own fractional position in ticks rather than
//! re-reading the transport every block. The transport's position is a
//! whole number of ticks, and a tick is about twenty-five samples at
//! 120 bpm: reading a recording from the rounded position would jump the
//! sound back and forth by up to a tick at every block edge. The cursor is
//! carried on from block to block, and only when the transport is somewhere
//! else — a start, a locate — does it take the transport's word.
//!
//! The loop wrap is split inside the block, at the frame the song reaches
//! the loop end, so the pass after the wrap carries straight on from the
//! frame where the one before it stopped. The block's `PlaybackWindow`
//! cannot serve here: it ends a block at the loop end and starts the next
//! at the loop start, which is the right answer for events and a gap for
//! sound.
//!
//! # Edges
//!
//! Every edge of what a clip plays gets a short fade — its start and end,
//! the loop's seams where a clip runs across them, the first frames after
//! playback starts mid-clip, and the frames after a stop — so a recording
//! cut anywhere never clicks. The same idea as the sampler voice's edge
//! fade, at the length a clip edge wants.

use crate::clip::MidiClip;

/// The fade at every edge of what a clip plays, in milliseconds.
pub(crate) const CLIP_FADE_MS: f64 = 5.0;

/// How far the transport may be from the playhead's own cursor, in ticks,
/// for a block to count as carrying on.
///
/// The transport rounds its position down to a whole tick, so a playhead
/// that is keeping up trails it by under one; anything more is the playhead
/// having been moved.
const CONTINUITY_TICKS: f64 = 2.0;

/// Whole frames from a song position until `ticks` later is reached: the
/// first frame at or past it. A distance that is a whole number of frames
/// but for the last bits of a float is that whole number — the transport's
/// own arithmetic is exact, and a wrap one frame late is a frame in the
/// wrong pass.
pub(crate) fn frames_until(ticks: f64, ticks_per_sample: f64) -> f64 {
    (ticks / ticks_per_sample - 1e-6).ceil()
}

/// The facts about one block that audio clips are read against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AudioBlock {
    pub frames: usize,
    pub playing: bool,
    /// The transport's position when the block began.
    pub position: i64,
    pub ticks_per_sample: f64,
    /// The loop's `(start, end)` when the transport is looping.
    pub loop_region: Option<(i64, i64)>,
    pub sample_rate: f64,
}

/// Where an audio track is reading its clips.
#[derive(Debug, Default)]
pub(crate) struct AudioPlayhead {
    /// The song position of the next frame, in fractional ticks. `None`
    /// when nothing is being read.
    cursor: Option<f64>,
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

    /// The song position of this block's first frame, in fractional ticks:
    /// the playhead's own when it is carrying on, the transport's when it
    /// has started or been moved. What playback reads from, and what a
    /// recording on the same track is placed by.
    pub(crate) fn block_start(&self, block: &AudioBlock) -> f64 {
        self.carries_on(block).unwrap_or(block.position as f64)
    }

    /// The playhead's own position, when the transport agrees with it.
    fn carries_on(&self, block: &AudioBlock) -> Option<f64> {
        let position = block.position as f64;
        self.cursor.filter(|c| (c - position).abs() <= CONTINUITY_TICKS)
    }

    /// Add this block of the track's audio clips into `out_l`/`out_r`.
    ///
    /// The clip scan is linear in the track's clips, once per block — the
    /// same walk MIDI clip playback makes — and then constant work per frame
    /// for each clip actually sounding.
    pub(crate) fn render(&mut self, clips: &[MidiClip], block: &AudioBlock, out_l: &mut [f32], out_r: &mut [f32]) {
        let tps = block.ticks_per_sample;
        let fade = (CLIP_FADE_MS * 1e-3 * block.sample_rate).max(1.0);
        let frames = block.frames.min(out_l.len()).min(out_r.len());
        if tps <= 0.0 || frames == 0 {
            return;
        }

        if block.playing {
            let cursor = self.carries_on(block).unwrap_or_else(|| {
                self.since_start = 0.0;
                block.position as f64
            });
            self.tail = fade;
            let end = self.read(clips, block, cursor, frames, fade, None, out_l, out_r);
            self.cursor = Some(end);
            return;
        }

        // Stopped. A clip that was sounding fades out over the next few
        // milliseconds from where the playhead was, rather than being cut
        // mid-waveform by the stop.
        let Some(cursor) = self.cursor else { return };
        let owed = self.tail.min(frames as f64).ceil() as usize;
        if owed == 0 {
            self.cursor = None;
            return;
        }
        let end = self.read(clips, block, cursor, owed, fade, Some(self.tail), out_l, out_r);
        self.tail -= owed as f64;
        self.cursor = (self.tail > 0.0).then_some(end);
    }

    /// Read `frames` frames from `cursor`, splitting at the loop wrap, and
    /// answer where the next block carries on from. `tail` is the stop fade
    /// still owed, when this is one.
    #[allow(clippy::too_many_arguments)]
    fn read(
        &mut self,
        clips: &[MidiClip],
        block: &AudioBlock,
        mut cursor: f64,
        frames: usize,
        fade: f64,
        tail: Option<f64>,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> f64 {
        let tps = block.ticks_per_sample;
        let looping = block.loop_region.filter(|&(start, end)| end > start && tail.is_none());
        let mut done = 0usize;
        while done < frames {
            let mut run = frames - done;
            if let Some((loop_start, loop_end)) = looping {
                let loop_end = loop_end as f64;
                if cursor >= loop_end {
                    cursor = loop_start as f64 + (cursor - loop_end);
                }
                let to_wrap = frames_until(loop_end - cursor, tps).max(1.0) as usize;
                run = run.min(to_wrap);
            }
            let span = Span { first: done, frames: run, tick: cursor };
            for clip in clips {
                span.read_clip(clip, block, fade, self.since_start, tail, out_l, out_r);
            }
            self.since_start += run as f64;
            cursor += run as f64 * tps;
            done += run;
        }
        if let Some((loop_start, loop_end)) = looping {
            if cursor >= loop_end as f64 {
                cursor = loop_start as f64 + (cursor - loop_end as f64);
            }
        }
        cursor
    }
}

/// A run of frames inside one block with no loop wrap in it.
struct Span {
    /// The first frame of the run in the block.
    first: usize,
    frames: usize,
    /// The song position of the first frame, in fractional ticks.
    tick: f64,
}

impl Span {
    #[allow(clippy::too_many_arguments)]
    fn read_clip(
        &self,
        clip: &MidiClip,
        block: &AudioBlock,
        fade: f64,
        since_start: f64,
        tail: Option<f64>,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let Some(audio) = clip.audio.as_ref() else { return };
        let pcm = &audio.pcm;
        let tps = block.ticks_per_sample;
        let total = pcm.frames() as f64;
        let source_start = audio.source_start as f64;
        if source_start >= total || clip.length_ticks <= 0 {
            return;
        }
        // Source frames per engine frame: a 48 kHz file on a 44.1 kHz
        // device reads a little faster, or it plays sharp and long.
        let ratio = f64::from(pcm.sample_rate) / block.sample_rate;
        if ratio <= 0.0 {
            return;
        }

        let clip_start = clip.start_tick as f64;
        let mut start = clip_start;
        let mut end = (clip.start_tick + clip.length_ticks) as f64;
        // The recording runs out before the clip does when the clip was
        // drawn longer than the take...
        end = end.min(clip_start + (total - source_start) / ratio * tps);
        // ...and begins after the clip does when it is a later take
        // stacked on an earlier one: silence until it starts.
        if source_start < 0.0 {
            start = start.max(clip_start - source_start / ratio * tps);
        }
        // A clip running across a loop seam is faded at the seam, so the
        // wrap is a seam rather than a click.
        if let (Some((loop_start, loop_end)), None) = (block.loop_region, tail) {
            let (loop_start, loop_end) = (loop_start as f64, loop_end as f64);
            if start < loop_start && end > loop_start {
                start = loop_start;
            }
            if end > loop_end && start < loop_end {
                end = loop_end;
            }
        }
        let span_end = self.tick + self.frames as f64 * tps;
        if end <= self.tick || start >= span_end {
            return;
        }

        for i in 0..self.frames {
            let tick = self.tick + i as f64 * tps;
            if tick < start || tick >= end {
                continue;
            }
            let into = (tick - start) / tps;
            let left = (end - tick) / tps;
            let mut edge = into.min(left).min(since_start + i as f64) / fade;
            if let Some(tail) = tail {
                edge = edge.min((tail - i as f64) / fade);
            }
            let gain = edge.clamp(0.0, 1.0) as f32 * audio.gain;
            if gain == 0.0 {
                continue;
            }
            let source = source_start + (tick - clip_start) / tps * ratio;
            let (l, r) = pcm.read_cubic(source, source_start.max(0.0), total);
            let at = self.first + i;
            out_l[at] += l * gain;
            out_r[at] += r * gain;
        }
    }
}
