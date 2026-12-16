//! WAV, streamed: 16-bit with dither, 24-bit, or 32-bit float.

use std::fs::File;
use std::io::{self, BufWriter};
use std::path::Path;

use super::part::PartFile;

/// How a WAV stores each sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// 16-bit, with TPDF dither: the mix is float, and cutting it to 16
    /// bits without dither turns the quietest passages — a fade, a reverb
    /// tail — into distortion that follows the music.
    Int16,
    /// 24-bit: no dither needed; the rounding is under any converter's own
    /// noise.
    Int24,
    /// 32-bit float, the mix exactly as the engine made it.
    Float32,
}

impl Depth {
    /// Bytes one sample takes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        match self {
            Self::Int16 => 2,
            Self::Int24 => 3,
            Self::Float32 => 4,
        }
    }

    fn spec(self, sample_rate: u32, channels: u16) -> hound::WavSpec {
        let (bits_per_sample, sample_format) = match self {
            Self::Int16 => (16, hound::SampleFormat::Int),
            Self::Int24 => (24, hound::SampleFormat::Int),
            Self::Float32 => (32, hound::SampleFormat::Float),
        };
        hound::WavSpec { channels, sample_rate, bits_per_sample, sample_format }
    }
}

/// The most header a WAV from this writer carries: hound writes the
/// extensible format — `RIFF`, a 40-byte `fmt ` chunk and the `data` header —
/// for 24-bit and float, and a plain 16-byte `fmt ` for 16-bit.
const WAV_HEADER_BYTES: u64 = 12 + 8 + 40 + 8;

/// The size of a WAV of `frames` frames of `channels` at `depth`, at most a
/// header's difference from exact.
#[must_use]
pub fn wav_bytes(frames: u64, channels: u16, depth: Depth) -> u64 {
    WAV_HEADER_BYTES + frames * u64::from(channels) * depth.bytes()
}

/// A WAV being written block by block under a `.part` name.
pub struct WavFile {
    writer: hound::WavWriter<BufWriter<File>>,
    part: PartFile,
    depth: Depth,
    dither: Dither,
}

impl WavFile {
    pub fn create(target: &Path, sample_rate: u32, channels: u16, depth: Depth) -> io::Result<Self> {
        let (part, file) = PartFile::create(target)?;
        let writer = hound::WavWriter::new(BufWriter::new(file), depth.spec(sample_rate, channels))
            .map_err(hound_error)?;
        Ok(Self { writer, part, depth, dither: Dither::new() })
    }

    /// Interleaved samples, in order.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        for &sample in samples {
            let written = match self.depth {
                Depth::Float32 => self.writer.write_sample(sample),
                Depth::Int24 => self.writer.write_sample(quantize(f64::from(sample), 24, 0.0)),
                Depth::Int16 => {
                    let noise = self.dither.next();
                    self.writer.write_sample(quantize(f64::from(sample), 16, noise) as i16)
                }
            };
            written.map_err(hound_error)?;
        }
        Ok(())
    }

    /// Finish the header and close the file, on the disk and still under
    /// its `.part` name: the caller commits it once everything it is
    /// writing is whole.
    pub fn close(self) -> io::Result<PartFile> {
        self.writer.finalize().map_err(hound_error)?;
        self.part.sync()?;
        Ok(self.part)
    }
}

/// A sample in `bits` signed integer steps, with `noise` (in steps) added
/// before rounding, held inside the format's range.
fn quantize(sample: f64, bits: u32, noise: f64) -> i32 {
    let full = f64::from((1u32 << (bits - 1)) - 1);
    (sample * full + noise).round().clamp(-full - 1.0, full) as i32
}

fn hound_error(error: hound::Error) -> io::Error {
    match error {
        hound::Error::IoError(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

/// Triangular dither, one step peak: the difference of two uniform draws.
///
/// From a fixed seed, so the same song exports to the same bytes every time
/// — which is what lets a test hold a 16-bit export to the render it came
/// from, and a player compare two exports by checksum.
struct Dither {
    state: u64,
}

impl Dither {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    fn new() -> Self {
        Self { state: Self::SEED }
    }

    /// xorshift64*: plenty for noise nobody hears, and no dependency.
    fn uniform(&mut self) -> f64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        let bits = self.state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }

    fn next(&mut self) -> f64 {
        self.uniform() - self.uniform()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_round_into_the_format_and_never_wrap() {
        assert_eq!(quantize(0.0, 24, 0.0), 0);
        assert_eq!(quantize(1.0, 24, 0.0), 8_388_607);
        assert_eq!(quantize(-1.0, 24, 0.0), -8_388_607);
        assert_eq!(quantize(4.0, 16, 0.0), 32_767, "an over that wrapped would be a click");
        assert_eq!(quantize(-4.0, 16, 0.0), -32_768);
    }

    /// The dither is triangular, centred, and the same every time.
    #[test]
    fn the_dither_is_triangular_and_repeatable() {
        let mut a = Dither::new();
        let draws: Vec<f64> = (0..100_000).map(|_| a.next()).collect();
        assert!(draws.iter().all(|d| d.abs() <= 1.0));
        let mean = draws.iter().sum::<f64>() / draws.len() as f64;
        assert!(mean.abs() < 0.01, "the dither is off centre: {mean}");
        let near_zero = draws.iter().filter(|d| d.abs() < 0.5).count() as f64 / draws.len() as f64;
        assert!((near_zero - 0.75).abs() < 0.01, "not triangular: {near_zero}");
        let mut b = Dither::new();
        assert!(draws.iter().all(|&d| d == b.next()));
    }
}
