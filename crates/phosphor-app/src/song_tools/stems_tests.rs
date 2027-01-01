//! `phosphor --stems`: the panel's stems from the command line, and the
//! refusals every song tool shares.
//!
//! What "adds up" means with sends: each track's stem is its strip after
//! its inserts, fader and pan, dry of its sends; each return's stem is the
//! return fed by every send into it. So the stems laid side by side at
//! unity sum to the mix before the master's own chain — which, on a song
//! with nothing on the master and under its limiter, is `Master.wav`.

use std::path::Path;
use std::sync::Arc;

use super::testkit::{save, song};
use crate::export::headless::{self, Request, Stopped, StemsRequest};
use crate::export::Format;
use crate::paths::ScratchDir;
use crate::render::Progress;

/// A WAV's samples, float or whole numbers, as floats.
fn read(path: &Path) -> Vec<f32> {
    let reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    match spec.sample_format {
        hound::SampleFormat::Float => reader.into_samples::<f32>().map(Result::unwrap).collect(),
        hound::SampleFormat::Int => {
            let full = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.into_samples::<i32>().map(|s| s.unwrap() as f32 / full).collect()
        }
    }
}

/// Float stems of `session` into `out`, and what was said.
fn stems(session: &Path, out: &Path, cancelled: bool) -> (Result<(), Stopped>, Vec<String>) {
    let mut said = Vec::new();
    let progress = Arc::new(Progress::default());
    progress.cancel.store(cancelled, std::sync::atomic::Ordering::Relaxed);
    let request = StemsRequest { session, out, format: Some(Format::WavFloat), rate: None };
    let outcome = headless::stems(&request, &progress, |line| said.push(line.to_string()), None);
    (outcome, said)
}

/// The stems land in a new `jam stems` folder in `--out`, one per strip
/// heard, all as long as the mix; laid side by side they are the mix —
/// and the mix is the file `--export` writes. A second run never touches
/// the first folder, and the song's file is never written to.
#[test]
fn the_command_line_stems_add_up_to_the_export() {
    let dir = ScratchDir::new("phosphor-cli-stems");
    let session = save(&dir, "jam", song());
    let before = (std::fs::read(&session).unwrap(), std::fs::metadata(&session).unwrap().modified().unwrap());
    let out = dir.join("out");

    let (outcome, said) = stems(&session, &out, false);
    assert!(outcome.is_ok(), "{said:?}");
    let folder = out.join("jam stems");
    assert_eq!(said.first().map(String::as_str), Some("exporting stems \u{00b7} rendering at 48 kHz"));
    assert!(said.iter().any(|l| *l == folder.display().to_string()), "the folder is not said: {said:?}");
    let mut names: Vec<String> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names.len(), 4, "{names:?}");
    assert_eq!(&names[..2], ["01 lead.wav", "02 bass.wav"]);
    assert!(names[2].starts_with("A ") && names[3] == "Master.wav", "{names:?}");

    let master = read(&folder.join("Master.wav"));
    let mut sum = vec![0.0f32; master.len()];
    for name in &names[..3] {
        let stem = read(&folder.join(name));
        assert_eq!(stem.len(), master.len(), "{name} is not as long as the mix");
        for (total, s) in sum.iter_mut().zip(stem) {
            *total += s;
        }
    }
    let worst = sum.iter().zip(&master).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "the stems do not add up to the mix: off by {worst}");

    // The mix is the export's file, frame for frame (the export is 24-bit).
    let mix = dir.join("mix.wav");
    let request = Request { session: &session, out: &mix, brace: false, rate: None };
    assert!(headless::export(&request, &Arc::new(Progress::default()), |_| {}, None).is_ok());
    let exported = read(&mix);
    assert_eq!(exported.len(), master.len(), "the stems' mix is not as long as the export");
    let worst = exported.iter().zip(&master).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "the stems' mix is not the export: off by {worst}");

    // Again: a folder of its own, the first left as it was.
    let (again, _) = stems(&session, &out, false);
    assert!(again.is_ok() && out.join("jam stems 2").is_dir());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    let after = (std::fs::read(&session).unwrap(), std::fs::metadata(&session).unwrap().modified().unwrap());
    assert!(before == after, "the song's file was written to");
}

/// A group is one stem, its tracks inside it — read back from the file,
/// where the song keeps its groups apart from its tracks.
#[test]
fn a_group_is_one_stem() {
    use phosphor_core::project::TrackKind;
    let dir = ScratchDir::new("phosphor-cli-stems-group");
    let mut tracks = song();
    let mut group = crate::state::TrackState::new("keys", 0, false, TrackKind::Group, Vec::new());
    group.mixer_id = Some(9);
    for (id, track) in tracks.iter_mut().take(2).enumerate() {
        track.mixer_id = Some(id);
        track.group = Some(9);
    }
    tracks.insert(0, group);
    let session = save(&dir, "jam", tracks);
    assert_eq!(crate::session::load(&session).unwrap().groups.len(), 1, "the group was not saved");
    let (outcome, said) = stems(&session, &dir, false);
    assert!(outcome.is_ok(), "{said:?}");
    let mut names: Vec<String> = std::fs::read_dir(dir.join("jam stems")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names[0], "01 keys.wav", "{names:?}");
    assert_eq!(names.len(), 3, "the group's tracks got stems of their own: {names:?}");
}

/// A solo says who gets stems; Ctrl+C leaves no folder and no `.part`.
#[test]
fn a_solo_is_said_and_a_cancel_leaves_nothing() {
    let dir = ScratchDir::new("phosphor-cli-stems-cancel");
    let mut tracks = song();
    tracks[1].soloed = true;
    let session = save(&dir, "jam", tracks);
    let (outcome, said) = stems(&session, &dir, true);
    assert!(matches!(outcome, Err(Stopped::Cancelled)), "{said:?}");
    assert!(said.iter().any(|l| l == "1 soloed \u{00b7} only they get stems"), "{said:?}");
    let folder = dir.join("jam stems");
    assert!(!folder.exists() && !crate::audio_file::part_path(&folder).exists(), "a cancel left files");
}

/// A song that is not there, one that is not a song, and a rate no render
/// takes: each a sentence saying what to do, never a panic.
#[test]
fn a_missing_or_damaged_song_is_refused_in_words() {
    let dir = ScratchDir::new("phosphor-cli-refusals");
    let refused = |outcome: Result<(), Stopped>| match outcome {
        Err(Stopped::Refused(message)) => message,
        other => panic!("not refused: {other:?}"),
    };
    let missing = refused(stems(&dir.join("nothing.phos"), &dir, false).0);
    assert!(missing.ends_with("no such file \u{00b7} check the name and the folder"), "{missing}");

    let damaged = dir.join("damaged.phos");
    std::fs::write(&damaged, b"{ \"version\": 2, \"trans").unwrap();
    let message = refused(stems(&damaged, &dir, false).0);
    assert!(message.contains("will not read as a Phosphor song") && message.contains("--versions"), "{message}");
    assert!(headless::open(&damaged, false, |_| {}).is_err());
    assert_eq!(std::fs::read(&damaged).unwrap(), b"{ \"version\": 2, \"trans", "the damaged file was touched");

    let session = save(&dir, "jam", song());
    let request = StemsRequest { session: &session, out: &dir, format: None, rate: Some(7) };
    let message = refused(headless::stems(&request, &Arc::new(Progress::default()), |_| {}, None));
    assert!(message.starts_with("--sample-rate 7 is not a rate to render at"), "{message}");
}
