//! Recording the set: what leaves for the speakers, to a WAV, while it
//! plays.
//!
//! The audio thread pushes every frame it hands the device — after the
//! master, after the limiter: what the room heard — into a ring while a
//! recording runs (see `phosphor_core::record_tap`, the ring an audio
//! track's takes leave by), and marks where it starts and stops. A writer
//! thread drains it into a 32-bit float WAV under a `.part` name, written
//! as the export writes, and gives the file its real name when the
//! recording stops. A disk that falls behind loses a stretch, filled with
//! silence and said; a name already taken is never written over.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use phosphor_core::mixer::MixerCommand;
use phosphor_core::record_tap::{record_tap, TakeMark, TakeReader, TapKeep};

use crate::audio_file::{Depth, WavFile};
use crate::engine_build::Commands;

/// What the writer has to say, and how far it has got.
#[derive(Default)]
struct Shared {
    /// Frames written to the file being recorded.
    frames: AtomicU64,
    /// Sentences for the status bar: a file saved, one that failed.
    said: Mutex<Vec<String>>,
    /// The run is ending: the writer finishes and goes.
    closing: AtomicBool,
}

/// The set's recorder: the screen's end.
#[derive(Default)]
pub struct SetRecorder {
    /// The writer and what keeps the ring alive, from the first recording
    /// on — for as long as the mixer holds its end.
    writer: Option<Writer>,
    /// The file being recorded, while one is.
    recording: Option<PathBuf>,
    shared: Arc<Shared>,
    rate: u32,
}

struct Writer {
    files: Sender<PathBuf>,
    thread: std::thread::JoinHandle<()>,
    _keep: TapKeep,
}

impl SetRecorder {
    /// Whether a set is being recorded, and into what.
    #[must_use]
    pub fn recording(&self) -> Option<&Path> {
        self.recording.as_deref()
    }

    /// How long the recording running has, in seconds.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.shared.frames.load(Ordering::Relaxed) as f64 / f64::from(self.rate.max(1))
    }

    /// Start recording into `target` at `rate`; the first time, the
    /// mixer is given its end of the ring and the writer is started.
    pub fn start(&mut self, target: PathBuf, rate: u32, out: &mut Commands) -> Result<(), String> {
        if self.recording.is_some() {
            return Err("a set is being recorded already".into());
        }
        // Made once: the mixer keeps its end for its life, so the rings it
        // holds are never let go of on the audio thread.
        if self.writer.is_none() {
            let (tap, reader, keep) = record_tap(rate);
            let (files, waiting) = channel();
            let shared = Arc::clone(&self.shared);
            let thread = std::thread::Builder::new()
                .name("phosphor-set".into())
                .spawn(move || write(reader, &waiting, &shared, rate))
                .map_err(|e| format!("no thread to write the set on \u{b7} {e}"))?;
            out.push(MixerCommand::SetSetTap(tap));
            self.writer = Some(Writer { files, thread, _keep: keep });
            self.rate = rate;
        }
        let writer = self.writer.as_ref().expect("made above");
        writer.files.send(target.clone()).map_err(|_| "the set's writer has stopped".to_string())?;
        self.shared.frames.store(0, Ordering::Relaxed);
        out.push(MixerCommand::RecordSet(true));
        self.recording = Some(target);
        Ok(())
    }

    /// Stop recording: the file is closed and named as its last frames
    /// land. Answers the file it will be.
    pub fn stop(&mut self, out: &mut Commands) -> Option<PathBuf> {
        let target = self.recording.take()?;
        out.push(MixerCommand::RecordSet(false));
        Some(target)
    }

    /// What the writer has said since last asked.
    pub fn said(&self) -> Vec<String> {
        std::mem::take(&mut *self.shared.said.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// The run is ending: the writer finishes what it has — a recording
    /// still running is closed and kept — and is waited for.
    pub fn finish(&mut self) {
        self.recording = None;
        if let Some(writer) = self.writer.take() {
            self.shared.closing.store(true, Ordering::Relaxed);
            let _ = writer.thread.join();
        }
    }
}

/// A free name for a set recorded into `dir` as `stem`: `stem.wav`, or
/// `stem-2.wav` and on when that is taken — a recording never replaces a
/// file.
#[must_use]
pub fn free_name(dir: &Path, stem: &str) -> PathBuf {
    let named = |n: u32| dir.join(if n < 2 { format!("{stem}.wav") } else { format!("{stem}-{n}.wav") });
    (1..).map(named).find(|p| !p.exists() && !crate::audio_file::part_path(p).exists()).unwrap_or_else(|| named(1))
}

/// The writer thread: the ring into files, in stream order — frames up to
/// each mark, then the mark. When the screen lets go it writes what is
/// left, closes a file still open and keeps it.
fn write(mut reader: TakeReader, files: &Receiver<PathBuf>, shared: &Shared, rate: u32) {
    let mut file: Option<WavFile> = None;
    let mut at: u64 = 0;
    let mut buf = vec![0.0f32; 4096];
    let mut gone = false;
    let say = |words: String| shared.said.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(words);
    loop {
        let mark = reader.peek_mark();
        let until = mark.map_or(u64::MAX, |m| m.frame());
        let want = (until.saturating_sub(at) as usize).min(reader.available()).min(buf.len() / 2);
        let read = reader.read(&mut buf[..want * 2]);
        if read > 0 {
            if let Some(f) = file.as_mut() {
                if let Err(e) = f.write(&buf[..read * 2]) {
                    say(format!("the set could not be written \u{b7} {e}"));
                    file = None;
                }
                shared.frames.fetch_add(read as u64, Ordering::Relaxed);
            }
            at += read as u64;
            continue;
        }
        match mark.filter(|m| m.frame() <= at) {
            Some(mark) => {
                reader.pop_mark();
                match mark {
                    TakeMark::Start { .. } => {
                        let target = files.recv_timeout(Duration::from_secs(1)).ok();
                        file = target.and_then(|t| match WavFile::create(&t, rate, 2, Depth::Float32) {
                            Ok(f) => Some(f),
                            Err(e) => {
                                say(format!("the set could not be started \u{b7} {e}"));
                                None
                            }
                        });
                    }
                    TakeMark::Gap { frames, .. } => {
                        if let Some(f) = file.as_mut() {
                            let silence = vec![0.0f32; frames as usize * 2];
                            let _ = f.write(&silence);
                            say("the disk fell behind \u{b7} a gap in the set".into());
                        }
                        at += frames;
                    }
                    TakeMark::Stop { .. } => {
                        if let Some(f) = file.take() {
                            say(keep(f, shared, rate));
                        }
                    }
                    TakeMark::Wrap { .. } | TakeMark::Discard { .. } => {}
                }
            }
            None => {
                if gone {
                    if let Some(f) = file.take() {
                        say(keep(f, shared, rate));
                    }
                    return;
                }
                // Once the screen has let go, one more look at the ring
                // for what was still on its way, then out.
                gone = shared.closing.load(Ordering::Relaxed) && mark.is_none();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Close `file` and give it its name; the sentence that says so.
fn keep(file: WavFile, shared: &Shared, rate: u32) -> String {
    let seconds = shared.frames.load(Ordering::Relaxed) as f64 / f64::from(rate.max(1));
    let named = file.close().and_then(|part| {
        let path = part.commit()?;
        if let Some(dir) = path.parent() {
            crate::audio_file::sync_folder(dir);
        }
        Ok(path)
    });
    match named {
        Ok(path) => {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            format!("set saved \u{b7} {name} \u{b7} {}", super::decks::clock_words(seconds))
        }
        Err(e) => format!("the set could not be saved \u{b7} {e}"),
    }
}
