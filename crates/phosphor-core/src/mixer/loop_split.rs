//! A block that goes round the loop, played as two.
//!
//! A block's window of song time stops at the loop's end, so what the loop
//! starts with — the downbeat of a bar looped, the kick of a sixteenth —
//! used to wait for the next block, heard up to a whole block late: with
//! a 512-frame buffer, 11 ms late one pass and on time the next, a flam
//! that a one-bar loop hides and a sixteenth looped cannot. So the block
//! is cut on the very frame the playhead wraps, as a count-in's last block
//! is cut on its downbeat: the first part plays to the loop's end, the
//! playhead is moved round (`Transport::advance_ahead`), and the second
//! part starts at the loop's start, its notes on their own frames. Audio
//! clips already split at the wrap inside a block, on the same frame, so
//! they play exactly as before. A loop shorter than the buffer — a
//! thirty-second at a fast tempo, a 4096-frame device — goes round more
//! than once in one block, and is cut at every wrap.
//!
//! Not while a section jump waits (its window ends the block where it
//! lands) or a MIDI clock is followed (the follower moves the playhead).

use super::audio_clips::Clock;
use super::*;

impl Mixer {
    /// The frame, inside this callback's `frames`, on which the playhead
    /// wraps round the loop — when it does, and the block is one to cut
    /// there. One search of a handful of steps (`Clock::frames_until`);
    /// nothing allocated.
    pub(super) fn loop_wrap_in(&self, transport: &Transport, frames: usize) -> Option<usize> {
        if !transport.is_playing() || !transport.is_looping() || self.follow.on() || transport.pending_jump().is_some() {
            return None;
        }
        let (start, end) = (transport.loop_start(), transport.loop_end());
        let position = transport.position_ticks();
        if end <= start || position >= end {
            return None;
        }
        let clock = if self.tempo_map.is_constant() { Clock::Steady(transport.tempo_centi()) } else { Clock::Map(&self.tempo_map) };
        let at = clock.frames_until(position, transport.residual(), end, self.sample_rate) as usize;
        (at > 0 && at < frames).then_some(at)
    }
}
