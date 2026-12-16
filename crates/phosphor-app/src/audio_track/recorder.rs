//! The recorder's writer: an audio track's recording, from the ring the
//! audio thread fills to a take on disk and on the timeline.
//!
//! One thread for every audio track. It reads each track's
//! [`TakeReader`] every few milliseconds — the samples, and the marks that
//! say where takes begin and end — and writes each take as a 24-bit WAV
//! under a `.part` name in the song's folder for recordings, keeping a copy
//! in memory for playback. A take is finished when the stream has passed
//! its end by the interface's round trip: the sound the player made in
//! time with the last beat arrives that late. Then the file gets its real
//! name and the take is handed to the screen, which puts it on the
//! timeline as one undo step.
//!
//! Where the recordings go is the screen's to say: the song's sidecar once
//! it has been saved, a scratch folder before that — the save copies them
//! across. A take keeps the folder it started in.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

use phosphor_core::record_tap::{TakeMark, TakeReader};
use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::{Depth, WavFile};
use crate::state::AudioTake;

/// How often the writer looks at the rings. The audio thread can fill four
/// seconds of ring before a slow look costs anything.
const POLL: Duration = Duration::from_millis(5);

/// Frames read from a ring at a time.
const CHUNK: usize = 4_096;

/// How long a stopped take waits for the rest of its sound before it is
/// finished with what it has — an input that went away mid-take.
const PATIENCE: Duration = Duration::from_secs(2);

/// The word every recording's file name starts with. See
/// [`crate::sampler::sidecar`]: names this module writes are the ones a
/// save may sweep when nothing names them any more.
pub const NAME: &str = "audio";

/// A take, finished and on disk.
#[derive(Debug, Clone)]
pub struct Landed {
    pub track_id: usize,
    /// The song tick the take's first frame was recorded at.
    pub start_tick: i64,
    /// The take, its path the file's full path.
    pub take: AudioTake,
}

/// What the writer has to say.
#[derive(Debug, Clone)]
pub enum Event {
    Landed(Landed),
    /// A take could not be written; what was recorded of it is lost.
    Failed { track_id: usize, reason: String },
}

enum Order {
    Track(usize, TakeReader),
    Forget(usize),
    Folder(PathBuf),
}

/// The screen's handle on the writer thread.
pub struct Recorder {
    orders: Sender<Order>,
    events: Receiver<Event>,
    latency: Arc<AtomicU64>,
}

impl Recorder {
    /// Start the writer for recordings at `sample_rate`, into `folder`
    /// until told otherwise.
    #[must_use]
    pub fn start(sample_rate: u32, folder: PathBuf) -> Self {
        let (orders, inbox) = crossbeam_channel::unbounded();
        let (outbox, events) = crossbeam_channel::unbounded();
        let latency = Arc::new(AtomicU64::new(0));
        let shared = Arc::clone(&latency);
        let _ = std::thread::Builder::new().name("phosphor-recorder".into()).spawn(move || {
            run(&inbox, &outbox, sample_rate, folder, &shared);
        });
        Self { orders, events, latency }
    }

    /// Start reading an audio track's recordings.
    pub fn add_track(&self, track_id: usize, reader: TakeReader) {
        let _ = self.orders.send(Order::Track(track_id, reader));
    }

    /// Stop reading a track's recordings — it has gone. A take in progress
    /// on it is finished with what it has.
    pub fn forget(&self, track_id: usize) {
        let _ = self.orders.send(Order::Forget(track_id));
    }

    /// Where takes that start from now on are written.
    pub fn set_folder(&self, folder: PathBuf) {
        let _ = self.orders.send(Order::Folder(folder));
    }

    /// How late recordings arrive, in frames: the measured round trip and
    /// the player's nudge together. Read at the start of every take.
    pub fn set_latency(&self, frames: u64) {
        self.latency.store(frames, Ordering::Relaxed);
    }

    /// The next thing the writer has to say, if it has said anything.
    #[must_use]
    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

/// The thread: orders, then every track's ring, again and again, until the
/// screen goes away — and then every take still open is finished, so a
/// recording survives the application closing in the middle of it.
fn run(inbox: &Receiver<Order>, outbox: &Sender<Event>, rate: u32, mut folder: PathBuf, latency: &AtomicU64) {
    let mut tracks: Vec<TrackWriter> = Vec::new();
    loop {
        match inbox.recv_timeout(POLL) {
            Ok(Order::Track(track_id, reader)) => tracks.push(TrackWriter::new(track_id, reader)),
            Ok(Order::Forget(track_id)) => {
                for mut gone in tracks.extract_if(.., |t| t.track_id == track_id) {
                    gone.finish_all(rate, outbox);
                }
            }
            Ok(Order::Folder(path)) => folder = path,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let lag = latency.load(Ordering::Relaxed);
        for track in &mut tracks {
            for event in track.service(&folder, lag, rate) {
                let _ = outbox.send(event);
            }
        }
    }
    for mut track in tracks {
        track.finish_all(rate, outbox);
    }
}

/// One take being written.
struct OpenTake {
    file: WavFile,
    path: PathBuf,
    /// The copy the screen plays back, interleaved in `channels`.
    data: Vec<f32>,
    channels: u16,
    start_tick: i64,
    /// The stream frame the take starts at...
    begin: u64,
    /// ...and the one it ends before, once that is known.
    end: Option<u64>,
    /// Frames of interface delay at its head.
    latency: u64,
}

impl OpenTake {
    fn create(folder: &Path, channels: u16, start_tick: i64, begin: u64, rate: u32, latency: u64) -> io::Result<Self> {
        let path = free_name(folder);
        let file = WavFile::create(&path, rate, channels, Depth::Int24)?;
        Ok(Self { file, path, data: Vec::new(), channels, start_tick, begin, end: None, latency })
    }

    /// The frames of `pairs` (stereo pairs, stream frames from `first` on)
    /// that fall inside this take.
    fn take_in(&mut self, first: u64, pairs: &[f32]) -> io::Result<()> {
        let frames = (pairs.len() / 2) as u64;
        let from = self.begin.max(first);
        let to = self.end.map_or(first + frames, |end| end.min(first + frames));
        if to <= from {
            return Ok(());
        }
        let mine = &pairs[((from - first) * 2) as usize..((to - first) * 2) as usize];
        let before = self.data.len();
        if self.channels == 1 {
            self.data.extend(mine.iter().step_by(2));
        } else {
            self.data.extend_from_slice(mine);
        }
        self.file.write(&self.data[before..])
    }

    /// Whether the stream has passed this take's end.
    fn done(&self, consumed: u64) -> bool {
        self.end.is_some_and(|end| consumed >= end)
    }

    /// Close the file under its real name and hand the take over. A take
    /// with nothing after its delay is not a take: it goes, file and all.
    fn finish(self, track_id: usize, rate: u32) -> Option<Event> {
        let frames = self.data.len() as u64 / u64::from(self.channels.max(1));
        if frames <= self.latency {
            return None;
        }
        let written = self.file.close().and_then(crate::audio_file::PartFile::commit);
        if let Err(e) = written {
            return Some(Event::Failed { track_id, reason: format!("{}: {e}", self.path.display()) });
        }
        let pcm = SamplePcm { data: self.data, channels: self.channels, sample_rate: rate as f32 };
        Some(Event::Landed(Landed {
            track_id,
            start_tick: self.start_tick,
            take: AudioTake { path: self.path, pcm: Some(Arc::new(pcm)), skip: self.latency as i64 },
        }))
    }
}

/// The first `audio-<n>.wav` in `folder` that neither exists nor is being
/// written.
pub(crate) fn free_name(folder: &Path) -> PathBuf {
    (1u32..)
        .map(|n| folder.join(format!("{NAME}-{n}.wav")))
        .find(|p| !p.exists() && !crate::audio_file::part_path(p).exists())
        .unwrap_or_else(|| folder.join(format!("{NAME}.wav")))
}

/// One audio track's ring, read into takes.
pub struct TrackWriter {
    track_id: usize,
    reader: TakeReader,
    /// Stream frames read so far.
    consumed: u64,
    /// The take receiving the stream, if one is.
    current: Option<OpenTake>,
    /// Takes whose end is known, waiting for the stream to reach it.
    closing: Vec<OpenTake>,
    scratch: Vec<f32>,
    /// When frames last arrived, for [`PATIENCE`].
    last_frames: Instant,
}

impl TrackWriter {
    #[must_use]
    pub fn new(track_id: usize, reader: TakeReader) -> Self {
        Self {
            track_id,
            reader,
            consumed: 0,
            current: None,
            closing: Vec::new(),
            scratch: vec![0.0; CHUNK * 2],
            last_frames: Instant::now(),
        }
    }

    /// Read everything the ring holds, applying every mark at its frame,
    /// into `folder` with `latency` frames of delay for takes that start.
    /// Answers what landed or failed.
    pub fn service(&mut self, folder: &Path, latency: u64, rate: u32) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            while let Some(mark) = self.reader.peek_mark().filter(|m| m.frame() <= self.consumed) {
                self.reader.pop_mark();
                self.apply(mark, folder, latency, rate, &mut events);
            }
            let next_mark = self.reader.peek_mark().map(|m| m.frame());
            let mut frames = self.reader.available().min(CHUNK);
            if let Some(at) = next_mark {
                frames = frames.min((at - self.consumed) as usize);
            }
            if frames == 0 {
                break;
            }
            let got = self.reader.read(&mut self.scratch[..frames * 2]);
            let pairs = &self.scratch[..got * 2];
            for take in self.current.iter_mut().chain(self.closing.iter_mut()) {
                if let Err(e) = take.take_in(self.consumed, pairs) {
                    events.push(Event::Failed { track_id: self.track_id, reason: e.to_string() });
                }
            }
            self.consumed += got as u64;
            self.last_frames = Instant::now();
            self.finish_done(rate, &mut events);
        }
        // The input stopped before a stopped take had all of its tail.
        if !self.closing.is_empty() && self.last_frames.elapsed() > PATIENCE {
            for take in self.closing.drain(..) {
                events.extend(take.finish(self.track_id, rate));
            }
        }
        events
    }

    fn apply(&mut self, mark: TakeMark, folder: &Path, latency: u64, rate: u32, events: &mut Vec<Event>) {
        match mark {
            TakeMark::Start { frame, tick, channels } => {
                self.end_current(frame, latency);
                self.open(folder, channels, tick, frame, rate, latency, events);
            }
            TakeMark::Wrap { frame, tick, channels } => {
                let latency_now = self.current.as_ref().map_or(latency, |t| t.latency);
                self.end_current(frame, latency_now);
                self.open(folder, channels, tick, frame, rate, latency_now, events);
            }
            TakeMark::Stop { frame } => {
                let latency_now = self.current.as_ref().map_or(latency, |t| t.latency);
                self.end_current(frame, latency_now);
            }
            TakeMark::Discard { frame, restart } => {
                // Dropped unfinished: the `.part` goes with it.
                let thrown = self.current.take();
                let channels = thrown.as_ref().map_or(1, |t| t.channels);
                drop(thrown);
                if let Some(tick) = restart {
                    self.open(folder, channels, tick, frame, rate, latency, events);
                }
            }
        }
        self.finish_done(rate, events);
    }

    /// The take receiving the stream ends at `frame`, plus the delay the
    /// end of it arrives late by.
    fn end_current(&mut self, frame: u64, latency: u64) {
        if let Some(mut take) = self.current.take() {
            take.end = Some(frame + latency);
            self.closing.push(take);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open(&mut self, folder: &Path, channels: u16, tick: i64, frame: u64, rate: u32, latency: u64, events: &mut Vec<Event>) {
        match OpenTake::create(folder, channels.max(1), tick, frame, rate, latency) {
            Ok(take) => self.current = Some(take),
            Err(e) => events.push(Event::Failed {
                track_id: self.track_id,
                reason: format!("cannot write a recording in {}: {e}", folder.display()),
            }),
        }
    }

    fn finish_done(&mut self, rate: u32, events: &mut Vec<Event>) {
        let consumed = self.consumed;
        for take in self.closing.extract_if(.., |t| t.done(consumed)) {
            events.extend(take.finish(self.track_id, rate));
        }
    }

    /// Finish every take, with whatever each has — the track is going, or
    /// the application is.
    fn finish_all(&mut self, rate: u32, outbox: &Sender<Event>) {
        let takes = self.current.take().into_iter().chain(self.closing.drain(..));
        for take in takes {
            if let Some(event) = take.finish(self.track_id, rate) {
                let _ = outbox.send(event);
            }
        }
    }
}
