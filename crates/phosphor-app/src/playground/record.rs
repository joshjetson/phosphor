//! Recording the set: what leaves for the speakers, to a WAV, while it
//! plays.
//!
//! The audio thread pushes every frame it hands the device — after the
//! master, after the limiter: what the room heard — into a ring while a
//! recording runs (see `phosphor_core::record_tap`, the ring an audio
//! track's takes leave by), and marks where it starts and stops. A writer
//! thread drains it into a 32-bit float WAV under a `.part` name, written
//! as the export writes, its header brought up to date every few seconds
//! so a crash leaves a `.part` that plays, and gives the file its real
//! name when the recording stops.
//!
//! Nothing recorded is thrown away. A disk that falls behind loses a
//! stretch, filled with silence and said. A WAV that reaches the 4 GB a
//! WAV can hold is kept, and the set goes on in the next name. A disk that
//! fills, or any other failure to write, keeps what was written, stops the
//! recording and says how to go on. A name already taken is never written
//! over.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use phosphor_core::mixer::MixerCommand;
use phosphor_core::record_tap::{record_tap, TakeMark, TakeReader, TapKeep};

use crate::audio_file::{free_space, is_full, Depth, WavFile, WAV_MOST_BYTES};
use crate::engine_build::Commands;

use super::decks::clock_words;

/// The room a set must have to start: a minute of it.
const LEAST_SECONDS: u64 = 60;

/// How often the header is brought up to date, in seconds of the set.
const FLUSH_SECONDS: u64 = 10;

/// What the writer has to say, and how far it has got.
#[derive(Default)]
struct Shared {
    /// Frames of the set so far, gaps counted, every file of it — reset as
    /// a recording starts.
    frames: AtomicU64,
    /// Sentences for the status bar: a file saved, one that failed.
    said: Mutex<Vec<String>>,
    /// The writer stopped recording on its own — it could not write.
    stopped: AtomicBool,
    /// The run is ending: the writer finishes and goes.
    closing: AtomicBool,
}

impl Shared {
    fn say(&self, words: String) {
        self.said.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(words);
    }

    fn seconds(&self, rate: u32) -> f64 {
        self.frames.load(Ordering::Relaxed) as f64 / f64::from(rate.max(1))
    }
}

/// The set's recorder: the screen's end.
pub struct SetRecorder {
    /// The writer, from the first recording on.
    writer: Option<Writer>,
    /// The file being recorded, while one is.
    recording: Option<PathBuf>,
    shared: Arc<Shared>,
    rate: u32,
    /// The most a file of the set holds before the next is begun.
    most: u64,
}

impl Default for SetRecorder {
    fn default() -> Self {
        Self { writer: None, recording: None, shared: Arc::default(), rate: 0, most: WAV_MOST_BYTES }
    }
}

/// The writer thread's end: each recording's first file, and the stem the
/// files after it are named from.
struct Writer {
    files: Sender<(PathBuf, String)>,
    thread: std::thread::JoinHandle<()>,
}

impl SetRecorder {
    /// The same recorder holding each file to `most` bytes: a test's way
    /// to reach a WAV's limit.
    #[must_use]
    pub fn holding_at_most(mut self, most: u64) -> Self {
        self.most = most;
        self
    }

    /// Whether a set is being recorded, and into what.
    #[must_use]
    pub fn recording(&self) -> Option<&Path> {
        self.recording.as_deref()
    }

    /// How long the recording running has, in seconds.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.shared.seconds(self.rate)
    }

    /// Start recording into `target` at `rate`. The first time, the mixer
    /// is given its end of the ring and the writer is started, and the
    /// rings are answered — for the caller to keep as long as the mixer
    /// may hold its end, so the audio thread's drop of it is never the
    /// free.
    /// The file is the first free name for `stem` in `dir` (see
    /// [`free_name`]); a set too long for one WAV goes on in the next.
    pub fn start(&mut self, dir: &Path, stem: &str, rate: u32, out: &mut Commands) -> Result<Option<TapKeep>, String> {
        if self.recording.is_some() {
            return Err("a set is being recorded already".into());
        }
        let target = free_name(dir, stem);
        let least = u64::from(rate) * 2 * Depth::Float32.bytes() * LEAST_SECONDS;
        if free_space(&target).is_some_and(|free| free < least) {
            return Err("no room for a set \u{b7} free some space, b again".into());
        }
        let mut kept = None;
        if self.writer.is_none() {
            let (tap, reader, keep) = record_tap(rate);
            let (files, waiting) = channel();
            let shared = Arc::clone(&self.shared);
            let most = self.most;
            let thread = std::thread::Builder::new()
                .name("phosphor-set".into())
                .spawn(move || write(reader, &waiting, &shared, (rate, most)))
                .map_err(|e| format!("no thread to write the set on \u{b7} {e}"))?;
            out.push(MixerCommand::SetSetTap(tap));
            self.writer = Some(Writer { files, thread });
            self.rate = rate;
            kept = Some(keep);
        }
        let writer = self.writer.as_ref().expect("made above");
        writer.files.send((target.clone(), stem.to_string())).map_err(|_| "the set's writer has stopped".to_string())?;
        self.shared.stopped.store(false, Ordering::Relaxed);
        out.push(MixerCommand::RecordSet(true));
        self.recording = Some(target);
        Ok(kept)
    }

    /// Stop recording: the file is closed and named as its last frames
    /// land. Answers the file it began as.
    pub fn stop(&mut self, out: &mut Commands) -> Option<PathBuf> {
        let target = self.recording.take()?;
        out.push(MixerCommand::RecordSet(false));
        Some(target)
    }

    /// Whether the writer stopped the recording itself since last asked —
    /// it could not write. The engine is told to stop sending.
    pub fn stopped(&mut self, out: &mut Commands) -> bool {
        if !self.shared.stopped.swap(false, Ordering::Relaxed) {
            return false;
        }
        self.stop(out);
        true
    }

    /// What the writer has said since last asked.
    pub fn said(&self) -> Vec<String> {
        std::mem::take(&mut *self.shared.said.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// The run is ending. The caller has stopped the recording (see
    /// [`SetRecorder::stop`]); the writer finishes what it has, to the
    /// stop or to the ring's last frame, keeps it, and is waited for.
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
fn free_name(dir: &Path, stem: &str) -> PathBuf {
    let named = |n: u32| dir.join(if n < 2 { format!("{stem}.wav") } else { format!("{stem}-{n}.wav") });
    (1..).map(named).find(|p| !p.exists() && !crate::audio_file::part_path(p).exists()).unwrap_or_else(|| named(1))
}

/// A file of the set being written: the file, the folder and stem the set
/// was asked for — the next file is the stem's next free name, `set-2`
/// then `set-3` — and the frame of the set its header was last brought up
/// to date at.
struct Take {
    file: WavFile,
    named: (PathBuf, String),
    flushed: u64,
}

impl Take {
    fn open(target: &Path, stem: String, flushed: u64, (rate, most): (u32, u64)) -> std::io::Result<Self> {
        let file = WavFile::create(target, rate, 2, Depth::Float32)?.holding_at_most(most);
        let dir = target.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        Ok(Self { file, named: (dir, stem), flushed })
    }
}

/// The writer thread: the ring into files, in stream order — frames up to
/// each mark, then the mark. When the screen lets go it writes what is
/// left, closes a file still open and keeps it.
fn write(mut reader: TakeReader, files: &Receiver<(PathBuf, String)>, shared: &Shared, (rate, most): (u32, u64)) {
    let mut take: Option<Take> = None;
    let mut at: u64 = 0;
    let mut buf = vec![0.0f32; 4096];
    let mut gone = false;
    loop {
        let mark = reader.peek_mark();
        let until = mark.map_or(u64::MAX, |m| m.frame());
        let want = (until.saturating_sub(at) as usize).min(reader.available()).min(buf.len() / 2);
        let read = reader.read(&mut buf[..want * 2]);
        if read > 0 {
            at += read as u64;
            put(&mut take, &buf[..read * 2], shared, (rate, most));
            continue;
        }
        match mark.filter(|m| m.frame() <= at) {
            Some(mark) => {
                reader.pop_mark();
                match mark {
                    TakeMark::Start { .. } => {
                        shared.frames.store(0, Ordering::Relaxed);
                        let target = files.recv_timeout(Duration::from_secs(1)).ok();
                        take = target.and_then(|(t, stem)| match Take::open(&t, stem, 0, (rate, most)) {
                            Ok(take) => Some(take),
                            Err(e) => {
                                shared.say(format!("the set could not be started \u{b7} {e}"));
                                shared.stopped.store(true, Ordering::Relaxed);
                                None
                            }
                        });
                    }
                    TakeMark::Gap { frames, .. } => {
                        at += frames;
                        if take.is_some() {
                            shared.say("the disk fell behind \u{b7} a gap in the set".into());
                            for chunk in (0..frames).step_by(buf.len() / 2) {
                                let n = (frames - chunk).min(buf.len() as u64 / 2) as usize;
                                put(&mut take, &vec![0.0; n * 2], shared, (rate, most));
                            }
                        }
                    }
                    TakeMark::Stop { .. } => {
                        if let Some(t) = take.take() {
                            shared.say(keep(t, None, shared, rate));
                        }
                    }
                    TakeMark::Wrap { .. } | TakeMark::Discard { .. } => {}
                }
            }
            None => {
                if gone {
                    if let Some(t) = take.take() {
                        shared.say(keep(t, None, shared, rate));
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

/// `samples` into the set's file: past a WAV's 4 GB into the next file,
/// the one before kept; on any other failure, what was written kept, the
/// recording stopped, and the player told how to go on. The header is
/// brought up to date every [`FLUSH_SECONDS`].
fn put(take: &mut Option<Take>, samples: &[f32], shared: &Shared, (rate, most): (u32, u64)) {
    let Some(t) = take.as_mut() else { return };
    let mut written = t.file.write(samples);
    if written.as_ref().is_err_and(is_full) {
        // A full WAV: kept, and the set goes on in the next name.
        let Some(t) = take.take() else { return };
        let (dir, stem) = t.named.clone();
        let next = free_name(&dir, &stem);
        shared.say(keep(t, None, shared, rate));
        match Take::open(&next, stem, shared.frames.load(Ordering::Relaxed), (rate, most)) {
            Ok(mut opened) => {
                let name = next.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                shared.say(format!("the set goes on in {name}"));
                written = opened.file.write(samples);
                *take = Some(opened);
            }
            Err(e) => written = Err(e),
        }
    }
    match written {
        Ok(()) => {
            let frames = shared.frames.fetch_add(samples.len() as u64 / 2, Ordering::Relaxed) + samples.len() as u64 / 2;
            if let Some(t) = take.as_mut().filter(|t| frames - t.flushed >= FLUSH_SECONDS * u64::from(rate)) {
                t.flushed = frames;
                let _ = t.file.flush();
            }
        }
        Err(e) => {
            match take.take() {
                Some(t) => shared.say(keep(t, Some(&e), shared, rate)),
                None => shared.say(format!("the set stopped \u{b7} {e}")),
            }
            shared.stopped.store(true, Ordering::Relaxed);
        }
    }
}

/// Close the take's file and give it its name whatever happens — a header
/// that could not be finished leaves the one last brought up to date, and
/// a name that cannot be given leaves the `.part` — and the one sentence
/// that says so: how long the file plays, and, when `why` the set stopped
/// is given, how to go on.
fn keep(t: Take, why: Option<&std::io::Error>, shared: &Shared, rate: u32) -> String {
    let name = |path: &Path| path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let flushed = t.flushed;
    let (path, closed) = match t.file.keep() {
        Ok(kept) => kept,
        Err((part, e)) => return format!("set left as {} \u{b7} name it .wav \u{b7} {e}", name(&part)),
    };
    if let Some(dir) = path.parent() {
        crate::audio_file::sync_folder(dir);
    }
    // An unfinished header plays to its last update.
    let frames = if closed.is_some() { flushed } else { shared.frames.load(Ordering::Relaxed) };
    let time = clock_words(frames as f64 / f64::from(rate.max(1)));
    match why {
        Some(e) if e.kind() == std::io::ErrorKind::StorageFull => format!("disk full \u{b7} set kept to {time} \u{b7} free space, b again"),
        Some(e) => format!("the set stopped at {time} \u{b7} {e}"),
        None if closed.is_some() => format!("set kept to {time}, its end unfinished \u{b7} {}", name(&path)),
        None => format!("set saved \u{b7} {} \u{b7} {time}", name(&path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that reaches what a WAV holds is kept and the set goes on in
    /// the next name, frame for frame; the stop keeps the last.
    #[test]
    fn a_full_wav_goes_on_in_the_next() {
        let dir = std::env::temp_dir().join(format!("phosphor-set-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The tap's rate sizes its ring (four seconds of it), and this one
        // holds every frame pushed below: the push never waits for the
        // writer, so a smaller ring would drop frames, as the real tap
        // rightly does when a disk lags, whenever this thread outran it.
        let (mut tap, reader, _keep) = record_tap(16_384);
        let (files, waiting) = channel();
        let shared = Arc::new(Shared::default());
        let writer = {
            let shared = Arc::clone(&shared);
            // Room for 2500 frames of stereo float a file — more than the
            // writer takes off the ring at a time.
            std::thread::spawn(move || write(reader, &waiting, &shared, (1_000, 20_000)))
        };
        // Asked as "set" with set.wav taken: set-2, and on from the stem —
        // set-3, set-4 — never set-2-2.
        std::fs::write(dir.join("set.wav"), b"an older set").unwrap();
        files.send((free_name(&dir, "set"), "set".into())).unwrap();
        tap.mark(TakeMark::Start { frame: tap.frame(), tick: 0, channels: 2, computer: false });
        for i in 0..6_000 {
            tap.push(i as f32, i as f32);
        }
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        shared.closing.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        let frames = |name: &str| hound::WavReader::open(dir.join(name)).map(|r| r.len() / 2);
        // How full each file gets depends on the pieces the writer happens
        // to read, so a slow machine can roll on to a fourth file: count
        // every file the set went on in, in order, whatever their number.
        let counts: Vec<u32> = (2..)
            .map(|n| format!("set-{n}.wav"))
            .take_while(|name| dir.join(name).exists())
            .map(|name| frames(&name).unwrap())
            .collect();
        assert!(counts.len() >= 3, "{counts:?}");
        assert_eq!(counts.iter().sum::<u32>(), 6_000, "{counts:?}");
        assert!(counts.iter().all(|&c| c <= 2_500), "{counts:?}");
        assert_eq!(std::fs::read(dir.join("set.wav")).unwrap(), b"an older set");
        let said = shared.said.lock().unwrap().join(" | ");
        assert!(said.contains("goes on in set-3.wav"), "{said}");
        assert!(!shared.stopped.load(Ordering::Relaxed));
        std::fs::remove_dir_all(&dir).ok();
    }
}
