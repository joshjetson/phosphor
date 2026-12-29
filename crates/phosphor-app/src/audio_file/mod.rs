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

pub use part::{copy_whole, free_space, part_path, reserve, PartDir, PartFile};
pub use phosphor_core::safe_file::sync_folder;
pub use wav::{is_full, wav_bytes, write_pcm, Depth, WavFile, WAV_MOST_BYTES};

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

/// [`load_sound`] from a reader already open on the file `path` names,
/// `len` bytes long — the path says which decoder, and is what the error
/// begins with — a WAV held to `max_frames`, an MP3 to its own hour.
pub fn read_sound(source: impl std::io::Read, path: &Path, max_frames: u32, len: Option<u64>) -> Result<crate::sampler::wav::Decoded, String> {
    if is_mp3(path) {
        let pcm = mp3::decode(source).map_err(|why| format!("{}: {why}", path.display()))?;
        Ok(crate::sampler::wav::Decoded { pcm, cut_short: false })
    } else {
        crate::sampler::wav::read_wav(source, path, max_frames, len)
    }
}
