//! An audio track's share of the interface input: its meter, and — armed,
//! with monitoring on — the input itself, heard through the track's strip
//! like everything else the track plays.

use std::sync::atomic::Ordering;

use super::{publish_vu, AudioTrack};
use crate::audio_input::{CHANNELS, CLIP_LEVEL};

impl AudioTrack {
    /// Meter this block's `input` (inputs 1 and 2 interleaved, or empty
    /// when there is none), and add it to the track's buffers when the
    /// track is armed and monitoring. Constant work per frame.
    pub(super) fn take_input(&mut self, input: &[f32], frames: usize) {
        let config = &self.handle.config;
        if input.len() < frames * CHANNELS {
            publish_vu(&self.handle.input_vu, 0.0, 0.0);
            return;
        }
        let choice = config.input();
        let monitor = config.is_armed() && config.is_monitoring();
        let (mut peak_l, mut peak_r) = (0.0f32, 0.0f32);
        for (i, pair) in input.as_chunks::<CHANNELS>().0.iter().take(frames).enumerate() {
            let (l, r) = choice.frame(pair);
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
            if monitor {
                self.buf_l[i] += l;
                self.buf_r[i] += r;
            }
        }
        publish_vu(&self.handle.input_vu, peak_l, peak_r);
        if peak_l.max(peak_r) >= CLIP_LEVEL {
            self.handle.input_clipped.store(true, Ordering::Relaxed);
        }
    }
}
