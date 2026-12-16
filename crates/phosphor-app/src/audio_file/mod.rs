//! Writing audio files: whole or not there at all.
//!
//! Shared by everything that writes sound to disk — the export, and the
//! sampler's recorded takes beside a session — so a file is written one way
//! however it was made. Reading a WAV is the sampler's (`sampler::wav`).

pub mod part;
pub mod wav;

pub use part::{free_space, part_path, sync_folder, PartFile};
pub use wav::{wav_bytes, Depth, WavFile};
