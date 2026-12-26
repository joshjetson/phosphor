//! Wavetables in and out of files.
//!
//! # Reading one
//!
//! A file's frame size is found in this order, the first that answers:
//!
//! 1. a WAV's `clm ` chunk ([`riff`]), which also says whether frames
//!    blend smoothly;
//! 2. a `.wt` file's header ([`surge`]);
//! 3. a `-WT` and a number in the file's name — `pads-WT1024.wav` — the
//!    hint some synths' exports carry;
//! 4. a length that is two or more whole frames of 2048 points, as most
//!    table files without a chunk are laid out;
//! 5. a single cycle: anything shorter than two frames is one frame;
//! 6. otherwise the player is asked.
//!
//! Any frame size is taken: a frame of any length becomes a 2048-point
//! frame by its harmonics when the table is built, which is exact for a
//! cycle. At most 256 frames are kept, the first.
//!
//! # Writing one
//!
//! 32-bit float, 2048-point frames, a `clm ` chunk: a file the common
//! wavetable synths read as a table, so a player can take theirs elsewhere.

pub mod library;
pub mod riff;
pub mod surge;

use std::path::Path;

use phosphor_dsp::wavetable::table::build;
use phosphor_plugin::wavetable::{Wavetable, FRAME, MAX_FRAMES};

/// What a file holds, as a table's points.
#[derive(Debug, Clone, PartialEq)]
pub enum Contents {
    /// Frames of `frame` points each, blended smoothly or stepped.
    Frames { points: Vec<f32>, frame: usize, smooth: bool },
    /// Points whose frame size the file does not say: the player is asked.
    AskFrameSize { points: Vec<f32> },
}

/// A table file's name, as the table is called: its stem.
#[must_use]
pub fn table_name(path: &Path) -> String {
    path.file_stem().map_or_else(|| "table".to_string(), |s| s.to_string_lossy().into_owned())
}

/// What the file at `path` holds.
///
/// # Errors
///
/// Words for a player when it cannot be read or is not a sound.
pub fn read(path: &Path) -> Result<Contents, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("wt") => {
            let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
            let (points, frame) = surge::read(&bytes)?;
            Ok(Contents::Frames { points, frame, smooth: true })
        }
        Some("mp3") => {
            let pcm = crate::audio_file::load_sound(path)?;
            let channels = usize::from(pcm.channels.max(1));
            let points = pcm.data.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
            Ok(detect(points, &table_name(path), None))
        }
        _ => {
            let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
            let wav = riff::read(&bytes)?;
            Ok(detect(wav.samples, &table_name(path), wav.clm.as_deref()))
        }
    }
}

/// Points' frame size, by the rules in the module notes (but the `.wt`
/// header, which [`read`] answers itself).
#[must_use]
pub fn detect(points: Vec<f32>, name: &str, clm: Option<&str>) -> Contents {
    if let Some((frame, smooth)) = clm.and_then(riff::clm_frames) {
        return Contents::Frames { points, frame, smooth: smooth.unwrap_or(true) };
    }
    if let Some(frame) = name_hint(name) {
        return Contents::Frames { points, frame, smooth: true };
    }
    let len = points.len();
    if len >= 2 * FRAME && len.is_multiple_of(FRAME) {
        return Contents::Frames { points, frame: FRAME, smooth: true };
    }
    if (2..2 * FRAME).contains(&len) {
        return Contents::Frames { points, frame: len, smooth: true };
    }
    Contents::AskFrameSize { points }
}

/// The frame size a `-WT` and a number in a name gives.
fn name_hint(name: &str) -> Option<usize> {
    let lower = name.to_ascii_lowercase();
    let at = lower.rfind("-wt")? + 3;
    let digits: String = lower[at..].chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&n: &usize| n >= 2)
}

/// A table built from `points` in frames of `frame`: whole frames only, the
/// first 256. `None` where not one whole frame is there.
#[must_use]
pub fn build_table(name: &str, points: &[f32], frame: usize, smooth: bool) -> Option<Wavetable> {
    let frames = (points.len() / frame.max(2)).min(MAX_FRAMES);
    if frame < 2 || frames == 0 {
        return None;
    }
    let points: Vec<f64> = points[..frames * frame].iter().map(|&p| f64::from(p)).collect();
    Some(build::from_cycles(name, &points, frame, smooth))
}

/// A table's file: its frames as [`riff::write`] lays them out.
#[must_use]
pub fn table_bytes(table: &Wavetable) -> Vec<u8> {
    riff::write(table.cycles(), FRAME, table.smooth())
}

#[cfg(test)]
mod tests;
