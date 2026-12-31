//! An audio track's share of the interface input: its meter, and — armed,
//! with monitoring on — the input itself, heard through the track's strip
//! like everything else the track plays.
//!
//! While a punch records, the track hears what a singer punching in needs
//! (the auto-input of Pro Tools and Logic): the old take up to the punch-in,
//! the input inside the punch — where the old take is being replaced and
//! goes quiet — and the old take again after the punch-out. Each switch is
//! a ramp of [`SWITCH_SECONDS`], the same length at any block size, so
//! neither side clicks in or out.

use std::sync::atomic::Ordering;

use super::audio_clips::AudioBlock;
use super::input_block::Inputs;
use super::AudioTrack;
use crate::audio_input::{CLIP_LEVEL, LEAST_WIDTH};

/// How long auto-input takes to switch between the old take and the
/// input: five milliseconds, a clip edge's own fade.
pub(super) const SWITCH_SECONDS: f32 = 0.005;

/// How loud an armed track's clips and its input are while it punches,
/// each 0 to 1, where each is going, and how far a frame moves them.
#[derive(Debug, Clone, Copy)]
pub(super) struct AutoInput {
    clips: f32,
    input: f32,
    aim: (f32, f32),
    per_frame: f32,
}

impl Default for AutoInput {
    fn default() -> Self {
        Self { clips: 1.0, input: 1.0, aim: (1.0, 1.0), per_frame: 1.0 }
    }
}

/// `gain` a frame's step towards `aim`.
#[inline]
fn towards(gain: &mut f32, aim: f32, step: f32) -> f32 {
    *gain = if *gain < aim { (*gain + step).min(aim) } else { (*gain - step).max(aim) };
    *gain
}

impl AutoInput {
    /// Where this block takes the clips and the input of a track that is
    /// `armed`: whole, as always, unless the punch is recording; then the
    /// clips inside the punch and the input outside it go quiet.
    pub(super) fn aim(&mut self, block: &AudioBlock, armed: bool) {
        self.aim = match block.punch {
            Some((start, end)) if block.playing && block.recording && armed => {
                if (start..end).contains(&block.position) { (0.0, 1.0) } else { (1.0, 0.0) }
            }
            _ => (1.0, 1.0),
        };
        self.per_frame = 1.0 / (SWITCH_SECONDS * block.sample_rate as f32).max(1.0);
    }

    /// Whether the clips are whole and staying so: nothing to do.
    fn clips_whole(&self) -> bool {
        self.clips == 1.0 && self.aim.0 == 1.0
    }
}

impl AudioTrack {
    /// The clips this block read into the track's buffers, turned by where
    /// auto-input has them — nothing to do at all while they are whole.
    pub(super) fn ride_clips(&mut self, frames: usize) {
        let mut auto = self.auto_input;
        if auto.clips_whole() {
            return;
        }
        for (l, r) in self.buf_l[..frames].iter_mut().zip(&mut self.buf_r[..frames]) {
            let g = towards(&mut auto.clips, auto.aim.0, auto.per_frame);
            *l *= g;
            *r *= g;
        }
        self.auto_input.clips = auto.clips;
    }

    /// Meter this block of the track's input — the interface's inputs
    /// interleaved, or the computer's sound, as the track chooses; empty
    /// when there is none — and add it to the track's buffers when the
    /// track is armed and monitoring, turned by where auto-input has it.
    /// Constant work per frame.
    pub(super) fn take_input(&mut self, inputs: Inputs<'_>, frames: usize, vu_release: f32) {
        let config = &self.handle.config;
        let choice = config.input();
        let input = inputs.of(choice);
        if frames == 0 || input.len() < frames * LEAST_WIDTH {
            self.handle.input_vu.publish(0.0, 0.0, vu_release);
            return;
        }
        let width = input.len() / frames;
        let monitor = config.is_armed() && config.is_monitoring();
        let mut auto = self.auto_input;
        let (mut peak_l, mut peak_r) = (0.0f32, 0.0f32);
        for (i, frame) in input.chunks_exact(width).take(frames).enumerate() {
            let (l, r) = choice.frame(frame);
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
            if monitor {
                let g = towards(&mut auto.input, auto.aim.1, auto.per_frame);
                self.buf_l[i] += l * g;
                self.buf_r[i] += r * g;
            }
        }
        self.auto_input.input = auto.input;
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
            frames: 64,
            playing: true,
            position,
            residual: 0,
            clock: Clock::Steady(12_000),
            loop_region: None,
            sample_rate: 44_100,
            recording,
            punch: Some((100, 200)),
        }
    }

    /// Into the punch the old take goes and the input comes, each over
    /// five milliseconds — 220 frames at 44.1 kHz — whatever the block:
    /// part way after a 64-frame block, all the way after four.
    #[test]
    fn a_punch_switches_to_the_input_over_five_milliseconds_at_any_block() {
        let mut auto = AutoInput::default();
        auto.aim(&block(50, true), true);
        assert_eq!(auto.aim, (1.0, 0.0), "outside the punch the input is not quiet");
        auto.aim(&block(100, true), true);
        assert_eq!(auto.aim, (0.0, 1.0));
        let (mut clips, mut input) = (1.0f32, 0.0f32);
        for _ in 0..64 {
            towards(&mut clips, auto.aim.0, auto.per_frame);
            towards(&mut input, auto.aim.1, auto.per_frame);
        }
        assert!(clips > 0.6 && clips < 0.8, "after a block the old take is at {clips}");
        assert!((clips + input - 1.0).abs() < 1e-5);
        for _ in 0..64 * 3 {
            towards(&mut clips, auto.aim.0, auto.per_frame);
        }
        assert_eq!(clips, 0.0, "the switch takes longer than five milliseconds");
        auto.aim(&block(150, true), false);
        assert_eq!(auto.aim, (1.0, 1.0), "an unarmed track was punched");
        auto.aim(&block(250, false), true);
        assert_eq!(auto.aim, (1.0, 1.0), "with recording off the track was punched");
    }
}
