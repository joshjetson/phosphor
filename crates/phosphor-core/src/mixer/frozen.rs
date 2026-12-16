//! A frozen track: its own sound, rendered once, played in place of its
//! instrument and its inserts.
//!
//! The rendering is one audio region from the top of the song, and it is
//! played by the audio tracks' own player ([`super::audio_clips`]) — the
//! same reading through the tempo map, the same exact split at a loop's
//! wrap, the same short fades at a start, a jump, a seam and a stop. The
//! audio is the track's strip output, after its inserts and before its
//! fader, so the fader, pan, mute, solo and sends go on working live on
//! it, the way Ableton's and Logic's freeze leave the mixer alone.

use super::AudioTrack;

impl AudioTrack {
    /// Whether this track plays frozen audio.
    pub(super) fn is_frozen(&self) -> bool {
        self.frozen.is_some()
    }

    /// The frozen region, read into the track's buffers by
    /// [`AudioTrack::render_source`], is already what its inserts made: it
    /// goes straight to the fader's side.
    pub(super) fn frozen_strip(&mut self, frames: usize) {
        self.work_l[..frames].copy_from_slice(&self.buf_l[..frames]);
        self.work_r[..frames].copy_from_slice(&self.buf_r[..frames]);
    }
}
