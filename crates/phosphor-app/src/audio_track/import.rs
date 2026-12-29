//! An audio file brought into the song as an audio clip — the reading, on
//! a thread of its own.
//!
//! A WAV or an MP3 is decoded, converted to the song's rate when it is at
//! another (see [`phosphor_dsp::resample`]: the mixer then reads it sample
//! for sample), listened to for its tempo, and copied into the folder the
//! song's recordings live in — its `.samples` folder once it has been
//! saved, the run's scratch folder before that — under a recording's name.
//! From there an import is a recording in every way the app knows: the
//! save moves it, the sweep and the saved versions know its name, a buffer
//! held by an undo step keeps its file, and a reopen finds it or keeps the
//! clip's place in red. The player's own file is only ever read.
//!
//! A WAV already at the song's rate is copied byte for byte, as it was. A
//! converted file or an MP3 is written as 32-bit float: a conversion can
//! ring past full scale, and float keeps every sample of it.
//!
//! Everything a long file costs — the decode, the conversion, the copy — is
//! done here, off the screen's thread, in chunks between which a cancel is
//! heard; a cancel leaves no file behind. Where the clip lands is the
//! screen's (`crate::state::audio_import`).

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::{self, Depth};
use crate::state::AudioTake;
use crate::stretch::guess::{self, Guess};

/// The longest file imported, in frames: the MP3 reader's hour at 48 kHz.
/// The sound is held whole in memory, as a recording is, and an hour of
/// stereo is 1.4 GB of it — as much as a Raspberry Pi can spare.
pub const MAX_FRAMES: u32 = audio_file::mp3::MAX_FRAMES as u32;

/// The word every import's copy is named by — `import-<n>.wav` — apart
/// from the recordings' `audio-<n>`, so the sweep can tell the `.part` of
/// a copy a crash left half written (the player still has the file) from
/// a recording's (which may be the only take there is).
pub const NAME: &str = "import";

/// What [`ImportJob::outcome`] says when the player stopped it.
pub const CANCELLED: &str = "cancelled";

/// Whether `path` is a file the import can read: a WAV or an MP3, by its
/// extension in any case.
#[must_use]
pub fn can_read(path: &Path) -> bool {
    audio_file::is_mp3(path) || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"))
}

/// Audio files the import cannot read yet, by extension: named so the
/// refusal can say what to use instead.
const UNREAD: [&str; 6] = ["flac", "aif", "aiff", "ogg", "m4a", "opus"];

/// Why `path` cannot be imported, before anything is read, or `None`
/// when it can be tried.
#[must_use]
pub fn refusal(path: &Path) -> Option<String> {
    if can_read(path) {
        return None;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    Some(if UNREAD.contains(&ext.as_str()) {
        format!(".{ext} can't be read yet \u{b7} use a .wav or .mp3")
    } else {
        "not an audio file \u{b7} a .wav or .mp3 imports".into()
    })
}

/// One file to import.
#[derive(Debug, Clone)]
pub struct Request {
    pub source: PathBuf,
    /// The rate the song plays at: the file is converted to it.
    pub rate: u32,
    /// Where the song's copy goes.
    pub folder: PathBuf,
    /// The song's tempo and the quarter notes in its bar, for the guess.
    pub song: (f64, f64),
}

/// A file imported.
#[derive(Debug)]
pub struct Imported {
    pub source: PathBuf,
    /// The file's name without its extension: the new track's name.
    pub name: String,
    /// The song's copy and its sound. The path is the copy's, whole.
    pub take: AudioTake,
    /// The tempo it was made at, and whether it is a loop — a whole number
    /// of bars long at that tempo.
    pub guess: Option<Guess>,
    /// The file's own rate, when it was converted from it.
    pub converted_from: Option<u32>,
    /// Channels the file had past the two kept.
    pub channels_left_out: u16,
    /// The file ended before its header said it would, and what was there
    /// came in.
    pub cut_short: bool,
}

impl Imported {
    /// How long it plays, in seconds.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.take.pcm.as_ref().map_or(0.0, |p| p.frames() as f64 / f64::from(p.sample_rate.max(1.0)))
    }
}

/// What the job is doing, for its progress line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Stage {
    Reading,
    Converting,
    Copying,
}

/// The job's progress and its stop switch, shared with the screen.
#[derive(Debug, Default)]
struct Watch {
    /// Which file of the batch, from 0.
    file: AtomicU32,
    stage: AtomicU8,
    /// The stage's progress, in thousandths.
    done: AtomicU32,
    /// The file being converted from, while it is.
    from: AtomicU32,
    cancel: AtomicBool,
}

impl Watch {
    fn at(&self, stage: Stage, fraction: f32) -> bool {
        self.stage.store(stage as u8, Ordering::Relaxed);
        self.done.store((fraction.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
        !self.cancel.load(Ordering::Relaxed)
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// An import under way: one file or a batch, read one after another.
pub struct ImportJob {
    thread: JoinHandle<Result<Vec<Result<Imported, String>>, String>>,
    watch: Arc<Watch>,
    names: Vec<String>,
    rate: u32,
}

impl std::fmt::Debug for ImportJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportJob").field("names", &self.names).finish()
    }
}

impl ImportJob {
    /// The import of `requests` begun, in their order.
    ///
    /// # Errors
    ///
    /// Words for a player when the thread cannot be started.
    pub fn start(requests: Vec<Request>) -> Result<Self, String> {
        let names = requests.iter().map(|r| file_name(&r.source)).collect();
        let rate = requests.first().map_or(0, |r| r.rate);
        let watch = Arc::new(Watch::default());
        let watched = Arc::clone(&watch);
        let thread = std::thread::Builder::new()
            .name("phosphor-audio-import".into())
            .spawn(move || run(&requests, &watched))
            .map_err(|e| format!("the import could not start: {e}"))?;
        Ok(Self { thread, watch, names, rate })
    }

    /// "importing vox.mp3 · reading 43% · esc stops", held to `width`
    /// columns by shortening the name first.
    #[must_use]
    pub fn line(&self, width: usize) -> String {
        let file = self.watch.file.load(Ordering::Relaxed) as usize;
        let name = self.names.get(file).map_or("", String::as_str);
        if self.watch.cancelled() {
            return format!("stopping the import of {}", crate::state::elide_right(name, width.saturating_sub(23)));
        }
        let done = self.watch.done.load(Ordering::Relaxed) / 10;
        let stage = match self.watch.stage.load(Ordering::Relaxed) {
            s if s == Stage::Converting as u8 => {
                let from = self.watch.from.load(Ordering::Relaxed);
                format!("{} to {}", rate_words(from), rate_words(self.rate))
            }
            s if s == Stage::Copying as u8 => "copying".into(),
            _ => "reading".into(),
        };
        let batch = if self.names.len() > 1 { format!(" {} of {}", file + 1, self.names.len()) } else { String::new() };
        let rest = format!(" \u{b7} {stage} {done}% \u{b7} esc stops");
        let room = width.saturating_sub("importing".len() + batch.len() + 1 + rest.chars().count());
        format!("importing{batch} {}{rest}", crate::state::elide_right(name, room.max(4)))
    }

    /// Esc: stop at the next chunk, keeping nothing.
    pub fn cancel(&self) {
        self.watch.cancel.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Every file's outcome, in the order asked, waiting for the job if it
    /// is still going.
    ///
    /// # Errors
    ///
    /// [`CANCELLED`] when it was stopped — and then nothing it wrote is
    /// left — or words when the job itself failed.
    pub fn outcome(self) -> Result<Vec<Result<Imported, String>>, String> {
        self.thread.join().unwrap_or_else(|_| Err("the import stopped".into()))
    }
}

/// "44.1k", "48k", "22.05k".
fn rate_words(rate: u32) -> String {
    let k = f64::from(rate) / 1000.0;
    let words = format!("{k:.2}");
    format!("{}k", words.trim_end_matches('0').trim_end_matches('.'))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// The batch, file by file. A cancel takes back every copy the batch made.
fn run(requests: &[Request], watch: &Watch) -> Result<Vec<Result<Imported, String>>, String> {
    let mut done: Vec<Result<Imported, String>> = Vec::with_capacity(requests.len());
    for (i, request) in requests.iter().enumerate() {
        watch.file.store(i as u32, Ordering::Relaxed);
        // A decoder that panics is a file that could not be read, not a
        // lost job.
        let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| import(request, watch)))
            .unwrap_or_else(|_| Err(format!("{}: could not be decoded", file_name(&request.source))));
        if watch.cancelled() {
            for imported in done.iter().flatten().chain(one.as_ref().ok()) {
                forget_copy(imported);
            }
            return Err(CANCELLED.into());
        }
        done.push(one);
    }
    Ok(done)
}

/// Take a copy back off the disk: a cancelled batch keeps nothing.
fn forget_copy(imported: &Imported) {
    let _ = std::fs::remove_file(&imported.take.path);
    super::files::forget(&imported.take.path);
}

/// One file: read, converted, listened to, copied. The error is a
/// sentence for the status bar, or [`CANCELLED`].
fn import(request: &Request, watch: &Watch) -> Result<Imported, String> {
    let source = &request.source;
    // Errors name the file, not the whole path: the line is short.
    let shown = PathBuf::from(file_name(source));
    if let Some(why) = refusal(source) {
        return Err(format!("{}: {why}", shown.display()));
    }
    let stopped = |why: String| if watch.cancelled() { CANCELLED.to_string() } else { why };
    let file = std::fs::File::open(source).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("{}: not found", shown.display()),
        _ => format!("{}: {e}", shown.display()),
    })?;
    let len = file.metadata().map_or(0, |m| m.len());

    // Sized before a byte of sound is read: what would not fit in memory
    // or on the disk is refused now, not part way through. A WAV says its
    // length in its header; an MP3 is held to the decoder's hour by its
    // size here, and measured again once decoded.
    let shape = if audio_file::is_mp3(source) {
        if len > audio_file::mp3::MAX_BYTES {
            return Err(too_long(&shown));
        }
        None
    } else {
        crate::sampler::wav::wav_shape(source).ok()
    };
    if let Some(shape) = shape {
        fits(&shown, request, (shape.frames, shape.rate, shape.channels.min(2)), len)?;
    }

    let reading = io::BufReader::new(Watched { inner: file, read: 0, len, watch });
    let decoded = audio_file::read_sound(reading, &shown, MAX_FRAMES, Some(len)).map_err(stopped)?;
    if watch.cancelled() {
        return Err(CANCELLED.into());
    }
    let pcm = decoded.pcm;
    let own_rate = pcm.sample_rate.round() as u32;
    let converted_from = (own_rate != request.rate).then_some(own_rate);
    // The file's own bytes when nothing would change them: at the song's
    // rate, a WAV whose header tells the truth about all of it.
    let verbatim = converted_from.is_none()
        && !decoded.cut_short
        && shape.is_some_and(|s| s.claimed == pcm.frames());
    fits(&shown, request, (pcm.frames(), own_rate, pcm.channels), if verbatim { len } else { 0 })?;

    // The copy is held in the files registry from before it has a name
    // until the import lets go of it — by a buffer of nothing while it is
    // written, then by its sound — so a save meanwhile cannot sweep it,
    // half written or whole.
    let holding = Arc::new(SamplePcm { data: Vec::new(), channels: 1, sample_rate: 1.0 });
    let target = super::recorder::claim_name_as(&request.folder, NAME)
        .map_err(|e| format!("{}: {e}", request.folder.display()))?;
    let part = audio_file::part_path(&target);
    super::files::note(&target, &holding);
    super::files::note(&part, &holding);
    let let_go = || {
        let _ = std::fs::remove_file(&part);
        super::files::forget(&target);
        super::files::forget(&part);
    };
    let written = match converted_from {
        None if verbatim => audio_file::copy_whole(source, &target, &mut |f| watch.at(Stage::Copying, f)).map(|done| done.then(|| Arc::clone(&pcm))),
        None => audio_file::write_pcm(&target, &pcm, Depth::Float32, &mut |f| watch.at(Stage::Copying, f)).map(|done| done.then(|| Arc::clone(&pcm))),
        Some(from) => {
            watch.from.store(from, Ordering::Relaxed);
            convert_to_disk(pcm, request.rate, &target, watch)
        }
    };
    let pcm = match written {
        Ok(Some(pcm)) => pcm,
        Ok(None) => {
            let_go();
            return Err(CANCELLED.into());
        }
        Err(e) => {
            let_go();
            return Err(format!("{}: {e}", shown.display()));
        }
    };
    super::files::note(&target, &pcm);
    super::files::forget(&part);
    drop(holding);

    let name = source.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let (song_bpm, quarters_per_bar) = request.song;
    let guess = guess::guess(&name, &pcm, (0, pcm.frames()), quarters_per_bar, song_bpm);
    Ok(Imported {
        source: source.clone(),
        name,
        take: AudioTake { path: target, pcm: Some(pcm), skip: 0 },
        guess,
        converted_from,
        channels_left_out: shape.map_or(0, |s| s.channels.saturating_sub(2)),
        cut_short: decoded.cut_short,
    })
}

/// The words for a file longer than an import holds.
fn too_long(shown: &Path) -> String {
    format!("{}: longer than an hour at 48k \u{b7} split it first", shown.display())
}

/// Whether `frames` at `rate` in `channels` fit once converted to the
/// song's rate — in memory, where the sound is held whole, in one WAV and
/// on the disk (`bytes` of it when the copy is the file's own) — or why
/// not, in words.
fn fits(shown: &Path, request: &Request, (frames, rate, channels): (u64, u32, u16), bytes: u64) -> Result<(), String> {
    let out = phosphor_dsp::resample::frames_at(frames, rate, request.rate);
    if frames > u64::from(MAX_FRAMES) || out > u64::from(MAX_FRAMES) {
        return Err(too_long(shown));
    }
    let bytes = if bytes > 0 { bytes } else { audio_file::wav_bytes(out, channels.max(1), Depth::Float32) };
    if bytes > audio_file::WAV_MOST_BYTES {
        return Err(format!("{}: too long for one WAV at {} \u{b7} split it first", shown.display(), rate_words(request.rate)));
    }
    if audio_file::free_space(&request.folder).is_some_and(|free| free < bytes) {
        let mb = bytes.div_ceil(1 << 20);
        return Err(format!("{}: no room on the disk \u{b7} {mb} MB needed", shown.display()));
    }
    Ok(())
}

/// `pcm` converted to `rate` straight onto the disk at `target`, a chunk
/// at a time, and read back: the file's sound is let go of before the
/// converted sound is read in, so the two are never held at once — an
/// hour of stereo is 1.4 GB, and a Raspberry Pi has not got room for two.
/// `None` when the player stopped it.
fn convert_to_disk(pcm: Arc<SamplePcm>, rate: u32, target: &Path, watch: &Watch) -> io::Result<Option<Arc<SamplePcm>>> {
    let mut file = audio_file::WavFile::create(target, rate, pcm.channels.clamp(1, 2), Depth::Float32)?;
    let mut failed = None;
    let finished = phosphor_dsp::resample::convert_into(&pcm, rate, &mut |chunk, done| match file.write(chunk) {
        Ok(()) => watch.at(Stage::Converting, done),
        Err(e) => {
            failed = Some(e);
            false
        }
    });
    if let Some(e) = failed {
        return Err(e);
    }
    if !finished {
        return Ok(None);
    }
    drop(pcm);
    file.close()?.commit()?;
    watch.at(Stage::Copying, 1.0);
    crate::sampler::wav::load_wav_up_to(target, MAX_FRAMES).map(Some).map_err(io::Error::other)
}

/// The file, read through a count of how far it has got: what the progress
/// line says while a file is decoded, and where a cancel is heard. A
/// cancel is an error the decoders stop at.
struct Watched<'a> {
    inner: std::fs::File,
    read: u64,
    len: u64,
    watch: &'a Watch,
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.watch.at(Stage::Reading, self.read as f32 / self.len.max(1) as f32) {
            return Err(io::Error::other(CANCELLED));
        }
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_file::PartFile;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-import-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A click every beat at 120 bpm over a tone, `seconds` long: what
    /// lands where is easy to see.
    fn signal(rate: u32, seconds: f64, channels: u16, peak: f32) -> Vec<f32> {
        let frames = (seconds * f64::from(rate)) as usize;
        let beat = rate as usize / 2;
        (0..frames)
            .flat_map(|i| {
                let tone = 0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / rate as f32).sin();
                let s = if i % beat < 64 { peak } else { tone };
                std::iter::repeat_n(s, usize::from(channels))
            })
            .collect()
    }

    fn write_wav(path: &Path, rate: u32, channels: u16, bits: u16, float: bool, data: &[f32]) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: if float { hound::SampleFormat::Float } else { hound::SampleFormat::Int },
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for &s in data {
            if float {
                w.write_sample(s).unwrap();
            } else {
                let full = f64::from((1u32 << (bits - 1)) - 1);
                w.write_sample((f64::from(s.clamp(-1.0, 1.0)) * full).round() as i32).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    fn request(source: &Path, folder: &Path) -> Request {
        Request { source: source.to_path_buf(), rate: 48_000, folder: folder.to_path_buf(), song: (120.0, 4.0) }
    }

    fn import_now(requests: Vec<Request>) -> Vec<Result<Imported, String>> {
        ImportJob::start(requests).unwrap().outcome().unwrap()
    }

    /// Every rate, depth and width a file comes in: the copy is in the
    /// folder under a recording's name, it reads back as exactly the
    /// buffer that plays — so a reopened song plays what was imported, to
    /// the frame — at the song's rate, as long in time as the file.
    #[test]
    fn every_kind_of_wav_imports_at_the_songs_rate_and_reads_back_as_it_plays() {
        let dir = scratch("matrix");
        let folder = dir.join("song.samples");
        for rate in [44_100, 48_000, 96_000] {
            for (bits, float) in [(16, false), (24, false), (32, true)] {
                for channels in [1u16, 2] {
                    let source = dir.join(format!("in-{rate}-{bits}-{channels}.wav"));
                    write_wav(&source, rate, channels, bits, float, &signal(rate, 1.5, channels, 0.9));
                    let imported = import_now(vec![request(&source, &folder)]).remove(0).unwrap();
                    let pcm = imported.take.pcm.clone().unwrap();
                    let at = format!("{rate} Hz {bits} bit {channels} ch");
                    assert_eq!((pcm.sample_rate, pcm.channels), (48_000.0, channels), "{at}");
                    assert_eq!(pcm.frames(), 72_000, "{at}: not a second and a half");
                    assert_eq!(imported.converted_from, (rate != 48_000).then_some(rate), "{at}");
                    let copy = &imported.take.path;
                    assert_eq!(copy.parent(), Some(folder.as_path()), "{at}");
                    let name = copy.file_name().unwrap().to_string_lossy();
                    assert!(name.starts_with("import-") && name.ends_with(".wav"), "{at}: {name}");
                    let back = crate::sampler::wav::load_wav_up_to(copy, MAX_FRAMES).unwrap();
                    assert_eq!(*back, *pcm, "{at}: the copy is not what plays");
                    if rate == 48_000 {
                        assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(&source).unwrap(), "{at}: not copied as it was");
                    }
                    // The second beat's click is still half a second in.
                    let left: Vec<f32> = pcm.data.iter().step_by(usize::from(channels)).copied().collect();
                    let click = left[23_000..].iter().position(|s| *s > 0.6).unwrap() + 23_000;
                    assert!(click.abs_diff(24_000) <= 2, "{at}: the beat moved to {click}");
                }
            }
        }
        assert!(crate::audio_file::is_mp3(Path::new("x.MP3")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A conversion that rings past full scale keeps it: the copy is float.
    #[test]
    fn a_loud_file_keeps_its_peaks_through_a_conversion() {
        let dir = scratch("loud");
        let source = dir.join("hot.wav");
        write_wav(&source, 44_100, 2, 32, true, &signal(44_100, 1.0, 2, 1.0));
        let imported = import_now(vec![request(&source, &dir.join("song.samples"))]).remove(0).unwrap();
        let peak = imported.take.pcm.as_ref().unwrap().data.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 1.0, "the overs were clipped: {peak}");
        let back = crate::sampler::wav::load_wav_up_to(&imported.take.path, MAX_FRAMES).unwrap();
        assert_eq!(back.data, imported.take.pcm.as_ref().unwrap().data);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An MP3 — the export's own, at 44.1 kHz — decodes gapless, converts,
    /// and is copied as a WAV: the song never decodes it again.
    #[test]
    fn an_mp3_imports_as_a_wav_of_the_songs_rate() {
        let dir = scratch("mp3");
        let source = dir.join("vocal take.mp3");
        let mut mp3 = crate::export::mp3::Mp3File::create(&source, 44_100, 192, "vocal").unwrap();
        mp3.write(&signal(44_100, 2.0, 2, 0.8)).unwrap();
        mp3.close().and_then(PartFile::commit).unwrap();
        let imported = import_now(vec![request(&source, &dir.join("song.samples"))]).remove(0).unwrap();
        assert_eq!(imported.name, "vocal take");
        assert_eq!(imported.converted_from, Some(44_100));
        let pcm = imported.take.pcm.as_ref().unwrap();
        assert_eq!((pcm.frames(), pcm.channels), (96_000, 2));
        assert_eq!(imported.take.path.extension().unwrap(), "wav");
        let left: Vec<f32> = pcm.data.iter().step_by(2).copied().collect();
        assert!(left.iter().position(|s| *s > 0.5).unwrap() < 16, "the first beat is late");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two bars of a loop named for its tempo start out known as a loop
    /// at that tempo; a file the guess can say nothing of has no tempo.
    #[test]
    fn a_loop_says_its_tempo() {
        let dir = scratch("tempo");
        let source = dir.join("break_92bpm.wav");
        write_wav(&source, 48_000, 1, 24, false, &signal(48_000, 2.0 * 4.0 * 60.0 / 92.0, 1, 0.9));
        let guess = import_now(vec![request(&source, &dir.join("song.samples"))]).remove(0).unwrap().guess.unwrap();
        assert!(guess.is_loop && (guess.bpm - 92.0).abs() < 0.01, "{guess:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A batch reads one file after another, each its own answer: one
    /// that cannot be read says why and the others still come in.
    #[test]
    fn a_batch_answers_for_every_file_and_a_bad_one_says_why() {
        let dir = scratch("batch");
        let good = dir.join("good.wav");
        write_wav(&good, 48_000, 2, 16, false, &signal(48_000, 0.5, 2, 0.5));
        let fake = dir.join("fake.wav");
        std::fs::write(&fake, b"not a wav at all").unwrap();
        let flac = dir.join("song.flac");
        std::fs::write(&flac, b"fLaC").unwrap();
        let folder = dir.join("song.samples");
        let answers = import_now(vec![
            request(&good, &folder),
            request(&fake, &folder),
            request(&flac, &folder),
            request(&dir.join("gone.wav"), &folder),
        ]);
        assert!(answers[0].is_ok());
        assert_eq!(answers[1].as_ref().unwrap_err(), "fake.wav: not a WAV file");
        assert_eq!(answers[2].as_ref().unwrap_err(), "song.flac: .flac can't be read yet \u{b7} use a .wav or .mp3");
        assert_eq!(answers[3].as_ref().unwrap_err(), "gone.wav: not found");
        let files: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "a failed file left something behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Esc mid-batch keeps nothing: not the file being read, not the ones
    /// already copied, not a `.part`.
    #[test]
    fn a_cancelled_import_leaves_nothing_behind() {
        let dir = scratch("cancel");
        let folder = dir.join("song.samples");
        let short = dir.join("short.wav");
        write_wav(&short, 48_000, 2, 16, false, &signal(48_000, 0.2, 2, 0.5));
        let long = dir.join("long.wav");
        write_wav(&long, 44_100, 2, 16, false, &signal(44_100, 60.0, 2, 0.5));
        let job = ImportJob::start(vec![request(&short, &folder), request(&long, &folder)]).unwrap();
        while job.watch.file.load(Ordering::Relaxed) == 0 && !job.finished() {
            std::thread::yield_now();
        }
        job.cancel();
        assert!(job.line(60).starts_with("stopping the import of long.wav"), "{}", job.line(60));
        assert_eq!(job.outcome().unwrap_err(), CANCELLED);
        let left: Vec<_> = std::fs::read_dir(&folder).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
        assert!(left.is_empty(), "left behind: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file too long to hold once converted is refused from its header,
    /// before a byte of its sound is read: an hour of 96 kHz is two hours
    /// of frames at 48 — past the ceiling — so the 1.4 GB file (sparse
    /// here, nothing really written) is never decoded into memory.
    #[test]
    fn a_file_too_long_is_refused_before_it_is_read() {
        let dir = scratch("too-long");
        // An hour of stereo 16-bit at `rate`: a header and a sparse file.
        let sparse = |name: &str, rate: u32| {
            let path = dir.join(name);
            write_wav(&path, rate, 2, 16, false, &[0.0; 4]);
            let frames = u64::from(rate) * 3_600;
            let mut bytes = std::fs::read(&path).unwrap();
            let data = (frames * 4) as u32;
            bytes[4..8].copy_from_slice(&(data + 36).to_le_bytes());
            bytes[40..44].copy_from_slice(&data.to_le_bytes());
            std::fs::write(&path, &bytes).unwrap();
            std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(44 + frames * 4).unwrap();
            path
        };
        // Too many frames to read in...
        let watch = Watch::default();
        let started = std::time::Instant::now();
        let why = import(&request(&sparse("set.wav", 96_000), &dir.join("song.samples")), &watch).unwrap_err();
        assert_eq!(why, "set.wav: longer than an hour at 48k \u{b7} split it first");
        assert_eq!(watch.done.load(Ordering::Relaxed), 0, "the sound was read before the refusal");
        assert!(started.elapsed().as_secs() < 5);
        // ...and an hour at 48 kHz is fine to read but two hours of frames
        // once a 96 kHz song converts it.
        let mut song = request(&sparse("hour.wav", 48_000), &dir.join("song.samples"));
        song.rate = 96_000;
        let watch = Watch::default();
        assert_eq!(import(&song, &watch).unwrap_err(), "hour.wav: longer than an hour at 48k \u{b7} split it first");
        assert_eq!(watch.done.load(Ordering::Relaxed), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A WAV cut off part way — a crash, a copy that did not finish — comes
    /// in as far as it goes, and says so; one written as a stream, its
    /// sizes left at 0xFFFFFFFF, comes in whole and says nothing.
    #[test]
    fn a_cut_short_or_streamed_wav_imports_what_is_there() {
        let dir = scratch("cut");
        let whole = dir.join("whole.wav");
        write_wav(&whole, 48_000, 2, 16, false, &signal(48_000, 1.0, 2, 0.5));
        let bytes = std::fs::read(&whole).unwrap();
        let cut = dir.join("cut.wav");
        std::fs::write(&cut, &bytes[..44 + 4 * 24_000 + 2]).unwrap();
        let imported = import_now(vec![request(&cut, &dir.join("song.samples"))]).remove(0).unwrap();
        assert!(imported.cut_short);
        assert_eq!(imported.take.pcm.as_ref().unwrap().frames(), 24_000);

        let mut streamed_bytes = bytes.clone();
        streamed_bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        streamed_bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        let streamed = dir.join("streamed.wav");
        std::fs::write(&streamed, &streamed_bytes).unwrap();
        let imported = import_now(vec![request(&streamed, &dir.join("song.samples"))]).remove(0).unwrap();
        assert!(!imported.cut_short, "a stream's end was taken for a cut");
        assert_eq!(imported.take.pcm.as_ref().unwrap().frames(), 48_000);
        // Its copy is a WAV that tells the truth about its length.
        let copy = crate::sampler::wav::wav_shape(&imported.take.path).unwrap();
        assert_eq!(copy.claimed, 48_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writers choosing a recording's name at the same moment — a take
    /// starting while a file is copied in — each get one of their own: a
    /// name is claimed, not just found free.
    #[test]
    fn names_are_claimed_so_two_writers_never_share_one() {
        let dir = scratch("claim");
        let claims: Vec<PathBuf> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..8).map(|_| s.spawn(|| super::super::recorder::claim_name(&dir).unwrap())).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut names: Vec<_> = claims.iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 8, "two writers were given one name");
        assert!(claims.iter().all(|p| audio_file::part_path(p).is_file()), "a claim left nothing to show for it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The progress line names the stage and fits sixty columns, the name
    /// shortened before anything else.
    #[test]
    fn the_progress_line_fits_and_names_the_stage() {
        let watch = Arc::new(Watch::default());
        let job = ImportJob {
            thread: std::thread::spawn(|| Ok(Vec::new())),
            watch: Arc::clone(&watch),
            names: vec!["a_vocal_take_with_a_long_name.mp3".into(), "b.wav".into()],
            rate: 48_000,
        };
        watch.at(Stage::Reading, 0.43);
        assert_eq!(job.line(80), "importing 1 of 2 a_vocal_take_with_a_long_name.mp3 \u{b7} reading 43% \u{b7} esc stops");
        watch.from.store(44_100, Ordering::Relaxed);
        watch.at(Stage::Converting, 0.5);
        let line = job.line(60);
        assert!(line.chars().count() <= 60 && line.contains("44.1k to 48k 50%"), "{line}");
        watch.at(Stage::Copying, 1.0);
        assert!(job.line(60).contains("copying 100%"));
        assert_eq!(rate_words(22_050), "22.05k");
    }
}
