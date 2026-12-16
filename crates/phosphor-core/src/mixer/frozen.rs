//! A frozen track: its own sound, rendered once, played back in place of
//! its instrument and its inserts.
//!
//! The audio is the track's strip output — after its inserts, before its
//! fader — so the fader, pan, mute, solo and sends go on working live on
//! it, the way Ableton's and Logic's freeze leave the mixer alone. It was
//! rendered from the top of the song, so frame `n` of it is the moment the
//! transport reaches `n` frames into a song played from bar 1: a playhead
//! that has run on without a break reads the next frames in order, and one
//! that has jumped — a start, a loop's wrap, a section jump — is put back
//! on the frame its tick falls on.
//!
//! The minimal player an audio region needs too: one buffer, read from a
//! frame. When audio tracks bring a region player, a frozen track is one
//! region from bar 1 and this goes.

use phosphor_plugin::sample::SamplePcm;

use super::AudioTrack;
use crate::pattern::PlaybackWindow;
use crate::tempo_map::TempoMap;

/// A read point that has to be found from the playhead's tick: audio that
/// has just arrived, mid-song or not.
pub(super) const FIND_AGAIN: u64 = u64::MAX;

impl AudioTrack {
    /// Whether this track plays frozen audio this block.
    pub(super) fn is_frozen(&self) -> bool {
        self.frozen.is_some()
    }

    /// Where the frozen audio is read from this block: carried on from the
    /// last block while the playhead runs on, found again from the tick
    /// when it has jumped. Serial, before the blocks are spread over the
    /// cores — the one place the window and the map are to hand.
    pub(super) fn place_frozen(&mut self, window: &PlaybackWindow, playing: bool, map: &TempoMap, rate: u32) {
        if self.frozen.is_some() && playing && (!window.is_continuous() || self.frozen_at == FIND_AGAIN) {
            self.frozen_at = map.frames_between(0, window.from().max(0), rate);
        }
    }

    /// The frozen audio into the strip's output — and into the key tap,
    /// so a track keyed off this one hears it — moving the read point on
    /// while the transport plays. Silence when stopped or past the end.
    pub(super) fn play_frozen(&mut self, frames: usize, playing: bool) {
        let Some(pcm) = self.frozen.as_deref() else { return };
        let out = (&mut self.work_l[..frames], &mut self.work_r[..frames]);
        read_stereo(pcm, (playing && self.frozen_at != FIND_AGAIN).then_some(self.frozen_at), out);
        self.buf_l[..frames].copy_from_slice(&self.work_l[..frames]);
        self.buf_r[..frames].copy_from_slice(&self.work_r[..frames]);
        if playing && self.frozen_at != FIND_AGAIN {
            self.frozen_at += frames as u64;
        }
    }
}

/// `pcm` from frame `at` into the two halves, stereo or mono, silence past
/// its end or with no read point. Bounds-checked by construction: a frame
/// is read only while it is inside the buffer.
fn read_stereo(pcm: &SamplePcm, at: Option<u64>, (left, right): (&mut [f32], &mut [f32])) {
    left.fill(0.0);
    right.fill(0.0);
    let Some(at) = at else { return };
    let channels = usize::from(pcm.channels.max(1));
    let total = pcm.frames();
    for i in 0..left.len() {
        let frame = at + i as u64;
        if frame >= total {
            break;
        }
        let base = frame as usize * channels;
        left[i] = pcm.data[base];
        right[i] = pcm.data[base + channels - 1];
    }
}
