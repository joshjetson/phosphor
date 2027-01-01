use std::sync::Arc;

use super::*;
use crate::paths::ScratchDir;
use crate::song_tools::testkit::{save, sine_wav, song};

/// EBU Tech 3341's first case read from a file: a stereo 1 kHz sine at
/// −23 dBFS is −23.0 LUFS, its true peak −23 dBTP, its range nothing. The
/// same tone in one channel is 3 LU quieter — one speaker, not two.
#[test]
fn a_minus_23_sine_reads_minus_23_lufs_from_a_file() {
    let dir = ScratchDir::new("phosphor-cli-loudness-sine");
    let stereo = dir.join("tone.wav");
    sine_wav(&stereo, 20.0, -23.0, 2);
    let reading = of_file(&stereo).unwrap();
    let lufs = reading.integrated_lufs.unwrap();
    assert!((lufs + 23.0).abs() < 0.05, "read {lufs:.2}");
    assert!((reading.true_peak_dbtp.unwrap() + 23.0).abs() < 0.1);
    assert!(reading.loudness_range_lu.unwrap() < 0.5);
    assert!((reading.seconds - 20.0).abs() < 1e-3 && reading.rate == 48_000);
    assert!(lines(&reading).iter().any(|l| l == "  integrated      \u{2212}23.0 LUFS"), "{:?}", lines(&reading));

    let mono = dir.join("mono.wav");
    sine_wav(&mono, 20.0, -23.0, 1);
    let one = of_file(&mono).unwrap().integrated_lufs.unwrap();
    assert!((one - (lufs - 3.01)).abs() < 0.05, "mono read {one:.2}");
}

/// The song is measured as `--export` renders it: the reading of the
/// render is the reading of the exported file.
#[test]
fn a_song_reads_as_its_export_does() {
    let dir = ScratchDir::new("phosphor-cli-loudness-song");
    let session = save(&dir, "jam", song());
    let progress = Arc::new(Progress::default());
    let rendered = of_song(&session, &progress, |_| {}, None).unwrap();
    let out = dir.join("jam.wav");
    let request = headless::Request { session: &session, out: &out, brace: false, rate: None };
    assert!(headless::export(&request, &progress, |_| {}, None).is_ok());
    let exported = of_file(&out).unwrap();
    let near = |a: Option<f64>, b: Option<f64>| (a.unwrap() - b.unwrap()).abs() < 0.01;
    assert!(near(rendered.integrated_lufs, exported.integrated_lufs), "{rendered:?} vs {exported:?}");
    assert!(near(rendered.true_peak_dbtp, exported.true_peak_dbtp));
    assert!((rendered.seconds - exported.seconds).abs() < 1e-6);
    assert_eq!(rendered.source, session.display().to_string());

    // Ctrl+C stops the render.
    let stopped = Arc::new(Progress::default());
    stopped.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(of_song(&session, &stopped, |_| {}, None), Err(Stopped::Cancelled)));
}

fn reading(lufs: Option<f64>, peak: f64) -> Reading {
    Reading {
        source: "a.phos".into(),
        seconds: 180.0,
        rate: 48_000,
        integrated_lufs: lufs,
        short_term_max_lufs: lufs.map(|l| l + 3.0),
        loudness_range_lu: Some(6.0),
        true_peak_dbtp: Some(peak),
        sample_peak_dbfs: Some(peak - 0.2),
    }
}

/// Each service's rule: louder is turned down; quieter is turned up only as
/// far as the peaks leave room under −1 dBTP on Spotify and Apple Music,
/// and never on YouTube, Tidal and Amazon. Within half a dB is on target.
#[test]
fn the_verdicts_follow_each_services_rule() {
    let loud = verdicts(&reading(Some(-9.0), -0.2));
    assert_eq!(loud[0].words, "turned down 5.0 dB");
    assert_eq!(loud[1].words, "turned down 7.0 dB");
    assert!((loud[0].change_db + 5.0).abs() < 1e-9);

    let quiet = verdicts(&reading(Some(-20.0), -3.0));
    assert_eq!(quiet[0].words, "turned up only 2.0 dB (peaks) \u{00b7} 4.0 dB under");
    assert_eq!(quiet[2].words, "plays as it is, 6.0 dB under the target");
    let roomy = verdicts(&reading(Some(-18.0), -9.0));
    assert_eq!(roomy[1].words, "turned up 2.0 dB");
    assert_eq!(verdicts(&reading(Some(-14.2), -2.0))[0].words, "on target \u{00b7} plays as it is");
    assert_eq!(club(&reading(Some(-7.0), -1.0)).unwrap(), "in range for a loud club master");

    // The listing fits 80 columns and warns of a peak over the ceiling.
    let shown = lines(&reading(Some(-9.0), -0.2));
    assert!(shown.iter().all(|l| l.chars().count() <= 80), "{shown:?}");
    assert!(shown.iter().any(|l| l.contains("is over \u{2212}1")), "{shown:?}");
    let printed = json(&reading(Some(-9.0), -0.2));
    assert_eq!(printed["targets"][0]["service"], "Spotify");
    assert_eq!(printed["over_ceiling"], true);

    // Silence says so, with no verdicts.
    let silent = reading(None, f64::NEG_INFINITY);
    assert!(verdicts(&silent).is_empty());
    assert!(lines(&silent)[1].contains("too quiet or too short to measure"));
    assert_eq!(json(&silent)["integrated_lufs"], serde_json::Value::Null);
}

/// A file that is not there, or not a sound, is a sentence.
#[test]
fn a_missing_or_damaged_file_is_a_sentence() {
    let dir = ScratchDir::new("phosphor-cli-loudness-bad");
    assert!(of_file(&dir.join("gone.wav")).is_err());
    let junk = dir.join("junk.wav");
    std::fs::write(&junk, b"not a wav at all").unwrap();
    assert!(of_file(&junk).unwrap_err().contains("junk.wav"));
    // A surround file is refused, not measured on its front pair.
    let surround = dir.join("surround.wav");
    sine_wav(&surround, 1.0, -20.0, 6);
    let refused = of_file(&surround).unwrap_err();
    assert!(refused.ends_with("has 6 channels \u{00b7} --loudness measures mono and stereo files; measure a stereo mix of it"), "{refused}");
    assert!(is_audio_file(Path::new("a.WAV")) && is_audio_file(Path::new("b.mp3")) && !is_audio_file(Path::new("c.phos")));
}
