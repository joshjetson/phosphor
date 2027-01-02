//! A sung take to put in a song: the synthetic singer over eight bars of a
//! C minor progression at 120 bpm — Cm Ab Eb Bb Fm7 Ab Eb/G Bb, a bar each
//! — sung the way people sing, each note a little off, scooped, glided,
//! a vibrato on the long ones. Not a test: a way to make a take to tune,
//! written where `TUNE_TAKE` says, as a 16-bit WAV at 44.1 kHz.
//!
//!     TUNE_TAKE=/path/vocal.wav cargo test -p phosphor-dsp --lib fx::tune::tests::take_tests -- --ignored

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// The take's rate: the song's.
const RATE: f64 = 44_100.0;

/// One sung note: beat, beats, MIDI note, cents off, scoop, vibrato,
/// vowel, glide.
type Spec = (f64, f64, f64, f64, f64, f64, usize, f64);

const LINE: [Spec; 24] = [
    (0.0, 1.0, 67.0, 18.0, 60.0, 0.0, 0, 0.0),
    (1.0, 1.0, 63.0, -28.0, 0.0, 0.0, 3, 0.06),
    (2.0, 2.0, 60.0, 22.0, 80.0, 50.0, 0, 0.0),
    (4.0, 1.0, 63.0, -20.0, 0.0, 0.0, 1, 0.0),
    (5.0, 1.0, 65.0, 30.0, 0.0, 0.0, 4, 0.08),
    (6.0, 2.0, 68.0, -35.0, 100.0, 60.0, 0, 0.0),
    (8.0, 1.5, 67.0, 15.0, 0.0, 0.0, 2, 0.0),
    (9.5, 0.5, 65.0, -25.0, 0.0, 0.0, 3, 0.05),
    (10.0, 2.0, 63.0, 25.0, 60.0, 55.0, 0, 0.0),
    (12.0, 1.0, 65.0, -30.0, 0.0, 0.0, 1, 0.0),
    (13.0, 1.0, 62.0, 20.0, 0.0, 0.0, 4, 0.1),
    (14.0, 2.0, 58.0, -15.0, 120.0, 65.0, 0, 0.0),
    (16.0, 1.0, 68.0, 28.0, 0.0, 0.0, 0, 0.0),
    (17.0, 1.0, 67.0, -22.0, 0.0, 0.0, 3, 0.07),
    (18.0, 2.0, 65.0, 35.0, 80.0, 50.0, 2, 0.0),
    (20.0, 2.0, 63.0, -18.0, 0.0, 45.0, 0, 0.0),
    (22.0, 2.0, 60.0, 25.0, 60.0, 60.0, 4, 0.0),
    (24.0, 1.0, 67.0, -30.0, 0.0, 0.0, 1, 0.0),
    (25.0, 1.0, 70.0, 20.0, 0.0, 0.0, 0, 0.09),
    (26.0, 2.0, 67.0, -25.0, 90.0, 55.0, 0, 0.0),
    (28.0, 1.0, 65.0, 30.0, 0.0, 0.0, 3, 0.0),
    (29.0, 1.0, 62.0, -20.0, 0.0, 0.0, 4, 0.06),
    (30.0, 1.5, 58.0, 15.0, 70.0, 60.0, 0, 0.0),
    (31.5, 0.5, 60.0, -10.0, 0.0, 0.0, 2, 0.05),
];

#[test]
#[ignore = "writes a take for a song: TUNE_TAKE names the file"]
fn take() {
    let Ok(path) = std::env::var("TUNE_TAKE") else { return };
    let beat = 0.5;
    let notes: Vec<Note> = LINE
        .iter()
        .map(|&(at, beats, midi, off, scoop, vibrato, vowel, glide)| Note {
            // A breath before each bar's first note, and a fricative on some.
            start: at * beat,
            dur: beats * beat - 0.04,
            midi,
            off,
            scoop,
            vibrato,
            vowel,
            fricative: if (at as usize).is_multiple_of(4) { 0.05 } else { 0.0 },
            glide,
        })
        .collect();
    let sung = sing(&notes, Voice { formants: 1.15, breath: 0.08, ..CLEAN }, RATE, 17);
    let mut bytes = Vec::with_capacity(44 + sung.x.len() * 2);
    let data = (sung.x.len() * 2) as u32;
    for (word, value) in [("RIFF", 36 + data), ("WAVE", 0), ("fmt ", 16)] {
        bytes.extend_from_slice(word.as_bytes());
        if word != "WAVE" {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&(RATE as u32).to_le_bytes());
    bytes.extend_from_slice(&((RATE as u32) * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for v in &sung.x {
        bytes.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    std::fs::write(&path, bytes).expect("the take is written");
}
