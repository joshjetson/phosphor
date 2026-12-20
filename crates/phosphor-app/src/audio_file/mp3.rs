//! Reading an MP3: decoded whole, gapless, to the PCM every player shares.
//!
//! The decoder is rusty_mp3's — pure Rust, Apache-2.0, already what the
//! export writes MP3s with — so it builds for Windows and a Raspberry Pi
//! with nothing but cargo. An MP3 cannot say on its own where its sound
//! starts: the encoder primes it with silence and pads its last frame. A
//! LAME tag in the first frame says how much, and a loop read without it
//! starts a few tens of milliseconds late — off the beat for good, when it
//! goes round and round. So the tag is read here and the decode trimmed to
//! the music, as gapless players do.

use std::path::Path;
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

/// The decoder's own delay, which comes on top of the encoder's: LAME's
/// and FFmpeg's 528 + 1.
const DECODER_DELAY: usize = 529;

/// The longest MP3 opened, in frames: an hour at 48 kHz — a DJ track or
/// a long set, not an album. Decoded off the screen's thread, see the
/// playground's loader.
pub const MAX_FRAMES: usize = 48_000 * 60 * 60;

/// Decode the MP3 at `path`. The error is a sentence for the status bar.
pub fn load_mp3(path: &Path) -> Result<Arc<SamplePcm>, String> {
    let shown = path.display();
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{shown}: not found"),
        _ => format!("{shown}: {e}"),
    })?;
    decode(&bytes).map_err(|why| format!("{shown}: {why}"))
}

/// Decode MP3 bytes, trimmed to the music when the stream says where that
/// is. Mono stays mono; more than two channels cannot happen in MP3.
pub fn decode(bytes: &[u8]) -> Result<Arc<SamplePcm>, &'static str> {
    let mut decoder = rusty_mp3::Mp3Decoder::new();
    decoder.push(bytes);
    decoder.flush();
    let mut data = Vec::new();
    let (mut channels, mut rate, mut first_frame) = (0u16, 0u32, 0usize);
    while let Ok(frame) = decoder.next_frame() {
        if channels == 0 {
            channels = frame.channels.clamp(1, 2);
            rate = frame.sample_rate;
            first_frame = frame.samples.len() / usize::from(frame.channels.max(1));
        }
        // A stream that changes shape part-way is not one this can read as
        // one sound: what came first is kept.
        if frame.channels.clamp(1, 2) != channels || frame.sample_rate != rate {
            break;
        }
        // NaN or infinity in a decode would latch a filter downstream and
        // silence the track: not a number is silence, decided at the door.
        data.extend(frame.samples.iter().map(|&s| if s.is_finite() { s } else { 0.0 }));
        if data.len() / usize::from(channels) > MAX_FRAMES {
            return Err("over an hour long \u{2014} too long to open");
        }
    }
    if data.is_empty() || rate == 0 {
        return Err("not an MP3, or no audio in it");
    }
    let width = usize::from(channels);
    let total = data.len() / width;
    let (start, end) = match gapless(bytes) {
        // The tag's frame decodes as a frame of silence of its own, ahead
        // of the music's delay.
        Some((delay, padding)) => {
            let start = first_frame + delay + DECODER_DELAY;
            (start.min(total), total.saturating_sub(padding.saturating_sub(DECODER_DELAY)).max(start.min(total)))
        }
        None => (0, total),
    };
    if end <= start {
        return Err("no audio in it");
    }
    data.truncate(end * width);
    data.drain(..start * width);
    Ok(Arc::new(SamplePcm { data, channels, sample_rate: rate as f32 }))
}

/// The encoder's delay and padding from a LAME tag in the first frame, in
/// frames: `None` when there is no such tag, and the decode is kept whole.
fn gapless(bytes: &[u8]) -> Option<(usize, usize)> {
    // Past an ID3 tag, to the first frame.
    let mut at = 0;
    if bytes.starts_with(b"ID3") && bytes.len() >= 10 {
        let size = bytes[6..10].iter().fold(0usize, |n, &b| (n << 7) | usize::from(b & 0x7F));
        at = 10 + size;
    }
    // The Xing/Info header sits a side-information's length into the
    // frame; the few lengths there are cover every layout, so it is
    // looked for in the first frame's opening bytes rather than worked
    // out from the header.
    let frame = bytes.get(at..at.checked_add(200)?.min(bytes.len()))?;
    let xing = frame.windows(4).position(|w| w == b"Xing" || w == b"Info")?;
    let flags = u32::from_be_bytes(frame.get(xing + 4..xing + 8)?.try_into().ok()?);
    // The fields the flags say are present: frames, bytes, a 100-byte
    // table, a quality.
    let mut lame = xing + 8;
    for (bit, size) in [(1, 4), (2, 4), (4, 100), (8, 4)] {
        if flags & bit != 0 {
            lame += size;
        }
    }
    let tag = bytes.get(at + lame..at + lame + 24)?;
    let packed = u32::from_be_bytes([0, tag[21], tag[22], tag[23]]);
    Some(((packed >> 12) as usize, (packed & 0xFFF) as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click on every beat of a 120-bpm bar at 44.1 kHz, encoded by the
    /// export's own encoder: decoded back, it is as long as it was and its
    /// first click is on its first frame — the tag trimmed the priming —
    /// so a loop made of it starts on the beat.
    #[test]
    fn an_mp3_decodes_gapless_with_its_first_beat_on_frame_zero() {
        let dir = std::env::temp_dir().join(format!("phosphor-mp3-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("loop.mp3");
        let rate = 44_100u32;
        let frames = rate as usize * 2;
        let beat = rate as usize / 2;
        let pcm: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let into = i % beat;
                let s = if into < 400 { 0.8 * (into as f32 * 0.3).sin() } else { 0.0 };
                [s, s]
            })
            .collect();
        let mut mp3 = crate::export::mp3::Mp3File::create(&path, rate, 192, "loop").unwrap();
        for block in pcm.chunks(2048) {
            mp3.write(block).unwrap();
        }
        mp3.close().and_then(crate::audio_file::PartFile::commit).unwrap();

        let decoded = load_mp3(&path).unwrap();
        assert_eq!((decoded.channels, decoded.sample_rate), (2, 44_100.0));
        assert_eq!(decoded.frames() as usize, frames, "the tag did not trim it to its length");
        let left: Vec<f32> = decoded.data.iter().step_by(2).copied().collect();
        let first = left.iter().position(|s| s.abs() > 0.05).unwrap();
        assert!(first < 8, "the first beat is {first} frames late");
        let second = left[beat - 200..].iter().position(|s| s.abs() > 0.05).unwrap() + beat - 200;
        assert!(second.abs_diff(beat) < 8, "the second beat is at {second}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_not_an_mp3_says_so() {
        assert!(decode(b"RIFF....WAVEfmt ").is_err());
        assert!(load_mp3(Path::new("/nowhere/at/all.mp3")).unwrap_err().ends_with("not found"));
    }
}
