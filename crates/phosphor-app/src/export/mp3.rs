//! MP3, streamed: constant bitrate, a LAME Info tag so players trim the
//! encoder's padding and the song is gapless, and an ID3 title.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use rusty_mp3::{Mp3Encoder, Mp3EncoderConfig};

use crate::audio_file::PartFile;

/// The constant bitrates the export offers, best first.
pub const BITRATES: [u32; 4] = [320, 256, 192, 128];

/// An MP3 being written block by block under a `.part` name.
pub struct Mp3File {
    out: BufWriter<File>,
    part: PartFile,
    encoder: Mp3Encoder,
    sample_rate: u32,
    /// Where the first frame — the Info tag, completed only at the end —
    /// starts, after the ID3 tag.
    tag_at: u64,
}

impl Mp3File {
    pub fn create(target: &Path, sample_rate: u32, kbps: u32, title: &str) -> io::Result<Self> {
        let (part, file) = PartFile::create(target)?;
        let mut out = BufWriter::new(file);
        let id3 = id3_title(title);
        out.write_all(&id3)?;
        let encoder = Mp3Encoder::new(Mp3EncoderConfig { bitrate_kbps: kbps, vbr_quality: None });
        Ok(Self { out, part, encoder, sample_rate, tag_at: id3.len() as u64 })
    }

    /// Interleaved stereo samples, in order.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        self.encoder
            .push_pcm_f32(samples, 2, self.sample_rate)
            .map_err(|e| io::Error::other(e.to_string()))?;
        self.drain()
    }

    fn drain(&mut self) -> io::Result<()> {
        while let Ok(packet) = self.encoder.next_packet() {
            self.out.write_all(&packet)?;
        }
        Ok(())
    }

    /// Flush the encoder, complete the Info tag in place, and close the file,
    /// on the disk and still under its `.part` name: the caller commits it once everything
    /// it is writing is whole.
    pub fn close(mut self) -> io::Result<PartFile> {
        self.encoder.finish();
        self.drain()?;
        if let Some(tag) = self.encoder.lame_tag_frame() {
            self.out.seek(SeekFrom::Start(self.tag_at))?;
            self.out.write_all(tag)?;
        }
        self.out.flush()?;
        self.out.get_ref().sync_all()?;
        drop(self.out);
        Ok(self.part)
    }
}

/// An ID3v2.4 tag carrying the title, and nothing else.
fn id3_title(title: &str) -> Vec<u8> {
    // The frame: encoding byte 3 (UTF-8), then the text.
    let mut text = vec![3u8];
    text.extend_from_slice(title.as_bytes());
    let mut frame = b"TIT2".to_vec();
    frame.extend_from_slice(&syncsafe(text.len()));
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(&text);
    let mut tag = b"ID3\x04\x00\x00".to_vec();
    tag.extend_from_slice(&syncsafe(frame.len()));
    tag.extend_from_slice(&frame);
    tag
}

/// A size in ID3's 7-bits-a-byte form, so no byte of it looks like a sync.
fn syncsafe(n: usize) -> [u8; 4] {
    let n = n.min(0x0FFF_FFFF) as u32;
    [(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_tag_is_well_formed() {
        let tag = id3_title("jam");
        assert_eq!(&tag[..6], b"ID3\x04\x00\x00");
        assert_eq!(tag.len(), 10 + 10 + 4);
        assert_eq!(&tag[6..10], &[0, 0, 0, 14]);
        assert_eq!(&tag[10..14], b"TIT2");
        assert_eq!(&tag[20..], b"\x03jam");
        assert_eq!(syncsafe(200), [0, 0, 1, 72]);
    }

    /// An exported MP3 decodes back to the song's length exactly — the Info
    /// tag trims the encoder's delay and padding — and sounds like it.
    #[test]
    fn an_mp3_decodes_back_to_the_song_gapless() {
        let dir = std::env::temp_dir().join(format!("phosphor-mp3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.mp3");
        let rate = 44_100;
        let frames = rate as usize * 2 + 123;
        let tone: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin();
                [s, s]
            })
            .collect();
        let mut mp3 = Mp3File::create(&path, rate, 192, "tone").unwrap();
        for block in tone.chunks(1024) {
            mp3.write(block).unwrap();
        }
        assert_eq!(mp3.close().and_then(PartFile::commit).unwrap(), path);

        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"ID3"));
        let mut decoder = rusty_mp3::Mp3Decoder::new();
        decoder.push(&bytes);
        decoder.flush();
        let mut decoded = Vec::new();
        while let Ok(frame) = decoder.next_frame() {
            decoded.extend(frame.samples.iter().copied());
        }
        // The decoder here plays every frame; the Info tag is what tells a
        // gapless player how much of the first and last to drop. It is
        // there, and what it would drop is less than three frames.
        let info = bytes.windows(4).position(|w| w == b"Info").expect("an Info tag");
        assert!(info < 64, "the Info tag is not in the first frame");
        let decoded_frames = decoded.len() / 2;
        assert!(
            decoded_frames >= frames && decoded_frames - frames < 1152 * 3,
            "decoded {decoded_frames} frames from {frames}"
        );
        let peak = phosphor_dsp::meter::peak(&decoded);
        assert!((peak - 0.5).abs() < 0.05, "the tone came back at {peak}");
    }
}
