//! The WAV files wavetables travel in, read and written whole, with the
//! `clm ` chunk the common wavetable synths read a table's frame size from.
//!
//! A reader of our own rather than the sampler's: the decoder the rest of
//! the program uses skips chunks it does not know, and the `clm ` chunk is
//! the one that matters here. Integer PCM of 8 to 32 bits and 32-bit float
//! are read, the extensible header's format included; channels are mixed
//! to one, since a table is a single line.
//!
//! The `clm ` chunk holds text: `<!>` and the frame size, then a word of
//! eight digits whose first is the frame blend (0 stepped, any other
//! smooth), then whatever its writer adds. Ours reads
//! `<!>2048 10000000 wavetable (phosphor)`: 2048-point frames blended
//! smoothly, our own words after.

/// A WAV file's audio, one channel, and its `clm ` text where it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    pub samples: Vec<f32>,
    pub clm: Option<String>,
}

/// The frame size and blend a `clm ` text names, where it names a size.
#[must_use]
pub fn clm_frames(text: &str) -> Option<(usize, Option<bool>)> {
    let rest = &text[text.find("<!>")? + 3..];
    let mut words = rest.split_whitespace();
    let size = words.next()?.parse::<usize>().ok().filter(|&n| n >= 2)?;
    let smooth = words.next().and_then(|w| w.chars().next()).map(|c| c != '0');
    Some((size, smooth))
}

/// The little-endian word of `bytes` at `at`, if it is there.
fn word(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    let slice = bytes.get(at..at + len)?;
    Some(slice.iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b)))
}

/// A WAV file's bytes, read.
///
/// # Errors
///
/// Words for a player when the bytes are not a WAV this reads.
pub fn read(bytes: &[u8]) -> Result<Wav, String> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file".into());
    }
    let (mut format, mut clm, mut data) = (None, None, None);
    let mut at: usize = 12;
    // Every length is the file's word, so every sum saturates: a length
    // near the top of 32 bits would wrap a 32-bit machine's sum round and
    // walk the chunks for ever.
    while let (Some(id), Some(len)) = (bytes.get(at..at.saturating_add(4)), word(bytes, at.saturating_add(4), 4)) {
        let len = usize::try_from(len).unwrap_or(usize::MAX);
        let start = at + 8;
        let end = start.saturating_add(len).min(bytes.len());
        let body = &bytes[start..end];
        match id {
            b"fmt " => format = Some(body),
            b"clm " => clm = Some(String::from_utf8_lossy(body).trim_end_matches('\0').to_string()),
            b"data" => data = Some(body),
            _ => {}
        }
        // Chunks are padded to an even length.
        at = start.saturating_add(len).saturating_add(len & 1);
    }
    let format = format.ok_or("the WAV has no format chunk")?;
    let data = data.ok_or("the WAV has no audio")?;
    let mut tag = word(format, 0, 2).ok_or("the WAV's format chunk is short")?;
    let channels = word(format, 2, 2).filter(|&c| c > 0).ok_or("the WAV has no channels")? as usize;
    let bits = word(format, 14, 2).ok_or("the WAV's format chunk is short")? as usize;
    // The extensible header names the real format in its sub-format.
    if tag == 0xFFFE {
        tag = word(format, 24, 2).ok_or("the WAV's extended format is short")?;
    }
    // Only what is read below gets past here: a header naming no bits, or
    // twelve, or sixty-four, is refused in words rather than read wrong.
    if !matches!((tag, bits), (3, 32) | (1, 8 | 16 | 24 | 32)) {
        return Err(format!("this WAV holds {bits}-bit samples of a kind this cannot read; save it as 16- or 24-bit PCM, or 32-bit float"));
    }
    let bytes_per = bits.div_ceil(8);
    let sample = |raw: &[u8]| -> Option<f32> {
        match (tag, bits) {
            (3, 32) => Some(f32::from_le_bytes(raw.try_into().ok()?)),
            (1, 8) => Some((f32::from(raw[0]) - 128.0) / 128.0),
            (1, _) => {
                let value = word(raw, 0, bytes_per)?;
                let shift = 64 - bits;
                // Sign-extended from its width.
                Some((((value << shift) as i64) >> shift) as f32 / (1u64 << (bits - 1)) as f32)
            }
            _ => None,
        }
    };
    let frame = bytes_per * channels;
    let mut samples = Vec::with_capacity(data.len() / frame.max(1));
    for chunk in data.chunks_exact(frame) {
        let mut sum = 0.0;
        for c in 0..channels {
            sum += sample(&chunk[c * bytes_per..(c + 1) * bytes_per]).ok_or("the WAV's sample format is one this cannot read")?;
        }
        samples.push(sum / channels as f32);
    }
    Ok(Wav { samples, clm })
}

/// The rate a written table says it was recorded at. A table has no rate of
/// its own; this is the one the other synths expect to see.
const RATE: u32 = 44_100;

/// A table's frames written as a WAV: 32-bit float, one channel, each
/// frame `frame` points long, with a `clm ` chunk naming the frame size and
/// whether frames are blended smoothly.
#[must_use]
pub fn write(points: &[f32], frame: usize, smooth: bool) -> Vec<u8> {
    let clm = format!("<!>{frame} {}0000000 wavetable (phosphor)", u8::from(smooth));
    let clm_len = clm.len() + (clm.len() & 1);
    let data_len = points.len() * 4;
    let mut out = Vec::with_capacity(12 + 24 + 8 + clm_len + 8 + data_len);
    let push32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    let push16 = |out: &mut Vec<u8>, v: u16| out.extend_from_slice(&v.to_le_bytes());
    out.extend_from_slice(b"RIFF");
    push32(&mut out, (4 + 24 + 8 + clm_len + 8 + data_len) as u32);
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    push32(&mut out, 16);
    push16(&mut out, 3);
    push16(&mut out, 1);
    push32(&mut out, RATE);
    push32(&mut out, RATE * 4);
    push16(&mut out, 4);
    push16(&mut out, 32);
    out.extend_from_slice(b"clm ");
    push32(&mut out, clm.len() as u32);
    out.extend_from_slice(clm.as_bytes());
    if clm.len() & 1 == 1 {
        out.push(0);
    }
    out.extend_from_slice(b"data");
    push32(&mut out, data_len as u32);
    for &p in points {
        out.extend_from_slice(&p.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written reads back point for point, its `clm ` naming the
    /// frame size and the blend.
    #[test]
    fn a_written_table_reads_back_exactly() {
        let points: Vec<f32> = (0..4096).map(|i| (i as f32 * 0.37).sin() * 0.9).collect();
        let bytes = write(&points, 2048, true);
        let wav = read(&bytes).unwrap();
        assert_eq!(wav.samples, points);
        assert_eq!(clm_frames(wav.clm.as_deref().unwrap()), Some((2048, Some(true))));
        let stepped = read(&write(&points, 1024, false)).unwrap();
        assert_eq!(clm_frames(stepped.clm.as_deref().unwrap()), Some((1024, Some(false))));
    }

    /// A file made byte by byte the way another writer lays it out: 16-bit
    /// stereo PCM, an odd-length chunk before the audio (padded), a `clm `
    /// chunk after the format, a chunk we do not know at the end.
    #[test]
    fn reads_a_hand_made_clm_file() {
        let mut b = Vec::new();
        let chunk = |b: &mut Vec<u8>, id: &[u8; 4], body: &[u8]| {
            b.extend_from_slice(id);
            b.extend_from_slice(&(body.len() as u32).to_le_bytes());
            b.extend_from_slice(body);
            if body.len() & 1 == 1 {
                b.push(0);
            }
        };
        b.extend_from_slice(b"RIFF\0\0\0\0WAVE");
        let mut fmt = Vec::new();
        for v in [1u16, 2] {
            fmt.extend_from_slice(&v.to_le_bytes());
        }
        fmt.extend_from_slice(&48_000u32.to_le_bytes());
        fmt.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        for v in [4u16, 16] {
            fmt.extend_from_slice(&v.to_le_bytes());
        }
        chunk(&mut b, b"fmt ", &fmt);
        chunk(&mut b, b"clm ", b"<!>2048 01000000 wavetable (someone)");
        chunk(&mut b, b"LIST", b"odd");
        let mut data = Vec::new();
        for i in 0..4096i16 {
            let v = i.wrapping_mul(7);
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        chunk(&mut b, b"data", &data);
        chunk(&mut b, b"junk", b"x");
        let wav = read(&b).unwrap();
        assert_eq!(wav.samples.len(), 4096);
        assert_eq!(wav.samples[3], f32::from(3i16 * 7) / 32768.0);
        assert_eq!(clm_frames(wav.clm.as_deref().unwrap()), Some((2048, Some(false))));
        assert!(read(b"RIFF\0\0\0\0AVI ").is_err());
    }

    /// A 24-bit word is sign-extended from its own width.
    #[test]
    fn a_24_bit_sample_keeps_its_sign() {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF\0\0\0\0WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 1] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&(44_100u32 * 3).to_le_bytes());
        for v in [3u16, 24] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(b"data");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&[0x00, 0x00, 0xC0]);
        assert_eq!(read(&b).unwrap().samples, vec![-0.5]);
    }
}
