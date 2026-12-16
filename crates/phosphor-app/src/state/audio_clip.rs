//! What an audio track's clip holds: one or more recorded takes of the same
//! bars, which one is playing, and the clip's own gain and trim.
//!
//! A clip on an audio track is an ordinary [`super::Clip`] — moved, trimmed,
//! copied, deleted and undone by the same roads as any other — with one of
//! these riding on it. Loop passes recorded into the same bars stack here as
//! takes rather than merging the way MIDI overdubs do: two performances of
//! a vocal summed together are not a better vocal.
//!
//! # Where a take sits
//!
//! A recording does not follow the tempo, so a take is placed by frames:
//! `skip` is the frame of its file heard at the clip's first tick, before
//! any trim. The interface's round trip makes it positive — the head of the
//! file is the delay before the sound arrived — and a take that began after
//! the clip did makes it negative, silence until the take starts. Moving the
//! clip's left edge moves `trim`, the same for every take.

use std::path::PathBuf;
use std::sync::Arc;

use phosphor_core::clip::ClipAudio;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

/// One recorded performance.
#[derive(Debug, Clone)]
pub struct AudioTake {
    /// Where the file is, as the session stores it: relative to the
    /// session for a recording in its sidecar. A recording made before the
    /// song was ever saved names its scratch file until the save moves it.
    pub path: PathBuf,
    /// The audio, or `None` when the file was missing on load. A missing
    /// take keeps its place and its clip — drawn red, silent — so moving a
    /// folder back brings it back.
    pub pcm: Option<Arc<SamplePcm>>,
    /// The frame of the file heard at the clip's first tick, before the
    /// clip's trim — see the module's notes.
    pub skip: i64,
}

impl PartialEq for AudioTake {
    /// The same take is the same buffer, not an equal one: comparing two
    /// minutes of audio sample by sample on every undo checkpoint is the
    /// cost this avoids, and two separate recordings that happen to match
    /// are still two recordings.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.skip == other.skip
            && match (&self.pcm, &other.pcm) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// The recording side of an audio track's clip.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioClip {
    /// Every take, oldest first; the newest is the one on top.
    pub takes: Vec<AudioTake>,
    /// Which take plays.
    pub active: usize,
    /// Frames the left edge has moved by, later positive.
    pub trim: i64,
    /// Clip gain, linear.
    pub gain: f32,
}

/// Frames a span of ticks lasts at `bpm` and `rate` — a recording's own
/// clock, which does not follow the tempo once it is made.
#[must_use]
pub fn ticks_to_frames(ticks: i64, bpm: f64, rate: f32) -> i64 {
    (ticks as f64 * 60.0 / (bpm.max(1.0) * Transport::PPQ as f64) * f64::from(rate)).round() as i64
}

/// Ticks a span of frames lasts at `bpm` and `rate` — the other way round.
#[must_use]
pub fn frames_to_ticks(frames: i64, bpm: f64, rate: f32) -> i64 {
    (frames as f64 / f64::from(rate.max(1.0)) * bpm * Transport::PPQ as f64 / 60.0).round() as i64
}

impl AudioClip {
    /// The loudest a clip's gain goes, +12 dB — the sampler's ceiling, for
    /// the same reason: past the end of the travel is a level the player
    /// cannot turn back down by hand.
    pub const MAX_GAIN: f32 = 4.0;

    /// A clip of one take, at unity, playing it.
    #[must_use]
    pub fn of_take(take: AudioTake) -> Self {
        Self { takes: vec![take], active: 0, trim: 0, gain: 1.0 }
    }

    /// The take that plays.
    #[must_use]
    pub fn active_take(&self) -> Option<&AudioTake> {
        self.takes.get(self.active)
    }

    /// Whether the take that plays has no audio behind it.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        self.active_take().is_none_or(|t| t.pcm.is_none())
    }

    /// What the engine plays for this clip, or `None` when the take is
    /// missing — the clip keeps its place and stays silent.
    #[must_use]
    pub fn engine(&self) -> Option<ClipAudio> {
        let take = self.active_take()?;
        Some(ClipAudio {
            pcm: Arc::clone(take.pcm.as_ref()?),
            source_start: take.skip + self.trim,
            gain: self.gain,
        })
    }

    /// Stack a take recorded from song tick `take_start` onto this clip,
    /// which starts at `clip_start`, on top, playing. `skip` is the take's
    /// own — the frames of interface delay at its head.
    pub fn stack(&mut self, mut take: AudioTake, take_start: i64, clip_start: i64, bpm: f64) {
        let rate = take.pcm.as_ref().map_or(48_000.0, |p| p.sample_rate);
        take.skip += ticks_to_frames(clip_start - take_start, bpm, rate) - self.trim;
        self.takes.push(take);
        self.active = self.takes.len() - 1;
    }

    /// Play the take `steps` away from the one playing, stopping at either
    /// end. Answers whether it moved.
    pub fn step_take(&mut self, steps: i32) -> bool {
        let last = self.takes.len().saturating_sub(1) as i64;
        let next = (self.active as i64 + i64::from(steps)).clamp(0, last) as usize;
        let moved = next != self.active;
        self.active = next;
        moved
    }

    /// The clip's first tick moved by `ticks` (later is positive): what it
    /// plays from moves with it, so the sound stays where it was in time
    /// and only the edge moves. The ticks become frames at the tempo the
    /// edit is made at.
    pub fn shift_start(&mut self, ticks: i64, bpm: f64) {
        let rate = self.takes.iter().find_map(|t| t.pcm.as_ref()).map_or(48_000.0, |p| p.sample_rate);
        self.trim += ticks_to_frames(ticks, bpm, rate);
    }

    /// Every buffer this clip holds, every take included.
    pub fn buffers(&self) -> impl Iterator<Item = &Arc<SamplePcm>> {
        self.takes.iter().filter_map(|t| t.pcm.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(frames: usize) -> AudioTake {
        AudioTake {
            path: PathBuf::from("t.wav"),
            pcm: Some(Arc::new(SamplePcm { data: vec![0.5; frames], channels: 1, sample_rate: 48_000.0 })),
            skip: 100,
        }
    }

    #[test]
    fn the_engine_plays_the_active_take_past_its_skip_and_trim() {
        let mut clip = AudioClip::of_take(take(10));
        clip.stack(take(20), 0, 0, 120.0);
        clip.trim = 5;
        let engine = clip.engine().unwrap();
        assert_eq!(engine.pcm.frames(), 20, "the newest take is on top");
        assert_eq!(engine.source_start, 105);
        assert!(clip.step_take(-1));
        assert_eq!(clip.engine().unwrap().pcm.frames(), 10);
        assert!(!clip.step_take(-1), "stepping past the oldest take moved");
    }

    #[test]
    fn a_missing_take_keeps_its_place_and_plays_nothing() {
        let mut gone = take(10);
        gone.pcm = None;
        let clip = AudioClip::of_take(gone);
        assert!(clip.is_missing());
        assert!(clip.engine().is_none());
    }

    #[test]
    fn moving_the_left_edge_moves_what_plays_from_by_the_same_time() {
        let mut clip = AudioClip::of_take(take(96_000));
        // One beat at 120 bpm is half a second: 24 000 frames at 48 kHz.
        clip.shift_start(Transport::PPQ, 120.0);
        assert_eq!(clip.engine().unwrap().source_start, 100 + 24_000);
        // Past the head of the take is silence before it, not a clamp.
        clip.shift_start(-Transport::PPQ * 2, 120.0);
        assert_eq!(clip.engine().unwrap().source_start, 100 - 24_000);
    }

    /// A take that began a beat after the clip, stacked on a trimmed clip,
    /// still sounds at the tick it was played on.
    #[test]
    fn a_later_take_stacked_on_a_clip_plays_where_it_was_played() {
        let mut clip = AudioClip::of_take(take(96_000));
        clip.trim = 1_000;
        clip.stack(take(48_000), Transport::PPQ, 0, 120.0);
        // At the clip's first tick the new take is a beat (24 000 frames)
        // away from starting, less its own 100 frames of delay.
        assert_eq!(clip.engine().unwrap().source_start, 100 - 24_000);
    }
}
