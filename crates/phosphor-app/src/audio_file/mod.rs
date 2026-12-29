//! Audio files: written whole or not there at all, and read.
//!
//! Shared by everything that writes sound to disk — the export, and the
//! sampler's recorded takes beside a session — so a file is written one way
//! however it was made. Reading a WAV is the sampler's (`sampler::wav`);
//! reading an MP3 is here ([`mp3`]), and [`load_sound`] reads either.

pub mod mp3;
pub mod part;
pub mod wav;

use std::path::Path;
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

pub use part::{free_space, part_path, PartDir, PartFile};
pub use phosphor_core::safe_file::sync_folder;
pub use wav::{is_full, wav_bytes, Depth, WavFile, WAV_MOST_BYTES};

/// Whether `path` names an MP3, by its extension in any case.
#[must_use]
pub fn is_mp3(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
}

/// Decode a WAV or an MP3, by its extension, to the PCM every player
/// shares. Slow for a long MP3: call it off the screen's thread, as the
/// playground's loader does. The error is a sentence for the status bar.
pub fn load_sound(path: &Path) -> Result<Arc<SamplePcm>, String> {
    if is_mp3(path) {
        mp3::load_mp3(path)
    } else {
        crate::sampler::wav::load_wav(path)
    }
}
