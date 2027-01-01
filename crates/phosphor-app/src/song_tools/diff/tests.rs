use std::path::Path;

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};

use super::*;
use crate::envelope::{Lane, Param, Point};
use crate::lfo::Target;
use crate::paths::ScratchDir;
use crate::song_tools::testkit::{open, save, song, synth, BAR};
use crate::state::{Clip, FxInstance, FxType, InstrumentType};

/// The diff of `before` and `after`, saved and read back as the command
/// line reads them.
fn diff(dir: &Path, before: Vec<TrackState>, after: Vec<TrackState>) -> Diff {
    let (a, b) = (save(dir, "before", before), save(dir, "after", after));
    between(&open(&a), &open(&b))
}

/// Every change line of the strip called `name`.
fn of(diff: &Diff, name: &str) -> Vec<String> {
    diff.strips.iter().find(|s| s.name == name).map(|s| s.changes.iter().map(|c| c.text.clone()).collect()).unwrap_or_default()
}

#[test]
fn the_same_song_twice_has_no_differences() {
    let dir = ScratchDir::new("phosphor-diff-same");
    let same = diff(&dir, song(), song());
    assert!(same.song.is_empty() && same.strips.is_empty(), "{same:?}");
    assert_eq!(same.summary(), "no differences \u{00b7} the two songs play the same");
    assert_eq!(same.lines().last().unwrap(), &same.summary());
}

/// A recording read twice is two buffers of the same sound: the same
/// clip, not an edited one — and a take of another file is an edit.
#[test]
fn an_audio_clip_read_twice_is_the_same_clip() {
    let dir = ScratchDir::new("phosphor-diff-audio");
    let wav = dir.join("take.wav");
    crate::song_tools::testkit::sine_wav(&wav, 1.0, -12.0, 2);
    let recording = |path: &Path| {
        let pcm = crate::audio_file::load_sound(path).unwrap();
        let take = crate::state::AudioTake { path: path.to_path_buf(), pcm: Some(pcm), skip: 0 };
        let mut track = TrackState::new("vox", 0, false, phosphor_core::project::TrackKind::Audio, Vec::new());
        track.clips = vec![Clip::of_audio(0, BAR, crate::state::AudioClip::of_take(take))];
        let mut tracks = song();
        tracks.insert(0, track);
        tracks
    };
    let same = diff(&dir, recording(&wav), recording(&wav));
    assert!(same.strips.is_empty(), "{same:?}");
    // The same sound under another name: a recording moved into the song's
    // folder, not an edit.
    let moved = dir.join("moved.wav");
    std::fs::copy(&wav, &moved).unwrap();
    let d = diff(&dir, recording(&wav), recording(&moved));
    assert_eq!(of(&d, "vox"), ["clip at bar 1: file moved (same audio)"]);
    let other = dir.join("other.wav");
    crate::song_tools::testkit::sine_wav(&other, 1.0, -6.0, 2);
    let edited = diff(&dir, recording(&wav), recording(&other));
    assert_eq!(of(&edited, "vox"), ["clip at bar 1: audio edited"]);
}

/// A track dragged from the bottom to the top is the one that moved —
/// not every track it passed — and a track added above moves none.
#[test]
fn a_track_that_changed_places_is_said_once() {
    let dir = ScratchDir::new("phosphor-diff-order");
    let mut before = song();
    before.insert(2, synth("keys", &[60], 1));
    let mut after = before.clone();
    let keys = after.remove(2);
    after.insert(0, keys);
    let d = diff(&dir, before.clone(), after);
    assert_eq!(d.strips.len(), 1, "{d:?}");
    assert_eq!(of(&d, "keys"), ["moved from 3rd to 1st"]);
    let mut added = before.clone();
    added.insert(0, synth("pad", &[48], 1));
    let d = diff(&dir, before, added);
    assert!(d.strips.iter().all(|s| s.changes.iter().all(|c| c.area != "order")), "{d:?}");
}

/// `--diff` exits as diff(1) does: 0 the same, 1 different.
#[test]
fn the_exit_code_says_whether_they_differ() {
    let dir = ScratchDir::new("phosphor-diff-exit");
    assert_eq!(diff(&dir, song(), song()).exit_code(), 0);
    let mut louder = song();
    louder[0].volume = 1.0;
    assert_eq!(diff(&dir, song(), louder).exit_code(), 1);
    assert_eq!(TROUBLE, 2);
}

/// A track added, one removed, one renamed, one given another
/// instrument; each said once, in the later song's order.
#[test]
fn tracks_added_removed_renamed_and_reinstrumented() {
    let dir = ScratchDir::new("phosphor-diff-tracks");
    let mut before = song();
    before.insert(2, synth("keys", &[60], 1));
    let mut after = song();
    after[0].name = "hook".into();
    after.remove(1);
    let mut keys = synth("keys", &[60], 1);
    keys.instrument_type = Some(InstrumentType::Juno60);
    keys.synth_params = crate::preset::defaults(InstrumentType::Juno60);
    after.insert(1, keys);
    let mut pad = synth("pad", &[36], 1);
    pad.instrument_type = Some(InstrumentType::DrumRack);
    pad.synth_params = crate::preset::defaults(InstrumentType::DrumRack);
    after.insert(2, pad);
    let d = diff(&dir, before, after);

    let hook = d.strips.iter().find(|s| s.name == "hook").expect("the rename");
    assert_eq!(hook.renamed_from.as_deref(), Some("lead"));
    assert!(hook.changes.is_empty(), "{hook:?}");
    assert_eq!(of(&d, "keys"), ["instrument Phosphor Synth \u{2192} Juno-60"]);
    let pad = d.strips.iter().find(|s| s.name == "pad").unwrap();
    assert_eq!(pad.status, Status::Added);
    assert!(pad.changes[0].text.starts_with("+ Drum Rack \u{00b7} 1 clip"), "{pad:?}");
    let bass = d.strips.iter().find(|s| s.name == "bass").unwrap();
    assert_eq!(bass.status, Status::Removed);
    assert!(bass.changes[0].text.starts_with("\u{2212} Phosphor Synth \u{00b7} 2 clips \u{00b7} 2 notes"), "{bass:?}");
    assert_eq!(d.summary(), "2 strips changed \u{00b7} 1 added \u{00b7} 1 removed");
    let lines = d.lines();
    assert!(lines.contains(&"hook (was lead)".to_string()) && lines.contains(&"pad (added)".to_string()), "{lines:?}");
    assert!(lines.iter().all(|l| l.chars().count() <= 80 || l.contains(std::path::MAIN_SEPARATOR)), "{lines:?}");
}

/// Effects added, removed, moved, bypassed and turned, in their units.
#[test]
fn effects_added_removed_bypassed_and_turned() {
    let dir = ScratchDir::new("phosphor-diff-fx");
    let compressor = || FxInstance::new(FxType::Compressor, crate::fx::default_params(FxType::Compressor));
    let mut before = song();
    before[1].fx_chain = vec![compressor(), FxInstance::new(FxType::Saturator, crate::fx::default_params(FxType::Saturator))];
    let mut after = song();
    after[0].fx_chain = vec![FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb))];
    let mut turned = compressor();
    turned.params[0] -= 6.0;
    turned.bypass = true;
    after[1].fx_chain = vec![FxInstance::new(FxType::Saturator, crate::fx::default_params(FxType::Saturator)), turned];
    let d = diff(&dir, before, after);

    let lead = of(&d, "lead");
    assert_eq!(lead, ["+ reverb (slot 1)", "\u{2212} delay"]);
    let bass = of(&d, "bass");
    assert_eq!(&bass[..2], ["comp moved to slot 2", "comp bypassed"]);
    let info = crate::fx::param_info(FxType::Compressor, 0).unwrap();
    let wanted = format!("{} \u{2192}", chain::number(info.default));
    assert!(bass.iter().any(|l| l.contains(&wanted) && l.contains(info.unit)), "{bass:?} lacks {wanted}");
}

/// Clips moved, added and removed, and notes added to one that stayed.
#[test]
fn clips_moved_added_removed_and_edited() {
    let dir = ScratchDir::new("phosphor-diff-clips");
    let before = song();
    let mut after = song();
    // The lead's second bar moves to bar 4; the bass's first gets a note
    // and its second goes; a new clip lands on bar 6.
    after[0].clips[1].start_tick = 3 * BAR;
    after[1].clips[0].notes.push(NoteSnapshot::new(43, 80, 960, 480));
    after[1].clips.remove(1);
    after[1].clips.push(Clip::of_notes(5 * BAR, BAR, vec![NoteSnapshot::new(40, 80, 0, 480)]));
    let d = diff(&dir, before, after);
    assert_eq!(of(&d, "lead"), ["clip moved bar 2 \u{2192} bar 4 (2 notes)"]);
    let bass = of(&d, "bass");
    assert!(bass.contains(&"clip at bar 1: 1 \u{2192} 2 notes".to_string()), "{bass:?}");
    assert!(bass.contains(&"\u{2212} clip at bar 2 (1 note)".to_string()), "{bass:?}");
    assert!(bass.contains(&"+ clip at bar 6 (1 note)".to_string()), "{bass:?}");
    assert!(d.song.iter().any(|c| c.text == "length 2 \u{2192} 6 bars"), "{:?}", d.song);
}

/// The fader, pan, mute, a send and an automation lane.
#[test]
fn the_mixer_sends_and_automation() {
    let dir = ScratchDir::new("phosphor-diff-mixer");
    let before = song();
    let mut after = song();
    after[1].volume = 1.0;
    after[1].pan = 0.25;
    after[1].muted = true;
    after[0].sends[0] = 0.0;
    let mut lane = Lane::on(&after[0], Param::Control(Target::Pan));
    lane.points = vec![Point::new(0, 0.2), Point::new(BAR, 0.8)];
    after[0].automation.add(lane);
    let d = diff(&dir, before, after);
    let bass = of(&d, "bass");
    assert_eq!(bass, ["volume \u{2212}3.1 \u{2192} 0.0 dB", "pan C \u{2192} R25", "mute off \u{2192} on"]);
    let lead = of(&d, "lead");
    assert_eq!(lead, ["send A \u{2212}8.0 \u{2192} \u{2212}inf dB", "+ automation on pan (2 points)"]);
    let json = d.json();
    assert_eq!(json["strips"][0]["changes"][0]["area"], "send");
    assert_eq!(json["summary"], "2 strips changed");
}

/// The song's own settings: tempo, signature, key.
#[test]
fn the_tempo_signature_and_key() {
    let dir = ScratchDir::new("phosphor-diff-song");
    let a = save(&dir, "before", song());
    let b = save(&dir, "after", song());
    let mut file = crate::session::load(&b).unwrap();
    let map = TempoMap::new(
        vec![TempoPoint { tick: 0, centibpm: 12_400, ramp: false }],
        vec![MeterPoint { tick: 0, sig: Signature::new(3, 4).unwrap() }],
    );
    file.transport.tempo_bpm = 124.0;
    file.transport.tempo_map = crate::session::SessionTempoMap::from_map(&map);
    file.key = Some(crate::chords::SessionKey { tonic: 9, scale: "minor".into() });
    crate::session::write(&b, &file).unwrap();
    let d = between(&open(&a), &open(&b));
    let song: Vec<&str> = d.song.iter().map(|c| c.text.as_str()).collect();
    assert!(song.contains(&"tempo 120 \u{2192} 124 bpm"), "{song:?}");
    assert!(song.contains(&"time signature 4/4 \u{2192} 3/4"), "{song:?}");
    assert!(song.iter().any(|l| l.starts_with("key none \u{2192} A")), "{song:?}");
    assert!(d.lines().iter().any(|l| l == "song"));
}
