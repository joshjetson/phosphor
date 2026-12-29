//! An audio track's share of the interface input: its meter, and — armed,
//! with monitoring on — the input itself, heard through the track's strip
//! like everything else the track plays.
//!
//! While a punch records, the track hears what a singer punching in needs
//! (the auto-input of Pro Tools and Logic): the old take up to the punch-in,
//! the input inside the punch — where the old take is being replaced and
//! goes quiet — and the old take again after the punch-out. Each switch is
//! a ramp over one block, so neither side clicks in or out.

use std::sync::atomic::Ordering;

use super::audio_clips::AudioBlock;
use super::AudioTrack;
use crate::audio_input::{CHANNELS, CLIP_LEVEL};

/// How loud an armed track's clips and its input are while it punches,
/// each 0 to 1 — where the last block left them.
#[derive(Debug, Clone, Copy)]
pub(super) struct AutoInput {
    clips: f32,
    input: f32,
}

impl Default for AutoInput {
    fn default() -> Self {
        Self { clips: 1.0, input: 1.0 }
    }
}

/// A gain going from one value to another across a block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ramp {
    pub from: f32,
    pub to: f32,
}

impl Ramp {
    const WHOLE: Self = Self { from: 1.0, to: 1.0 };

    /// The gain on frame `i` of `frames`: the far end on the last frame.
    #[inline]
    fn at(self, i: usize, frames: usize) -> f32 {
        self.from + (self.to - self.from) * (i + 1) as f32 / frames.max(1) as f32
    }
}

impl AutoInput {
    /// This block's ramps for the clips and the input of a track that is
    /// `armed`: whole, as always, unless the punch is recording; then the
    /// clips inside the punch and the input outside it go quiet.
    pub(super) fn step(&mut self, block: &AudioBlock, armed: bool) -> (Ramp, Ramp) {
        let (clips, input) = match block.punch {
            Some((start, end)) if block.playing && block.recording && armed => {
                if (start..end).contains(&block.position) { (0.0, 1.0) } else { (1.0, 0.0) }
            }
            _ => (1.0, 1.0),
        };
        let ramps = (Ramp { from: self.clips, to: clips }, Ramp { from: self.input, to: input });
        *self = Self { clips, input };
        ramps
    }
}

impl AudioTrack {
    /// The clips this block read into the track's buffers, turned by
    /// `ramp` — nothing to do at all when it is whole.
    pub(super) fn ride_clips(&mut self, frames: usize, ramp: Ramp) {
        if ramp == Ramp::WHOLE {
            return;
        }
        for (i, (l, r)) in self.buf_l[..frames].iter_mut().zip(&mut self.buf_r[..frames]).enumerate() {
            let g = ramp.at(i, frames);
            *l *= g;
            *r *= g;
        }
    }

    /// Meter this block's `input` (inputs 1 and 2 interleaved, or empty
    /// when there is none), and add it to the track's buffers when the
    /// track is armed and monitoring, turned by `ramp`. Constant work per
    /// frame.
    pub(super) fn take_input(&mut self, input: &[f32], frames: usize, vu_release: f32, ramp: Ramp) {
        let config = &self.handle.config;
        if input.len() < frames * CHANNELS {
            self.handle.input_vu.publish(0.0, 0.0, vu_release);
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
                let g = ramp.at(i, frames);
                self.buf_l[i] += l * g;
                self.buf_r[i] += r * g;
            }
        }
        self.handle.input_vu.publish(peak_l, peak_r, vu_release);
        if peak_l.max(peak_r) >= CLIP_LEVEL {
            self.handle.input_clipped.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::audio_clips::Clock;

    fn block(position: i64, recording: bool) -> AudioBlock<'static> {
        AudioBlock {
            frames: 4,
            playing: true,
            position,
            residual: 0,
            clock: Clock::Steady(12_000),
            loop_region: None,
            sample_rate: 48_000,
            recording,
            punch: Some((100, 200)),
        }
    }

    #[test]
    fn a_punch_hears_the_old_take_outside_and_the_input_inside_ramped() {
        let mut auto = AutoInput::default();
        assert_eq!(auto.step(&block(50, true), true), (Ramp::WHOLE, Ramp { from: 1.0, to: 0.0 }));
        // Into the punch: the old take ramps out as the input ramps in.
        let (clips, input) = auto.step(&block(100, true), true);
        assert_eq!((clips, input), (Ramp { from: 1.0, to: 0.0 }, Ramp { from: 0.0, to: 1.0 }));
        assert!((clips.at(3, 4)).abs() < 1e-6 && (input.at(3, 4) - 1.0).abs() < 1e-6);
        assert!(clips.at(0, 4) > 0.0, "the old take cut off on the punch-in's first frame");
        // Out past it, and the record switch off: everything whole again.
        assert_eq!(auto.step(&block(200, true), true).0, Ramp { from: 0.0, to: 1.0 });
        assert_eq!(auto.step(&block(250, false), true), (Ramp::WHOLE, Ramp { from: 0.0, to: 1.0 }));
        assert_eq!(auto.step(&block(150, true), false), (Ramp::WHOLE, Ramp::WHOLE), "an unarmed track was punched");
    }
}
