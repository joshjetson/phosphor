//! Audio tracks: a voice, a guitar or a microphone recorded from the audio
//! interface onto the timeline, and played back.
//!
//! An audio track is an ordinary track strip — inserts, fader, pan, sends,
//! meters, solo and mute — with recordings on its clips instead of notes
//! and no instrument in its slot. A WAV or MP3 imported onto one
//! ([`import`]) becomes a recording like any other. The engine side reads the clips in
//! `phosphor_core::mixer` (its `audio_clips`); what a clip holds is
//! [`crate::state::AudioClip`]; this module is everything else the
//! application knows about them.

pub mod computer;
pub mod devices;
pub mod files;
pub mod import;
pub mod peaks;
pub mod pins;
pub mod recorder;
pub mod scratch;
pub mod session;
pub mod setup;

/// The on-disk spelling of an audio track's `instrument_type`.
///
/// The field names what is in the track's slot, and an audio track has
/// nothing there — so the word that says so is stored instead, and a build
/// from before audio tracks skips the track rather than misreading it.
pub const KEY: &str = "audio";

/// The longest recording an audio track opens, in frames: as long as a WAV
/// can be. A recording is held whole in memory while it is made, so one
/// that could be recorded can be opened in the same memory; a ceiling below
/// that would make a long take record and then refuse to come back. Not
/// split into takes at a ceiling either — that saves no memory, and puts
/// seams in a performance.
pub const MAX_FRAMES: u32 = u32::MAX;
