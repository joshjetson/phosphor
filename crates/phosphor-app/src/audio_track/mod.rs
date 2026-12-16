//! Audio tracks: a voice, a guitar or a microphone recorded from the audio
//! interface onto the timeline, and played back.
//!
//! An audio track is an ordinary track strip — inserts, fader, pan, sends,
//! meters, solo and mute — with recordings on its clips instead of notes
//! and no instrument in its slot. The engine side reads the clips in
//! `phosphor_core::mixer` (its `audio_clips`); what a clip holds is
//! [`crate::state::AudioClip`]; this module is everything else the
//! application knows about them.

pub mod peaks;
pub mod pins;
pub mod recorder;
pub mod session;
pub mod setup;

/// The on-disk spelling of an audio track's `instrument_type`.
///
/// The field names what is in the track's slot, and an audio track has
/// nothing there — so the word that says so is stored instead, and a build
/// from before audio tracks skips the track rather than misreading it.
pub const KEY: &str = "audio";

/// The longest recording an audio track opens, in frames: half an hour at
/// 48 kHz. Long enough for a whole take of a whole song; a bound all the
/// same, because the decode lands in memory on the screen's thread.
pub const MAX_FRAMES: u32 = 48_000 * 60 * 30;
