//! `--info` and `--versions`, on songs saved as a player saves them.

use super::testkit::{open, save, sine_wav, song, synth};
use super::{info, versions, Paint};
use crate::paths::ScratchDir;
use crate::state::InstrumentType;

/// A sampler with two pads on one sound, one of them pointed at a file
/// that has gone: the info lists both, the gone one in red, and counts it.
#[test]
fn the_info_names_every_strip_and_the_missing_sample_in_red() {
    let dir = ScratchDir::new("phosphor-cli-info");
    let kick = dir.join("kick.wav");
    sine_wav(&kick, 0.2, -6.0, 1);
    let mut drums = synth("drums", &[36], 1);
    drums.instrument_type = Some(InstrumentType::Sampler);
    drums.synth_params = crate::preset::defaults(InstrumentType::Sampler);
    let mut sampler = crate::sampler::SamplerState::new();
    let pcm = crate::audio_file::load_sound(&kick).unwrap();
    sampler.pads[0].add_wav(kick.clone(), std::sync::Arc::clone(&pcm), "pad").unwrap();
    sampler.pads[1].add_wav(kick.clone(), pcm, "pad").unwrap();
    drums.sampler = Some(Box::new(sampler));
    let mut tracks = song();
    tracks.insert(0, drums);
    let session = save(&dir, "jam", tracks);
    // The second pad's file is moved away after the save.
    let mut file = crate::session::load(&session).unwrap();
    let pad = &mut file.tracks[0].sampler.as_mut().unwrap().pads[1];
    pad.layers[0].path = "gone/snare.wav".into();
    crate::session::write(&session, &file).unwrap();
    let before = std::fs::read(&session).unwrap();

    let info = info::of(open(&session));
    assert_eq!(info.bars, 2);
    assert_eq!(info.signature, "4/4");
    assert_eq!(info.samples.len(), 2, "{:?}", info.samples);
    assert!(info.samples[0].found && !info.samples[1].found, "{:?}", info.samples);
    assert_eq!(info.missing(), 1);
    let names: Vec<&str> = info.strips.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(&names[..3], ["drums", "lead", "bass"]);
    assert_eq!(names.last(), Some(&"master"));

    let plain = info.lines(Paint::default());
    assert!(plain.iter().any(|l| l == "samples (2, 1 missing)"), "{plain:?}");
    assert!(plain.iter().any(|l| l == "  missing  gone/snare.wav"), "{plain:?}");
    assert!(plain.iter().any(|l| l.starts_with("  lead           Phosphor Synth \u{00b7} INIT SAW \u{00b7} 2 clips \u{00b7} 4 notes \u{00b7} delay")), "{plain:?}");
    assert!(plain.iter().all(|l| l.chars().count() <= 80 || l.contains(std::path::MAIN_SEPARATOR)), "{plain:?}");
    assert!(plain.iter().any(|l| l == "  master         0.0 dB"), "{plain:?}");
    let red = info.lines(Paint { colour: true });
    assert!(red.iter().any(|l| l == "\x1b[31m  missing  gone/snare.wav\x1b[0m"), "{red:?}");
    assert_eq!(info.json()["missing"], 1);
    assert_eq!(std::fs::read(&session).unwrap(), before, "the song's file was written to");
}

/// The kept versions, numbered newest first, and a diff against one.
#[test]
fn the_versions_are_listed_newest_first_and_picked_by_number() {
    let dir = ScratchDir::new("phosphor-cli-versions");
    let session = save(&dir, "jam", song());
    assert!(versions::lines(&session, &versions::of(&session).unwrap(), 0)[0].contains("has no kept versions yet"));
    assert!(versions::of(&dir.join("nothing.phos")).unwrap_err().ends_with("no such file \u{00b7} check the name and the folder"));
    let folder = crate::versions::folder_of(&session);
    std::fs::create_dir_all(&folder).unwrap();
    let mut older = song();
    older[1].volume = 0.5;
    let kept = |day: u32, hour: u32, tracks| {
        let at = crate::wall_clock::at((2026, 12, day), (hour, 5, 0)).unwrap();
        let path = save(&dir, "tmp", tracks);
        std::fs::rename(&path, folder.join(crate::versions::file_name(at, &crate::versions::Reason::Auto))).unwrap();
    };
    kept(30, 9, older);
    kept(31, 22, song());

    let list = versions::of(&session).unwrap();
    let now = crate::wall_clock::at((2026, 12, 31), (23, 0, 0)).unwrap();
    let lines = versions::lines(&session, &list, now);
    assert!(lines[1].starts_with("  1  2026-12-31 22:05  today 22:05 \u{00b7} auto"), "{lines:?}");
    assert!(lines[2].starts_with("  2  2026-12-30 09:05  yesterday 09:05 \u{00b7} auto"), "{lines:?}");
    assert_eq!(versions::json(&list)[1]["number"], 2);

    let second = versions::pick(&session, 2).unwrap();
    let diff = super::diff::between(&open(&second), &open(&session));
    assert_eq!(diff.strips.len(), 1);
    assert_eq!(diff.strips[0].changes[0].text, "volume \u{2212}6.0 \u{2192} \u{2212}3.1 dB");
    let none = versions::pick(&session, 9).unwrap_err();
    assert!(none.starts_with("there is no version 9"), "{none}");
    assert!(versions::pick(&session, 0).is_err());
}
