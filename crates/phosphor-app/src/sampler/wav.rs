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
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {}", path.display(), reason(e.into())))?;
    read_wav(std::io::BufReader::new(file), path, max_frames)
}

/// [`load_wav_up_to`] from a reader already open on the file at `path` —
/// the audio import reads through one that watches how far it has got.
pub fn read_wav(source: impl std::io::Read, path: &Path, max_frames: u32) -> Result<Arc<SamplePcm>, String> {
    let shown = path.display();
    let mut reader = hound::WavReader::new(source).map_err(|e| format!("{shown}: {}", reason(e)))?;
    let spec = reader.spec();
    if spec.channels == 0 {
        return Err(format!("{shown}: no channels"));
    }
    if reader.duration() > max_frames {
        // The ceiling is frames, which is memory: at the file's own rate.
        let minutes = max_frames / spec.sample_rate.max(1) / 60;
        return Err(format!("{shown}: over {minutes} minutes — too long to open"));
    }

    let channels = usize::from(spec.channels);
    let keep = channels.min(2);
    let frames = reader.duration() as usize;
    let mut data = Vec::with_capacity(frames * keep);

    // hound yields samples interleaved; fold every frame down to the
    // first two channels. The scale for ints is 2^(bits-1): 16-bit says
    // 32768, 24-bit says 8388608, and a full-scale negative sample maps
    // to exactly -1.0.
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for (i, s) in reader.samples::<f32>().enumerate() {
                let s = s.map_err(|e| format!("{shown}: {}", reason(e)))?;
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
                let s = s.map_err(|e| format!("{shown}: {}", reason(e)))?;
                if i % channels < keep {
                    data.push(s as f32 * scale);
                }
            }
        }
    }

    if data.is_empty() {
        return Err(format!("{shown}: no audio in the file"));
    }
    Ok(Arc::new(SamplePcm {
        data,
        channels: keep as u16,
        sample_rate: spec.sample_rate as f32,
    }))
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
        self.decoded.entry(key).or_insert_with(|| load_wav_up_to(path, max_frames)).clone()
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
