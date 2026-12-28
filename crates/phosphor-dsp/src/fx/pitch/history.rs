//! What the spectral engine feeds its stretcher from and through: the
//! input's history at the session's rate, a stretch of it as the
//! stretcher's input, the scratch its output lands in, and the stretcher
//! itself, made movable to the audio thread.

use audio_stretch::{AudioInput, AudioOutput, Stretch};

use super::latency::CHUNK;

/// The input at the session's rate, for the stretcher to be fed from.
pub(super) struct History {
    pub(super) data: [Vec<f32>; 2],
    pub(super) mask: usize,
}

impl History {
    pub(super) fn new(frames: usize) -> Self {
        let capacity = frames.max(CHUNK).next_power_of_two();
        Self { data: [vec![0.0; capacity], vec![0.0; capacity]], mask: capacity - 1 }
    }

    pub(super) fn at(&self, channel: usize, frame: i64) -> f32 {
        if frame < 0 { 0.0 } else { self.data[channel][frame as usize & self.mask] }
    }
}

/// A stretch of the history from `from` on, as the stretcher's input.
pub(super) struct From<'a> {
    pub(super) history: &'a History,
    pub(super) from: i64,
}

impl AudioInput<f32> for From<'_> {
    fn channels(&self) -> usize {
        2
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.history.at(channel, self.from + index as i64)
    }
}

/// The scratch one call's output lands in.
pub(super) struct Out<'a>(pub(super) &'a mut [Vec<f32>; 2]);

impl AudioOutput<f32> for Out<'_> {
    fn channels(&self) -> usize {
        2
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.0[channel][index]
    }

    fn set_sample(&mut self, channel: usize, index: usize, value: f32) {
        self.0[channel][index] = value;
    }
}

/// The stretcher, movable to the audio thread.
///
/// `Stretch` is not `Send` for one reason: the custom frequency map a
/// caller may give it is a boxed closure with no `Send` bound. This engine
/// never gives it one — `set_freq_map` allocates, and the pitch here comes
/// from the resampler — so the field stays `None` for the stretcher's whole
/// life, and everything else in it is plain owned buffers.
pub(super) struct Stretcher(pub(super) Stretch);

// SAFETY: see the type's notes — the only field that is not `Send` is the
// frequency map, which is never set, so the stretcher owns nothing that is
// tied to a thread. Read `Stretch`'s fields again on any upgrade of
// `audio-stretch`: a new field that is not `Send` would make this unsound.
unsafe impl Send for Stretcher {}
