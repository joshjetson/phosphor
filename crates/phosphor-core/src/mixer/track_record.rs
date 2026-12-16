//! An audio track's recorder, on the audio thread.
//!
//! The same edges the MIDI recorder keeps — the moment recording starts,
//! the loop wrap, the stop, a pass thrown away by undo — but where the MIDI
//! recorder builds a clip here, this one only marks them: the input goes
//! raw into the track's [`RecordTap`](crate::record_tap::RecordTap) and the
//! writer thread turns the stream into takes. Every armed audio track
//! records; there is no "the one the keyboard is playing" for a microphone.

use super::audio_clips::AudioBlock;
use super::AudioTrack;
use crate::audio_input::CHANNELS;
use crate::record_tap::TakeMark;

/// Input still sent after a stop, in seconds: the end of a take arrives
/// late by the round trip, and the writer has to have it to finish the
/// take where the player stopped playing. A quarter of a second is more
/// than any interface's round trip plus the nudge's whole range.
const TAIL_SECONDS: f64 = 0.25;

/// Where an audio track's recorder is.
#[derive(Debug, Default)]
pub(super) struct AudioRecorder {
    /// A take is being recorded.
    active: bool,
    /// Frames of input still owed to the writer after a stop.
    tail: usize,
}

impl AudioTrack {
    /// This block's share of the recording: the edges, then the input.
    ///
    /// `input` is the interface's block (inputs 1 and 2 interleaved), or
    /// empty when there is none — recorded as silence, so the take keeps
    /// time. Constant work per frame; nothing allocates.
    pub(super) fn record_audio(&mut self, input: &[f32], block: &AudioBlock, recording: bool, discard: bool) {
        let start = self.playhead.block_start(block);
        let should = block.playing && recording && self.handle.config.is_armed();
        let choice = self.handle.config.input();
        let Some(tap) = self.tap.as_deref_mut() else { return };
        let rec = &mut self.recorder;

        if should && !rec.active {
            tap.mark(TakeMark::Start { frame: tap.frame(), tick: start.round() as i64, channels: choice.channels() });
            rec.active = true;
        } else if !should && rec.active {
            tap.mark(TakeMark::Stop { frame: tap.frame() });
            rec.active = false;
            rec.tail = (TAIL_SECONDS * block.sample_rate) as usize;
        }
        if discard && rec.active {
            let restart = block.loop_region.is_none().then(|| start.round() as i64);
            tap.mark(TakeMark::Discard { frame: tap.frame(), restart });
        }

        let frames = if rec.active { block.frames } else { rec.tail.min(block.frames) };
        if frames == 0 {
            return;
        }
        // The frame of this block the loop wraps at, if it does — the same
        // split the playhead makes, from the same start.
        let wrap = block.loop_region.filter(|_| rec.active).and_then(|(loop_start, loop_end)| {
            let to_end = loop_end as f64 - start;
            let at = super::audio_clips::frames_until(to_end, block.ticks_per_sample);
            (to_end > 0.0 && at < frames as f64).then_some((at as usize, loop_start))
        });
        for i in 0..frames {
            if let Some((at, loop_start)) = wrap {
                if i == at {
                    tap.mark(TakeMark::Wrap { frame: tap.frame(), tick: loop_start, channels: choice.channels() });
                }
            }
            let (l, r) = input.get(i * CHANNELS..(i + 1) * CHANNELS).map_or((0.0, 0.0), |pair| choice.frame(pair));
            tap.push(l, r);
        }
        if !rec.active {
            rec.tail -= frames;
        }
    }

    /// A panic: a recording in progress ends here, its tail still to come.
    pub(super) fn stop_recording_audio(&mut self, sample_rate: f64) {
        if !self.recorder.active {
            return;
        }
        if let Some(tap) = self.tap.as_deref_mut() {
            tap.mark(TakeMark::Stop { frame: tap.frame() });
        }
        self.recorder.active = false;
        self.recorder.tail = (TAIL_SECONDS * sample_rate) as usize;
    }
}
