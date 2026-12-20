//! Reading a playground file off the screen's thread: an MP3 of a whole
//! track is seconds of decoding on a Raspberry Pi, and the screen must
//! not stop for it. One thread a file, polled once a frame — the export's
//! pattern — with the tempo guessed on that thread too.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use phosphor_plugin::sample::SamplePcm;

use crate::stretch::guess;

/// A file read: its sound, and — when it was asked for — the tempo it was
/// made at and how many bars one time round is.
#[derive(Debug)]
pub struct Read {
    pub pcm: Arc<SamplePcm>,
    pub guess: Option<(f64, u32)>,
}

/// What a read guesses against: the song's tempo, and the quarter notes in
/// its bar. A slot from a saved song already knows its tempo and bars, and
/// is read without.
pub type GuessIn = Option<(f64, f64)>;

/// The files being read, by slot id.
#[derive(Debug, Default)]
pub struct Loader {
    running: Vec<(u16, JoinHandle<Result<Read, String>>)>,
    /// Reads that could not start, to be told at the next poll.
    failed: Vec<(u16, Result<Read, String>)>,
}

impl Clone for Loader {
    /// A copy of the song's state — undo's — reads nothing: the reading
    /// belongs to the live song.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Loader {
    /// Read `path` for slot `id`, guessing its tempo against `guess`.
    pub fn start(&mut self, id: u16, path: PathBuf, guess: GuessIn) {
        let reading = std::thread::Builder::new()
            .name("phosphor-load".into())
            .spawn(move || read(&path, guess));
        match reading {
            Ok(thread) => self.running.push((id, thread)),
            Err(why) => self.failed.push((id, Err(format!("no thread to read it on \u{b7} {why}")))),
        }
    }

    #[must_use]
    pub fn is_loading(&self, id: u16) -> bool {
        self.running.iter().any(|(at, _)| *at == id)
    }

    /// The reads that have finished, taken.
    pub fn poll(&mut self) -> Vec<(u16, Result<Read, String>)> {
        let mut done = std::mem::take(&mut self.failed);
        let mut index = 0;
        while index < self.running.len() {
            if self.running[index].1.is_finished() {
                let (id, thread) = self.running.swap_remove(index);
                done.push((id, joined(thread)));
            } else {
                index += 1;
            }
        }
        done
    }

    /// Wait for every read under way, for a test that needs the sound now.
    #[cfg(test)]
    pub fn wait(&mut self) {
        while self.running.iter().any(|(_, thread)| !thread.is_finished()) {
            std::thread::yield_now();
        }
    }
}

/// A finished read's answer; a decoder that panicked is a file that could
/// not be read, not a crash.
fn joined(thread: JoinHandle<Result<Read, String>>) -> Result<Read, String> {
    thread.join().unwrap_or_else(|_| Err("the file could not be decoded".into()))
}

/// Decode `path`, and guess its tempo and bars when asked: the sampler's
/// guess, from its name, its length and its beat; the song's tempo when
/// nothing says one. A loop is at least a bar.
fn read(path: &std::path::Path, guess_in: GuessIn) -> Result<Read, String> {
    let pcm = crate::audio_file::load_sound(path)?;
    let guess = guess_in.map(|(song_bpm, quarters_per_bar)| {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let frames = pcm.frames();
        let bpm = guess::guess(&name, &pcm, (0, frames), quarters_per_bar, song_bpm).map_or(song_bpm, |g| g.bpm);
        let bpm = crate::stretch::clamp_source_bpm(bpm);
        let seconds = frames as f64 / f64::from(pcm.sample_rate.max(1.0));
        (bpm, guess::bars_at(bpm, seconds, quarters_per_bar).round().max(1.0) as u32)
    });
    Ok(Read { pcm, guess })
}
