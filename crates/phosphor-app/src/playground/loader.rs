//! Reading a playground file off the screen's thread: an MP3 of a whole
//! track is seconds of decoding on a Raspberry Pi, and the screen must
//! not stop for it. One worker thread reads the files in the order they
//! were asked for — a crate of fifty dropped at once is fifty reads one
//! after another, not fifty threads fighting the audio for four cores —
//! and its answers are collected once a frame, the tempo guessed on that
//! thread too.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use phosphor_plugin::sample::SamplePcm;

use crate::stretch::guess;

/// A file read: its sound, and — when it was asked for — what the reading
/// guessed of it.
#[derive(Debug)]
pub struct Read {
    pub pcm: Arc<SamplePcm>,
    pub guess: Option<Guess>,
}

/// The tempo a file was made at, how many bars one time round is from its
/// first downbeat, and where that downbeat is, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guess {
    pub bpm: f64,
    pub bars: u32,
    pub downbeat: f64,
}

/// What a read guesses against: the song's tempo, and the quarter notes in
/// its bar. A slot from a saved song already knows its tempo and bars, and
/// is read without.
pub type GuessIn = Option<(f64, f64)>;

type Answer = (u16, Result<Read, String>);

#[derive(Debug, Default)]
struct Worker {
    /// Where reads are asked for; the thread starts with the first.
    jobs: Option<Sender<(u16, PathBuf, GuessIn)>>,
    answers: Option<Receiver<Answer>>,
    /// The slots asked for and not answered yet.
    pending: Vec<u16>,
    /// Answers held for the next poll: reads that could not be asked for,
    /// and a test's waited-for ones.
    ready: Vec<Answer>,
}

/// The files being read, by slot id. A copy of a song's playground —
/// undo's — shares the one worker, so a slot that was loading when the
/// copy was made still gets its sound.
#[derive(Debug, Clone, Default)]
pub struct Loader {
    worker: Arc<Mutex<Worker>>,
}

impl Loader {
    fn worker(&self) -> std::sync::MutexGuard<'_, Worker> {
        // Only the screen's thread touches it; a poisoned lock is a panic
        // already reported, and the reads go on.
        self.worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Read `path` for slot `id`, guessing its tempo against `guess`.
    pub fn start(&self, id: u16, path: PathBuf, guess: GuessIn) {
        let mut worker = self.worker();
        if worker.jobs.is_none() {
            let (jobs, inbox) = channel::<(u16, PathBuf, GuessIn)>();
            let (outbox, answers) = channel();
            let spawned = std::thread::Builder::new().name("phosphor-load".into()).spawn(move || {
                for (id, path, guess) in inbox {
                    // A decoder that panics is a file that could not be
                    // read, not a lost worker.
                    let read = std::panic::catch_unwind(|| read(&path, guess))
                        .unwrap_or_else(|_| Err("the file could not be decoded".into()));
                    if outbox.send((id, read)).is_err() {
                        return;
                    }
                }
            });
            if let Err(why) = spawned {
                worker.ready.push((id, Err(format!("no thread to read it on \u{b7} {why}"))));
                return;
            }
            (worker.jobs, worker.answers) = (Some(jobs), Some(answers));
        }
        let sent = worker.jobs.as_ref().is_some_and(|jobs| jobs.send((id, path, guess)).is_ok());
        if sent {
            worker.pending.push(id);
        } else {
            worker.ready.push((id, Err("the reader has stopped".into())));
        }
    }

    #[must_use]
    pub fn is_loading(&self, id: u16) -> bool {
        self.worker().pending.contains(&id)
    }

    /// Whether any read is under way.
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.worker().pending.is_empty()
    }

    /// The reads that have finished, taken.
    pub fn poll(&self) -> Vec<Answer> {
        let mut worker = self.worker();
        let mut done = std::mem::take(&mut worker.ready);
        if let Some(answers) = worker.answers.as_ref() {
            done.extend(answers.try_iter());
        }
        worker.pending.retain(|id| !done.iter().any(|(at, _)| at == id));
        done
    }

    /// Wait for every read under way, for a test that needs the sound now;
    /// what was read is kept for the next poll.
    #[cfg(test)]
    pub fn wait(&self) {
        let mut worker = self.worker();
        while !worker.pending.is_empty() {
            let Some(answer) = worker.answers.as_ref().and_then(|a| a.recv().ok()) else { return };
            worker.pending.retain(|id| *id != answer.0);
            worker.ready.push(answer);
        }
    }
}

/// Decode `path`, and guess its tempo, bars and downbeat when asked: the
/// sampler's guess of the tempo, from its name, its length and its beat —
/// the song's tempo when nothing says one; the first hit for beat one (see
/// [`super::downbeat`]); the bars from there to the end. A loop is at
/// least a bar.
fn read(path: &std::path::Path, guess_in: GuessIn) -> Result<Read, String> {
    let pcm = crate::audio_file::load_sound(path)?;
    let guess = guess_in.map(|(song_bpm, quarters_per_bar)| {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let frames = pcm.frames();
        let bpm = guess::guess(&name, &pcm, (0, frames), quarters_per_bar, song_bpm).map_or(song_bpm, |g| g.bpm);
        let bpm = crate::stretch::clamp_source_bpm(bpm);
        let downbeat = super::downbeat::guess(&pcm);
        let seconds = frames as f64 / f64::from(pcm.sample_rate.max(1.0)) - downbeat;
        let bars = guess::bars_at(bpm, seconds, quarters_per_bar).round().max(1.0) as u32;
        Guess { bpm, bars, downbeat }
    });
    Ok(Read { pcm, guess })
}
