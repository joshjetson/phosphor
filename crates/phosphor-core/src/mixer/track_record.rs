//! An audio track's recorder, on the audio thread.
//!
//! The same edges the MIDI recorder keeps — the moment recording starts,
//! the loop wrap, the stop, a pass thrown away by undo — but where the MIDI
//! recorder builds a clip here, this one only marks them: the input goes
//! raw into the track's [`RecordTap`](crate::record_tap::RecordTap) and the
//! writer thread turns the stream into takes. Every armed audio track
//! records; there is no "the one the keyboard is playing" for a microphone.

use super::audio_clips::AudioBlock;
use super::input_block::Inputs;
use super::AudioTrack;
use crate::record_tap::TakeMark;

/// Input still sent after a stop, in seconds: the end of a take arrives
/// late by the round trip, and the writer has to have it to finish the
/// take where the player stopped playing. The longest delay a take can
/// carry is the longest round trip measured (under a second) plus the
/// nudge's whole range (a tenth), so a little more than that.
const TAIL_SECONDS: f64 = 1.2;

/// Where an audio track's recorder is.
#[derive(Debug, Default)]
pub(super) struct AudioRecorder {
    /// A take is being recorded.
    active: bool,
    /// Frames of input still owed to the writer after a stop.
    tail: usize,
    /// Where the last block recorded began, and whether the loop wrapped
    /// inside it: a block that starts behind it, with no wrap inside the
    /// last, is a pass begun on its first frame — the block the mixer cuts
    /// at the wrap (see `loop_split`).
    last_start: Option<i64>,
    wrapped: bool,
}

impl AudioTrack {
    /// This block's share of the recording: the edges, then the input.
    ///
    /// The track's input is the interface's block or the computer's sound,
    /// as it chooses — or empty when there is none, recorded as silence so
    /// the take keeps time. Constant work per frame; nothing allocates.
    pub(super) fn record_audio(&mut self, inputs: Inputs<'_>, block: &AudioBlock, recording: bool, discard: bool) {
        let start = block.position;
        let should = block.playing && recording && self.handle.config.is_armed();
        let choice = self.handle.config.input();
        let input = inputs.of(choice);
        let computer = choice.is_computer();
        let Some(tap) = self.tap.as_mut() else { return };
        let rec = &mut self.recorder;

        if should && !rec.active {
            tap.mark(TakeMark::Start { frame: tap.frame(), tick: start, channels: choice.channels(), computer });
            rec.active = true;
            (rec.last_start, rec.wrapped) = (None, false);
        } else if !should && rec.active {
            tap.mark(TakeMark::Stop { frame: tap.frame() });
            rec.active = false;
            rec.tail = (TAIL_SECONDS * f64::from(block.sample_rate)) as usize;
        }
        if discard && rec.active {
            let restart = block.loop_region.is_none().then_some(start);
            tap.mark(TakeMark::Discard { frame: tap.frame(), restart });
        }

        let frames = if rec.active { block.frames } else { rec.tail.min(block.frames) };
        if frames == 0 {
            return;
        }
        // The frame of this block the loop wraps at, if it does — the same
        // split the playhead makes, from the same start.
        let inside = block
            .loop_region
            .filter(|_| rec.active)
            .and_then(|(loop_start, _)| Some((block.wrap_within(start, block.residual, frames)?, loop_start)));
        let went_round = rec.active && !rec.wrapped && rec.last_start.is_some_and(|last| start < last);
        let wrap = match block.loop_region {
            Some((loop_start, _)) if went_round => Some((0, loop_start)),
            _ => inside,
        };
        (rec.last_start, rec.wrapped) = (rec.active.then_some(start), inside.is_some());
        // The block's input is the whole block's frames, however many of
        // them are recorded, so its width is read off that.
        let width = (input.len() / block.frames.max(1)).max(1);
        for i in 0..frames {
            if let Some((at, loop_start)) = wrap {
                if i == at {
                    tap.mark(TakeMark::Wrap { frame: tap.frame(), tick: loop_start, channels: choice.channels(), computer });
                }
            }
            let (l, r) = input.get(i * width..(i + 1) * width).map_or((0.0, 0.0), |frame| choice.frame(frame));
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
        if let Some(tap) = self.tap.as_mut() {
            tap.mark(TakeMark::Stop { frame: tap.frame() });
        }
        self.recorder.active = false;
        self.recorder.tail = (TAIL_SECONDS * sample_rate) as usize;
    }
}
