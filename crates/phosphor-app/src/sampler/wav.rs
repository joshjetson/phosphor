//! WAV decoding for the sampler — the only place in the tree a sample
//! file is opened.
//!
//! Everything lands as interleaved `f32` at the file's *native* rate; the
//! engine owns rate conversion, because it is the engine that knows what
//! rate the device is running at today. Files with more than two channels
//! keep their first two — a surround stem loaded into a drum pad wants
//! its front pair, not an error.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

/// Longest file accepted, in frames — ten minutes of 48 kHz. A sampler
/// pad is a sound, not an album side, and a decode this large would sit
/// on the UI thread while it runs.
///
/// Public because a rendered take has to respect it too: a resample long
/// enough to be refused by its own loader would vanish on the next
/// session load. See [`crate::sampler::render`].
pub const MAX_FRAMES: u32 = 48_000 * 60 * 10;

/// Decode `path` into PCM. The error is a sentence for the status bar,
/// not a code: the player reads it where they typed the path.
pub fn load_wav(path: &Path) -> Result<Arc<SamplePcm>, String> {
    load_wav_up_to(path, MAX_FRAMES)
}

/// [`load_wav`] with a ceiling of the caller's: an audio track's recording
/// is a whole take of a song, where a pad is a sound. See
/// [`crate::audio_track::MAX_FRAMES`].
pub fn load_wav_up_to(path: &Path, max_frames: u32) -> Result<Arc<SamplePcm>, String> {
    open_wav(path, max_frames).map(|read| read.pcm)
}

/// [`load_wav_up_to`], saying whether the file ended early.
fn open_wav(path: &Path, max_frames: u32) -> Result<Decoded, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {}", path.display(), reason(e.into())))?;
    let len = file.metadata().ok().map(|m| m.len());
    let read = read_wav(std::io::BufReader::new(file), path, max_frames, len)?;
    if read.cut_short {
        tracing::warn!("{}: the file is cut short — read what was there", path.display());
    }
    Ok(read)
}

/// A WAV decoded, and whether it stopped before its header said it would.
#[derive(Debug)]
pub struct Decoded {
    pub pcm: Arc<SamplePcm>,
    /// The file ends before the sound its header promises: a recording a
    /// crash or a full disk cut off, or a copy that did not finish. What
    /// was there is in `pcm`.
    pub cut_short: bool,
}

/// What a WAV's header says, and what its length leaves room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavShape {
    pub rate: u32,
    /// Every channel the file holds; two at most are read.
    pub channels: u16,
    /// The frames there are: the header's count, or as many as the file's
    /// length holds when that is fewer — a file cut short, or one written
    /// as a stream whose sizes were never filled in (`0xFFFFFFFF`).
    pub frames: u64,
    /// The frames the header claims, true or not.
    pub claimed: u64,
}

/// The bytes ahead of the sound in the plainest WAV. A fuller header only
/// makes the frames the length leaves room for a few fewer.
const PLAIN_HEADER: u64 = 44;

impl WavShape {
    fn of(spec: hound::WavSpec, claimed: u32, len: Option<u64>) -> Self {
        let block = u64::from(spec.channels.max(1)) * u64::from(spec.bits_per_sample.div_ceil(8).max(1));
        let room = len.map_or(u64::MAX, |len| len.saturating_sub(PLAIN_HEADER) / block);
        Self { rate: spec.sample_rate, channels: spec.channels, frames: u64::from(claimed).min(room), claimed: u64::from(claimed) }
    }
}

/// The shape of the WAV at `path`, from its header alone — what a caller
/// can refuse a file by before reading a byte of its sound.
pub fn wav_shape(path: &Path) -> Result<WavShape, String> {
    let shown = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{shown}: {}", reason(e.into())))?;
    let len = file.metadata().ok().map(|m| m.len());
    let source = honest_sizes(std::io::BufReader::new(file), len).map_err(|e| format!("{shown}: {}", reason(e.into())))?;
    let reader = hound::WavReader::new(source).map_err(|e| format!("{shown}: {}", reason(e)))?;
    Ok(WavShape::of(reader.spec(), reader.duration(), len))
}

/// How much of a WAV's opening is looked through for its sizes.
const HEAD: u64 = 64 << 10;

/// The size a stream writes into a WAV's header when it cannot know how
/// long the file will be, and leaves there.
const UNFILLED: u32 = u32::MAX;

/// A WAV read with the sizes a stream left unfilled put right from the
/// file's `len`: the whole file's, and its sound's — what lets a file
/// recorded as a stream be read to its end rather than refused.
fn honest_sizes<R: std::io::Read>(mut source: R, len: Option<u64>) -> std::io::Result<std::io::Chain<std::io::Cursor<Vec<u8>>, R>> {
    use std::io::Read;
    let mut head = Vec::new();
    source.by_ref().take(HEAD).read_to_end(&mut head)?;
    if let Some(len) = len {
        mend_sizes(&mut head, len);
    }
    Ok(std::io::Cursor::new(head).chain(source))
}

/// [`honest_sizes`]'s mending, in the opening bytes `head` of a file `len`
/// long. Only the unfilled sizes are touched: a size that runs past the
/// end of a file cut short is left to say so.
fn mend_sizes(head: &mut [u8], len: u64) {
    let word = |head: &[u8], at: usize| head.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if head.get(0..4) != Some(b"RIFF") || head.get(8..12) != Some(b"WAVE") {
        return;
    }
    if word(head, 4) == Some(UNFILLED) {
        let whole = len.saturating_sub(8).min(u64::from(UNFILLED - 1)) as u32;
        head[4..8].copy_from_slice(&whole.to_le_bytes());
    }
    let (mut at, mut block) = (12usize, 1u64);
    while let (Some(id), Some(size)) = (head.get(at..at + 4).map(<[u8]>::to_vec), word(head, at + 4)) {
        if id == b"fmt " {
            if let Some(b) = head.get(at + 20..at + 22) {
                block = u64::from(u16::from_le_bytes([b[0], b[1]])).max(1);
            }
        }
        if id == b"data" {
            if size == UNFILLED {
                let room = len.saturating_sub(at as u64 + 8) / block * block;
                let room = room.min(u64::from(UNFILLED - 1)) as u32;
                head[at + 4..at + 8].copy_from_slice(&room.to_le_bytes());
            }
            return;
        }
        let next = (at as u64 + 8 + u64::from(size) + u64::from(size & 1)) as usize;
        if next <= at {
            return;
        }
        at = next;
    }
}

/// [`load_wav_up_to`] from a reader already open on the file at `path`,
/// `len` bytes long when that is known — the audio import reads through
/// one that watches how far it has got. A file that ends early gives what
/// it has.
pub fn read_wav(source: impl std::io::Read, path: &Path, max_frames: u32, len: Option<u64>) -> Result<Decoded, String> {
    let shown = path.display();
    let source = honest_sizes(source, len).map_err(|e| format!("{shown}: {}", reason(e.into())))?;
    let mut reader = hound::WavReader::new(source).map_err(|e| format!("{shown}: {}", reason(e)))?;
    let spec = reader.spec();
    if spec.channels == 0 {
        return Err(format!("{shown}: no channels"));
    }
    let claimed = reader.duration();
    let shape = WavShape::of(spec, claimed, len);
    if shape.frames > u64::from(max_frames) {
        // The ceiling is frames, which is memory: at the file's own rate.
        let minutes = max_frames / spec.sample_rate.max(1) / 60;
        return Err(format!("{shown}: over {minutes} minutes — too long to open"));
    }

    let channels = usize::from(spec.channels);
    let keep = channels.min(2);
    let mut data = Vec::with_capacity(shape.frames as usize * keep);

    // hound yields samples interleaved; fold every frame down to the
    // first two channels. The scale for ints is 2^(bits-1): 16-bit says
    // 32768, 24-bit says 8388608, and a full-scale negative sample maps
    // to exactly -1.0. The end of the file before the end of the sound is
    // where the reading stops, not an error: what was there is kept.
    let mut ended_early = false;
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for (i, s) in reader.samples::<f32>().enumerate() {
                let s = match s {
                    Ok(s) => s,
                    Err(e) if is_end(&e) => {
                        ended_early = true;
                        break;
                    }
                    Err(e) => return Err(format!("{shown}: {}", reason(e))),
                };
                if i % channels < keep {
                    // A float file can carry NaN or infinity, and one such
                    // sample is enough to latch the engine's DC blocker and
                    // silence the whole track until reset. Audio that is
                    // not a number is silence, decided here at the door.
                    data.push(if s.is_finite() { s } else { 0.0 });
                }
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            for (i, s) in reader.samples::<i32>().enumerate() {
                let s = match s {
                    Ok(s) => s,
                    Err(e) if is_end(&e) => {
                        ended_early = true;
                        break;
                    }
                    Err(e) => return Err(format!("{shown}: {}", reason(e))),
                };
                if i % channels < keep {
                    data.push(s as f32 * scale);
                }
            }
        }
    }
    // A frame the end cut through is not a frame.
    data.truncate(data.len() / keep * keep);

    if data.is_empty() {
        return Err(format!("{shown}: no audio in the file"));
    }
    Ok(Decoded {
        pcm: Arc::new(SamplePcm { data, channels: keep as u16, sample_rate: spec.sample_rate as f32 }),
        cut_short: ended_early,
    })
}

/// Whether hound stopped because the file ran out.
fn is_end(e: &hound::Error) -> bool {
    match e {
        // hound says it in words of its own, under another kind.
        hound::Error::IoError(io) => io.kind() == std::io::ErrorKind::UnexpectedEof || io.to_string().contains("enough bytes"),
        hound::Error::FormatError(words) => words.contains("enough bytes"),
        _ => false,
    }
}

/// Decode each file once, however many layers name it.
///
/// A kit that chops one recording across the bed stores that recording's
/// path on every chop, and a session open that decoded per layer brought a
/// five-minute break back as eighty-eight copies of itself — gigabytes, and
/// a load that sat on the UI thread for all of them. Through this, every
/// layer naming the file shares the one buffer, the way it did before the
/// save, and the memory line counts it once again.
///
/// Keyed on where the file really is rather than how it was spelled: `kick`,
/// `./kick.wav` and an absolute path to the same file are one decode. A
/// failure is remembered too, so a missing file is asked after once and
/// every layer that wanted it hears the same sentence.
///
/// Scoped to one load and then dropped. Held longer it would pin audio the
/// kit has let go of, and hand back a stale decode of a file edited on disk
/// since.
#[derive(Default)]
pub struct WavCache {
    decoded: HashMap<PathBuf, Result<Arc<SamplePcm>, String>>,
    /// The names of the files that ended before their headers said, once
    /// each: what an open tells the player plays shorter than it was.
    pub cut_short: Vec<String>,
}

impl WavCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// [`load_wav`], answered from memory when this file was already asked for.
    pub fn load(&mut self, path: &Path) -> Result<Arc<SamplePcm>, String> {
        self.load_up_to(path, MAX_FRAMES)
    }

    /// [`load_wav_up_to`], answered from memory the same way.
    pub fn load_up_to(&mut self, path: &Path, max_frames: u32) -> Result<Arc<SamplePcm>, String> {
        // A path that cannot be canonicalized does not exist yet, and its
        // spelling is the only identity it has; the decode will say so.
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let cut_short = &mut self.cut_short;
        self.decoded
            .entry(key)
            .or_insert_with(|| {
                open_wav(path, max_frames).map(|read| {
                    if read.cut_short {
                        cut_short.push(path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned()));
                    }
                    read.pcm
                })
            })
            .clone()
    }
}

/// hound's errors in the player's language.
fn reason(e: hound::Error) -> String {
    match e {
        hound::Error::IoError(io) if io.kind() == std::io::ErrorKind::NotFound => {
            "not found".into()
        }
        hound::Error::FormatError(_) => "not a WAV file".into(),
        hound::Error::Unsupported => "a WAV flavour this build cannot read".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("phosphor_wav_tests");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn write_wav(name: &str, spec: hound::WavSpec, write: impl Fn(&mut hound::WavWriter<std::io::BufWriter<std::fs::File>>)) -> std::path::PathBuf {
        let path = tmp(name);
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        write(&mut w);
        w.finalize().unwrap();
        path
    }

    #[test]
    fn sixteen_bit_mono_lands_at_the_right_scale() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let path = write_wav("m16.wav", spec, |w| {
            w.write_sample(i16::MAX as i32).unwrap();
            w.write_sample(i16::MIN as i32).unwrap();
            w.write_sample(0).unwrap();
        });
        let pcm = load_wav(&path).unwrap();
        assert_eq!(pcm.channels, 1);
        assert_eq!(pcm.frames(), 3);
        assert!((pcm.data[0] - (32_767.0 / 32_768.0)).abs() < 1e-6);
        assert_eq!(pcm.data[1], -1.0);
        assert_eq!(pcm.data[2], 0.0);
    }

    #[test]
    fn a_48k_stereo_float_file_keeps_its_rate_and_channels() {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let path = write_wav("s48.wav", spec, |w| {
            for i in 0..10 {
                w.write_sample(i as f32 * 0.1).unwrap(); // left
                w.write_sample(-0.5f32).unwrap(); // right
            }
        });
        let pcm = load_wav(&path).unwrap();
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.sample_rate, 48_000.0);
        assert_eq!(pcm.frames(), 10);
        assert!((pcm.data[2] - 0.1).abs() < 1e-6); // frame 1 left
        assert_eq!(pcm.data[3], -0.5); // frame 1 right
    }

    #[test]
    fn twenty_four_bit_uses_its_own_scale() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let path = write_wav("m24.wav", spec, |w| {
            w.write_sample(-(1 << 23)).unwrap(); // full-scale negative
            w.write_sample((1 << 23) - 1).unwrap();
        });
        let pcm = load_wav(&path).unwrap();
        assert_eq!(pcm.data[0], -1.0);
        assert!((pcm.data[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_four_channel_file_keeps_its_front_pair() {
        let spec = hound::WavSpec {
            channels: 4,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let path = write_wav("quad.wav", spec, |w| {
            for frame in 0..3i32 {
                for ch in 0..4 {
                    w.write_sample(frame * 4 + ch).unwrap();
                }
            }
        });
        let pcm = load_wav(&path).unwrap();
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.frames(), 3);
        // Frame 1 kept channels 0 and 1 (raw values 4 and 5), not 2 and 3.
        let scale = 1.0 / 32_768.0;
        assert!((pcm.data[2] - 4.0 * scale).abs() < 1e-9);
        assert!((pcm.data[3] - 5.0 * scale).abs() < 1e-9);
    }

    #[test]
    fn a_missing_file_reads_as_a_sentence() {
        let err = load_wav(Path::new("/nowhere/kick.wav")).unwrap_err();
        assert!(err.contains("not found"), "{err}");
    }

    #[test]
    fn a_file_that_is_not_wav_says_so() {
        let path = tmp("not_audio.wav");
        std::fs::write(&path, b"this is a text file wearing a wav extension").unwrap();
        let err = load_wav(&path).unwrap_err();
        assert!(err.contains("not a WAV"), "{err}");
    }

    #[test]
    fn a_nan_in_a_float_file_becomes_silence_at_the_door() {
        // One non-finite sample used to latch the engine's DC blocker and
        // silence the whole track until reset. Audio that is not a number
        // is decided here, once, before the engine ever sees it.
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let path = write_wav("nan.wav", spec, |w| {
            w.write_sample(0.5f32).unwrap();
            w.write_sample(f32::NAN).unwrap();
            w.write_sample(f32::INFINITY).unwrap();
            w.write_sample(f32::NEG_INFINITY).unwrap();
            w.write_sample(-0.25f32).unwrap();
        });
        let pcm = load_wav(&path).unwrap();
        assert!(pcm.data.iter().all(|s| s.is_finite()), "a non-finite sample got through");
        assert_eq!(pcm.data[0], 0.5);
        assert_eq!(pcm.data[1], 0.0);
        assert_eq!(pcm.data[2], 0.0);
        assert_eq!(pcm.data[3], 0.0);
        assert_eq!(pcm.data[4], -0.25);
    }

    #[test]
    fn an_empty_wav_is_refused() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let path = write_wav("empty.wav", spec, |_| {});
        let err = load_wav(&path).unwrap_err();
        assert!(err.contains("no audio"), "{err}");
    }

    fn mono_spec() -> hound::WavSpec {
        hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        }
    }

    /// The chopped-break case: many layers, one file, one buffer.
    #[test]
    fn a_file_named_twice_is_decoded_once() {
        let path = write_wav("cache-twice.wav", mono_spec(), |w| w.write_sample(100i16).unwrap());
        let mut cache = WavCache::new();
        let first = cache.load(&path).unwrap();
        let second = cache.load(&path).unwrap();
        assert!(Arc::ptr_eq(&first, &second), "the second layer decoded its own copy");
    }

    /// Two spellings of one file are one file — the bare name a kit stores
    /// and the absolute path a picker hands back must not double the audio.
    #[test]
    fn two_spellings_of_one_file_share_the_decode() {
        let path = write_wav("cache-spelling.wav", mono_spec(), |w| w.write_sample(1i16).unwrap());
        let dir = path.parent().unwrap();
        let dotted = dir.join(".").join("cache-spelling.wav");
        let mut cache = WavCache::new();
        let plain = cache.load(&path).unwrap();
        let other = cache.load(&dotted).unwrap();
        assert!(Arc::ptr_eq(&plain, &other), "a second spelling decoded a second copy");
    }

    #[test]
    fn different_files_stay_different() {
        let a = write_wav("cache-a.wav", mono_spec(), |w| w.write_sample(1i16).unwrap());
        let b = write_wav("cache-b.wav", mono_spec(), |w| w.write_sample(2i16).unwrap());
        let mut cache = WavCache::new();
        let (a, b) = (cache.load(&a).unwrap(), cache.load(&b).unwrap());
        assert!(!Arc::ptr_eq(&a, &b));
        assert_ne!(a.data, b.data, "one file answered for another");
    }

    /// A missing file is the same sentence for every layer that wanted it,
    /// and a file that fails does not poison one that works.
    #[test]
    fn a_missing_file_fails_the_same_way_every_time() {
        let mut cache = WavCache::new();
        let gone = tmp("cache-never-written.wav");
        let first = cache.load(&gone).unwrap_err();
        assert_eq!(cache.load(&gone).unwrap_err(), first);
        assert!(first.contains("not found"), "{first}");
        let here = write_wav("cache-here.wav", mono_spec(), |w| w.write_sample(3i16).unwrap());
        assert!(cache.load(&here).is_ok());
    }
}
