//! What an audio track's clip holds: one or more recorded takes of the same
//! bars, which one is playing, and the clip's own gain and trim.
//!
//! A clip on an audio track is an ordinary [`super::Clip`] — moved, trimmed,
//! copied, deleted and undone by the same roads as any other — with one of
//! these riding on it. Loop passes recorded into the same bars stack here as
//! takes rather than merging the way MIDI overdubs do: two performances of
//! a vocal summed together are not a better vocal.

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
    /// Frames at the head of the file that come before the clip's first
    /// tick: the round trip through the interface the recording was
    /// delayed by. Skipping them is what puts the take on the beat.
    pub latency: u64,
}

impl PartialEq for AudioTake {
    /// The same take is the same buffer, not an equal one: comparing two
    /// minutes of audio sample by sample on every undo checkpoint is the
    /// cost this avoids, and two separate recordings that happen to match
    /// are still two recordings.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.latency == other.latency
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
    /// Frames trimmed off the front by moving the clip's left edge, on top
    /// of each take's own latency.
    pub trim: u64,
    /// Clip gain, linear.
    pub gain: f32,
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
            source_start: take.latency + self.trim,
            gain: self.gain,
        })
    }

    /// Stack a new take on top and play it.
    pub fn push_take(&mut self, take: AudioTake) {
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
    /// and only the edge moves. A recording does not follow the tempo, so
    /// the ticks become frames at the tempo the edit is made at.
    pub fn shift_start(&mut self, ticks: i64, bpm: f64) {
        let Some(rate) = self.active_take().and_then(|t| t.pcm.as_ref()).map(|p| f64::from(p.sample_rate)) else {
            return;
        };
        let frames = ticks as f64 * 60.0 / (bpm.max(1.0) * Transport::PPQ as f64) * rate;
        self.trim = (self.trim as f64 + frames).round().max(0.0) as u64;
    }

    /// Every buffer this clip holds, every take included — what has to stay
    /// alive while the engine might be playing any of them.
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
            latency: 100,
        }
    }

    #[test]
    fn the_engine_plays_the_active_take_past_its_latency_and_trim() {
        let mut clip = AudioClip::of_take(take(10));
        clip.push_take(take(20));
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
        assert_eq!(clip.trim, 24_000);
        clip.shift_start(-Transport::PPQ * 4, 120.0);
        assert_eq!(clip.trim, 0, "the trim cannot go before the take");
    }
}
