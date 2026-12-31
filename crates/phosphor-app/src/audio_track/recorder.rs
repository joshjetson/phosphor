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
//! A disk that cannot keep up costs a stretch of the take, never its
//! timing: the frames the ring had no room for are written as silence
//! where they fell, and the screen is told how much. A disk that refuses
//! to be written at all costs nothing yet: the take is finished from the
//! copy in memory, with no file to its name, and the next save writes it.
//!
//! Where the recordings go is the screen's to say: the song's sidecar once
//! it has been saved, a scratch folder before that — the save moves them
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

/// How long a stopped take waits for a latency measurement that has not
/// come, in seconds of stream, before it finishes as if there were none.
/// Input that flows is measured within a block, so this is only ever an
/// input that stopped.
const MEASURE_PATIENCE_SECONDS: u64 = 1;

/// The word every recording's file name starts with. See
/// [`crate::sampler::sidecar`]: names this module writes are the ones a
/// save may sweep when nothing names them any more.
pub const NAME: &str = "audio";

/// A take, finished — on disk, or only in memory when the disk refused it.
#[derive(Debug, Clone)]
pub struct Landed {
    pub track_id: usize,
    /// The song tick the take's first frame was recorded at.
    pub start_tick: i64,
    /// The take, its path the file's full path — or empty when the take is
    /// only in memory, for the next save to write.
    pub take: AudioTake,
}

/// What the writer has to say.
#[derive(Debug, Clone)]
pub enum Event {
    Landed(Landed),
    /// The disk refused a take, said once per take. It still lands, from
    /// memory.
    Failed { track_id: usize, reason: String },
    /// The disk fell behind: `frames` of a take were lost and written as
    /// silence, and `marks` take boundaries were lost outright.
    Lost { track_id: usize, frames: u64, marks: u32 },
}

enum Order {
    Track(usize, TakeReader),
    Forget(usize),
    Folder(PathBuf),
}

/// The latency word that says "not measured yet".
const UNMEASURED: u64 = u64::MAX;

/// How late each source's recordings arrive, in frames — `None` while one
/// is open and not yet measured. The interface's sound and the computer's
/// own each come by their own road, so a take is placed by the one it was
/// recorded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lags {
    pub interface: Option<u64>,
    pub computer: Option<u64>,
}

impl Lags {
    /// The lag of a take from the computer, or from the interface.
    #[must_use]
    pub const fn of(self, computer: bool) -> Option<u64> {
        if computer {
            self.computer
        } else {
            self.interface
        }
    }
}

/// One lag for every take, whichever source it is from.
impl From<Option<u64>> for Lags {
    fn from(lag: Option<u64>) -> Self {
        Self { interface: lag, computer: lag }
    }
}

/// The screen's handle on the writer thread.
pub struct Recorder {
    orders: Sender<Order>,
    events: Receiver<Event>,
    /// The interface's lag, then the computer's, as [`UNMEASURED`] or frames.
    latency: Arc<[AtomicU64; 2]>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Recorder {
    /// Start the writer for recordings at `sample_rate`, into `folder`
    /// until told otherwise.
    #[must_use]
    pub fn start(sample_rate: u32, folder: PathBuf) -> Self {
        let (orders, inbox) = crossbeam_channel::unbounded();
        let (outbox, events) = crossbeam_channel::unbounded();
        let latency = Arc::new([AtomicU64::new(0), AtomicU64::new(0)]);
        let shared = Arc::clone(&latency);
        let thread = std::thread::Builder::new()
            .name("phosphor-recorder".into())
            .spawn(move || run(&inbox, &outbox, sample_rate, folder, &shared))
            .ok();
        Self { orders, events, latency, thread }
    }

    /// Stop the writer, and wait while it finishes every take still open.
    /// Answers what it had to say that was not yet heard — the takes it
    /// finished last among it.
    pub fn finish(self) -> Vec<Event> {
        let Self { orders, thread, events, .. } = self;
        drop(orders);
        if let Some(thread) = thread {
            let _ = thread.join();
        }
        events.try_iter().collect()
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
    /// the player's nudge together — `None` while an input is open and not
    /// yet measured, and then a take waits for the measurement rather than
    /// landing late by the whole round trip.
    pub fn set_latency(&self, lags: impl Into<Lags>) {
        let lags = lags.into();
        for (word, lag) in self.latency.iter().zip([lags.interface, lags.computer]) {
            word.store(lag.unwrap_or(UNMEASURED), Ordering::Relaxed);
        }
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
fn run(inbox: &Receiver<Order>, outbox: &Sender<Event>, rate: u32, mut folder: PathBuf, latency: &[AtomicU64; 2]) {
    let mut tracks: Vec<TrackWriter> = Vec::new();
    loop {
        match inbox.recv_timeout(POLL) {
            Ok(Order::Track(track_id, reader)) => tracks.push(TrackWriter::new(track_id, reader)),
            Ok(Order::Forget(track_id)) => {
                for mut gone in tracks.extract_if(.., |t| t.track_id == track_id) {
                    send_all(outbox, gone.finish_all(rate));
                }
            }
            Ok(Order::Folder(path)) => folder = path,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let lag = |word: &AtomicU64| Some(word.load(Ordering::Relaxed)).filter(|&l| l != UNMEASURED);
        let lags = Lags { interface: lag(&latency[0]), computer: lag(&latency[1]) };
        for track in &mut tracks {
            send_all(outbox, track.service(&folder, lags, rate));
        }
    }
    for mut track in tracks {
        send_all(outbox, track.finish_all(rate));
    }
}

fn send_all(outbox: &Sender<Event>, events: Vec<Event>) {
    for event in events {
        let _ = outbox.send(event);
    }
}

/// One take being written.
struct OpenTake {
    /// The file, while the disk takes it; `None` once it has refused, and
    /// the take carries on in memory alone.
    file: Option<WavFile>,
    path: PathBuf,
    /// The copy the screen plays back, interleaved in `channels`.
    data: Vec<f32>,
    channels: u16,
    start_tick: i64,
    /// The stream frame the take starts at...
    begin: u64,
    /// ...and the one recording stopped at, once that is known.
    end: Option<u64>,
    /// Frames of delay at its head — `None` until measured.
    latency: Option<u64>,
    /// Recorded from the computer's own sound, and so late by its lag
    /// rather than the interface's.
    computer: bool,
}

/// What a take is of: its channels and whether it is the computer's own
/// sound — as a take mark says.
#[derive(Debug, Clone, Copy)]
struct Source {
    channels: u16,
    computer: bool,
}

impl OpenTake {
    /// A take into a new file in `folder`. A file that cannot be made is
    /// answered, and the take records into memory all the same.
    fn create(
        folder: &Path,
        source: Source,
        start_tick: i64,
        begin: u64,
        rate: u32,
        latency: Option<u64>,
    ) -> (Self, Option<io::Error>) {
        let Source { channels, computer } = source;
        let path = claim_name(folder).unwrap_or_else(|_| free_name(folder));
        let (file, error) = match WavFile::create(&path, rate, channels, Depth::Int24) {
            Ok(file) => (Some(file), None),
            Err(e) => (None, Some(e)),
        };
        (Self { file, path, data: Vec::new(), channels, start_tick, begin, end: None, latency, computer }, error)
    }

    /// The stream frame the take's last sound arrives before: where
    /// recording stopped, late by the delay — or by the wait for a
    /// measurement while there is none.
    fn last(&self, rate: u32) -> Option<u64> {
        let late = self.latency.unwrap_or(u64::from(rate) * MEASURE_PATIENCE_SECONDS);
        self.end.map(|end| end + late)
    }

    /// The frames of `pairs` (stereo pairs, stream frames from `first` on)
    /// that fall inside this take. Answers the disk's refusal, the first
    /// time there is one: after it the take carries on in memory only.
    fn take_in(&mut self, first: u64, pairs: &[f32], rate: u32) -> Option<io::Error> {
        let frames = (pairs.len() / 2) as u64;
        let from = self.begin.max(first);
        let to = self.last(rate).map_or(first + frames, |last| last.min(first + frames));
        if to <= from {
            return None;
        }
        let mine = &pairs[((from - first) * 2) as usize..((to - first) * 2) as usize];
        let before = self.data.len();
        if self.channels == 1 {
            self.data.extend(mine.iter().step_by(2));
        } else {
            self.data.extend_from_slice(mine);
        }
        let error = self.file.as_mut()?.write(&self.data[before..]).err();
        if error.is_some() {
            // Dropped, and its `.part` with it: the take is memory's now.
            self.file = None;
        }
        error
    }

    /// Whether the stream has passed this take's last sound.
    fn done(&self, consumed: u64, rate: u32) -> bool {
        self.last(rate).is_some_and(|last| consumed >= last)
    }

    /// Close the file under its real name and hand the take over. A take
    /// with nothing after its delay is not a take: it goes, file and all.
    /// One the disk refused lands from memory, its path empty.
    fn finish(self, track_id: usize, rate: u32, events: &mut Vec<Event>) {
        let latency = self.latency.unwrap_or(0);
        let frames = self.data.len() as u64 / u64::from(self.channels.max(1));
        if frames <= latency {
            return;
        }
        let pcm = Arc::new(SamplePcm { data: self.data, channels: self.channels, sample_rate: rate as f32 });
        let written = match self.file.map(|file| file.close().and_then(crate::audio_file::PartFile::commit)) {
            Some(Ok(_)) => true,
            Some(Err(e)) => {
                events.push(refused(track_id, &e));
                false
            }
            None => false,
        };
        let path = if written {
            super::files::note(&self.path, &pcm);
            self.path
        } else {
            PathBuf::new()
        };
        events.push(Event::Landed(Landed {
            track_id,
            start_tick: self.start_tick,
            take: AudioTake { path, pcm: Some(pcm), skip: latency as i64 },
        }));
    }
}

/// The disk refused a take.
fn refused(track_id: usize, error: &io::Error) -> Event {
    Event::Failed { track_id, reason: error.to_string() }
}

/// The first `audio-<n>.wav` in `folder` that neither exists, nor is being
/// written, nor is named by a recording still held in memory — an undo
/// step's take whose file a save swept still names it — nor by a saved
/// version of the song.
pub(crate) fn free_name(folder: &Path) -> PathBuf {
    free_name_as(folder, NAME)
}

/// [`free_name`] for names beginning `stem` — `import-<n>.wav` for the
/// song's copy of an imported file.
pub(crate) fn free_name_as(folder: &Path, stem: &str) -> PathBuf {
    let versions = crate::versions::audio::named_beside(folder);
    (1u32..)
        .map(|n| folder.join(format!("{stem}-{n}.wav")))
        .find(|p| {
            !p.exists() && !crate::audio_file::part_path(p).exists() && !super::files::in_use(p) && !versions.contains(p)
        })
        .unwrap_or_else(|| folder.join(format!("{stem}.wav")))
}

/// [`free_name`], claimed: its `.part` made at once, so a take starting on
/// this thread and an import copying on another never choose one name
/// between them (see [`crate::audio_file::reserve`]). A name taken in the
/// instant between the look and the claim is passed over for the next.
pub(crate) fn claim_name(folder: &Path) -> io::Result<PathBuf> {
    claim_name_as(folder, NAME)
}

/// [`claim_name`] for names beginning `stem`.
pub(crate) fn claim_name_as(folder: &Path, stem: &str) -> io::Result<PathBuf> {
    for _ in 0..64 {
        let path = free_name_as(folder, stem);
        match crate::audio_file::reserve(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            claimed => return claimed.map(|()| path),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name for a recording"))
}

/// One audio track's ring, read into takes.
pub struct TrackWriter {
    track_id: usize,
    reader: TakeReader,
    /// Stream frames read so far, gaps included.
    consumed: u64,
    /// The take receiving the stream, if one is.
    current: Option<OpenTake>,
    /// Takes whose end is known, waiting for the stream to reach it.
    closing: Vec<OpenTake>,
    scratch: Vec<f32>,
    /// When frames last arrived, for [`PATIENCE`].
    last_frames: Instant,
    /// Lost marks already reported.
    lost_marks: u32,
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
            lost_marks: 0,
        }
    }

    /// Read everything the ring holds, applying every mark at its frame,
    /// into `folder` with each take's source's `lags` of delay — `None`
    /// while that is not measured yet. Answers what landed, failed or was
    /// lost.
    pub fn service(&mut self, folder: &Path, lags: impl Into<Lags>, rate: u32) -> Vec<Event> {
        let lags = lags.into();
        let mut events = Vec::new();
        // A take that started before the first measurement takes it now.
        for take in self.current.iter_mut().chain(self.closing.iter_mut()) {
            if let Some(latency) = lags.of(take.computer) {
                take.latency.get_or_insert(latency);
            }
        }
        loop {
            while let Some(mark) = self.reader.peek_mark().filter(|m| m.frame() <= self.consumed) {
                self.reader.pop_mark();
                self.apply(mark, folder, lags, rate, &mut events);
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
            self.feed(got, rate, &mut events);
            self.last_frames = Instant::now();
        }
        let lost = self.reader.lost_marks.load(Ordering::Relaxed);
        if lost != self.lost_marks {
            let marks = lost.wrapping_sub(self.lost_marks);
            events.push(Event::Lost { track_id: self.track_id, frames: 0, marks });
            self.lost_marks = lost;
        }
        // The input stopped before a stopped take had all of its tail.
        if !self.closing.is_empty() && self.last_frames.elapsed() > PATIENCE {
            for take in self.closing.drain(..) {
                take.finish(self.track_id, rate, &mut events);
            }
        }
        events
    }

    /// The first `frames` pairs of the scratch — the next of the stream —
    /// into every take they belong to.
    fn feed(&mut self, frames: usize, rate: u32, events: &mut Vec<Event>) {
        let pairs = &self.scratch[..frames * 2];
        for take in self.current.iter_mut().chain(self.closing.iter_mut()) {
            if let Some(e) = take.take_in(self.consumed, pairs, rate) {
                events.push(refused(self.track_id, &e));
            }
        }
        self.consumed += frames as u64;
        self.finish_done(rate, events);
    }

    fn apply(&mut self, mark: TakeMark, folder: &Path, lags: Lags, rate: u32, events: &mut Vec<Event>) {
        match mark {
            TakeMark::Start { frame, tick, channels, computer } => {
                self.end_current(frame);
                self.open(folder, Source { channels, computer }, tick, frame, rate, lags.of(computer), events);
            }
            TakeMark::Wrap { frame, tick, channels, computer } => {
                let latency_now = self.current.as_ref().map_or(lags.of(computer), |t| t.latency);
                self.end_current(frame);
                self.open(folder, Source { channels, computer }, tick, frame, rate, latency_now, events);
            }
            TakeMark::Stop { frame } => self.end_current(frame),
            TakeMark::Discard { frame, restart } => {
                // Dropped unfinished: the `.part` goes with it.
                let thrown = self.current.take();
                let source = thrown.as_ref().map_or(Source { channels: 1, computer: false }, |t| Source {
                    channels: t.channels,
                    computer: t.computer,
                });
                drop(thrown);
                if let Some(tick) = restart {
                    self.open(folder, source, tick, frame, rate, lags.of(source.computer), events);
                }
            }
            TakeMark::Gap { frames, .. } => {
                // Silence where the disk lost the sound, so every take keeps
                // its time — and the player told how much went.
                events.push(Event::Lost { track_id: self.track_id, frames, marks: 0 });
                let mut left = frames;
                while left > 0 {
                    let n = left.min(CHUNK as u64) as usize;
                    self.scratch[..n * 2].fill(0.0);
                    self.feed(n, rate, events);
                    left -= n as u64;
                }
            }
        }
        self.finish_done(rate, events);
    }

    /// The take receiving the stream ends at `frame`; its last sound
    /// arrives later by the delay.
    fn end_current(&mut self, frame: u64) {
        if let Some(mut take) = self.current.take() {
            take.end = Some(frame);
            self.closing.push(take);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open(
        &mut self,
        folder: &Path,
        source: Source,
        tick: i64,
        frame: u64,
        rate: u32,
        latency: Option<u64>,
        events: &mut Vec<Event>,
    ) {
        let source = Source { channels: source.channels.max(1), ..source };
        let (take, error) = OpenTake::create(folder, source, tick, frame, rate, latency);
        if let Some(e) = error {
            events.push(Event::Failed {
                track_id: self.track_id,
                reason: format!("cannot write a recording in {}: {e}", folder.display()),
            });
        }
        self.current = Some(take);
    }

    fn finish_done(&mut self, rate: u32, events: &mut Vec<Event>) {
        let consumed = self.consumed;
        for take in self.closing.extract_if(.., |t| t.done(consumed, rate)) {
            take.finish(self.track_id, rate, events);
        }
    }

    /// Finish every take, with whatever each has — the track is going, or
    /// the application is.
    fn finish_all(&mut self, rate: u32) -> Vec<Event> {
        let mut events = Vec::new();
        let takes = self.current.take().into_iter().chain(self.closing.drain(..));
        for take in takes {
            take.finish(self.track_id, rate, &mut events);
        }
        events
    }
}
