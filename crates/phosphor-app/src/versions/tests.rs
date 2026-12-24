use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

use super::writer::{keep, Body, Done, Job};
use super::*;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-versions-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn moment(day: u32, hour: u32) -> Local {
    wall_clock::at((2026, 12, day), (hour, 0, 0)).unwrap()
}

fn version(at: Local) -> Version {
    Version { path: PathBuf::from(file_name(at, &Reason::Auto)), at, reason: "auto".into(), bytes: 1 }
}

/// A song with one audio track whose clip's takes are `paths`.
fn song_naming(paths: &[&str]) -> String {
    // Through the JSON writer, so a Windows path's backslashes are escaped.
    let takes: Vec<String> = paths.iter().map(|p| serde_json::json!({ "path": p }).to_string()).collect();
    format!(
        r#"{{"version":2,"transport":{{"tempo_bpm":120.0,"loop_enabled":false,"loop_start_bar":1,"loop_end_bar":3,"metronome":false}},
        "tracks":[{{"name":"Voice","instrument_type":"audio","synth_params":[],"muted":false,"soloed":false,"armed":false,
        "volume":0.75,"color_index":0,"clips":[{{"start_tick":0,"length_ticks":3840,"notes":[],"audio":{{"takes":[{}]}}}}]}}]}}"#,
        takes.join(",")
    )
}

fn wav(path: &Path) -> Arc<SamplePcm> {
    let pcm = Arc::new(SamplePcm { data: vec![0.25; 64], channels: 1, sample_rate: 48_000.0 });
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::sampler::sidecar::write_wav(path, &pcm, crate::audio_file::Depth::Float32).unwrap();
    pcm
}

#[test]
fn a_name_says_when_and_why_and_reads_back() {
    let at = wall_clock::at((2026, 12, 16), (14, 32, 5)).unwrap();
    let name = file_name(at, &Reason::Plugin("Diva: u-he/".into()));
    assert_eq!(name, "2026-12-16 14.32.05 before Diva- u-he-.phos", "a colon or a slash reached the name");
    assert_eq!(parse_name(&name), Some((at, "before Diva- u-he-".into())));
    assert_eq!(parse_name(&file_name(at, &Reason::BeforeRestore)), Some((at, "before restore".into())));
    assert_eq!(parse_name("neon.phos"), None, "a song passed for a version");
    assert_eq!(when(at, at + 60), "14:32");
    assert_eq!(when(at, at + DAY), "yesterday 14:32");
    assert_eq!(when(at, at + 3 * DAY), "Dec 16 14:32");
    assert_eq!(row(&Version { path: name.into(), at, reason: "saved".into(), bytes: 0 }, at), "today 14:32 \u{00b7} saved");
}

#[test]
fn a_version_knows_whose_it_is_and_reads_its_audio_from_beside_the_song() {
    let song = Path::new("/songs/neon.phos");
    let folder = folder_of(song);
    assert_eq!(folder, PathBuf::from("/songs/neon.versions"));
    let inside = folder.join("2026-12-16 14.32.05 auto.phos");
    assert_eq!(home_of(&inside), Some(Home::Song(song.to_path_buf())));
    assert_eq!(home_of(song), None, "a song passed for a version");
    let untitled = Path::new("/home/me/.phosphor/autosave/untitled-2026-12-16-1432/2026-12-16 14.32.05 auto.phos");
    assert_eq!(home_of(untitled), Some(Home::Untitled(untitled.parent().unwrap().to_path_buf())));
    assert_eq!(crate::session_load::session_dir(&inside), PathBuf::from("/songs"));
    assert_eq!(crate::session_load::session_dir(song), PathBuf::from("/songs"), "a song's own folder moved");
}

/// The newest twenty, and the last of each day for two weeks: nothing
/// else, and never one of those.
#[test]
fn the_prune_keeps_the_newest_twenty_and_the_last_of_each_day() {
    let now = moment(30, 20);
    // Thirty on the last day, one an hour back from 20:00 — then three a
    // day for the twenty days before.
    let mut all: Vec<Version> = (0..30).map(|i| version(now - i * 3600 / 2)).collect();
    for day in 1..=20 {
        for hour in [9, 13, 18] {
            all.push(version(moment(30 - day, hour)));
        }
    }
    all.sort_by_key(|v| std::cmp::Reverse(v.at));
    let gone = prune(&all, now);
    let kept: Vec<&Version> = all.iter().filter(|v| !gone.contains(&v.path)).collect();
    assert!(all[..NEWEST].iter().all(|v| !gone.contains(&v.path)), "one of the newest twenty went");
    for day in 1..DAYS {
        let last = moment(30 - day as u32, 18);
        assert!(kept.iter().any(|v| v.at == last), "day -{day}'s last version went");
        assert!(!kept.iter().any(|v| v.at == moment(30 - day as u32, 9)), "day -{day} kept more than its last");
    }
    assert!(!kept.iter().any(|v| v.at < moment(30 - DAYS as u32 + 1, 0)), "a version older than two weeks stayed");
    assert_eq!(kept.len(), NEWEST + (DAYS as usize - 1));
    assert!(prune(&all[..5], now).is_empty(), "five versions were pruned");
}

/// A version is written whole beside the song and never touches the song's
/// own file; the same song twice is one version, not two.
#[test]
fn writing_a_version_never_touches_the_song_and_keeps_one_of_the_same() {
    let dir = scratch("write");
    let song = dir.join("neon.phos");
    std::fs::write(&song, song_naming(&[])).unwrap();
    let before = std::fs::read(&song).unwrap();
    let job = |at: Local| Job {
        folder: folder_of(&song),
        at,
        reason: Reason::Auto,
        body: Body::Song(Box::new(serde_json::from_str(&song_naming(&["neon.samples/audio-1.wav"])).unwrap())),
        spare: None,
    };
    let at = moment(16, 14);
    let Done::Kept(first) = keep(job(at)) else { panic!("not kept") };
    assert_eq!(first, folder_of(&song).join("2026-12-16 14.00.00 auto.phos"));
    assert!(crate::session::load(&first).is_ok(), "the version does not open");
    assert_eq!(keep(job(at + 300)), Done::Same(first.clone()), "the same song was kept twice");
    assert_eq!(std::fs::read(&song).unwrap(), before, "keeping a version changed the song");
    let leftover = std::fs::read_dir(folder_of(&song))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".part"));
    assert!(!leftover, "a .part was left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The trap: a take the song no longer names, but a kept version does,
/// survives the save's sweep — sidecar and frozen audio both. One no
/// version names goes, as it always did.
#[test]
fn the_save_sweep_keeps_every_file_a_version_names() {
    let dir = scratch("sweep");
    let song = dir.join("neon.phos");
    let samples = dir.join("neon.samples");
    wav(&samples.join("audio-1.wav"));
    wav(&samples.join("audio-2.wav"));
    wav(&samples.join("freeze").join("Bass.wav"));
    wav(&samples.join("freeze").join("Keys.wav"));
    let folder = folder_of(&song);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(file_name(moment(16, 14), &Reason::Auto)),
        song_naming(&["neon.samples/audio-1.wav", "neon.samples/freeze/Bass.wav"]),
    )
    .unwrap();

    let swept = crate::sampler::sidecar::prune_takes(&song, [], std::iter::empty());
    assert_eq!(swept, 1);
    assert!(samples.join("audio-1.wav").exists(), "the sweep took a take a version names");
    assert!(!samples.join("audio-2.wav").exists(), "a take nothing names stayed");

    let swept = crate::freeze::write_and_sweep(&song, std::iter::empty()).unwrap();
    assert_eq!(swept, 1);
    assert!(samples.join("freeze/Bass.wav").exists(), "the sweep took frozen audio a version names");
    assert!(!samples.join("freeze/Keys.wav").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A version opens from its own folder with its audio: its paths are the
/// song's, read from the song's folder.
#[test]
fn a_version_opens_from_its_own_folder_with_its_audio() {
    let dir = scratch("opens");
    let song = dir.join("neon.phos");
    wav(&dir.join("neon.samples/audio-1.wav"));
    let at = folder_of(&song).join(file_name(moment(16, 14), &Reason::Auto));
    crate::session::write_bytes(&at, song_naming(&["neon.samples/audio-1.wav"]).as_bytes()).unwrap();
    let file = crate::session::load(&at).unwrap();
    let restored = crate::session_load::restore(&file, &crate::session_load::session_dir(&at));
    assert_eq!(restored.missing_samples, 0, "the version's audio was not found from its folder");
    let take = &restored.tracks[0].clips[0].audio.as_ref().unwrap().takes[0];
    assert!(take.pcm.is_some(), "the take came back silent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An untitled song's first save: its versions move in beside the song,
/// and the recording they name moves out of the waiting folder into the
/// song's sidecar, named there the way the song names its own.
#[test]
fn a_first_save_moves_the_untitled_versions_and_their_recordings_in() {
    let dir = scratch("adopt");
    let waiting = std::env::temp_dir().join(format!("phosphor-recordings-{}", u32::MAX - 7));
    let _ = std::fs::remove_dir_all(&waiting);
    let take = waiting.join("audio-1.wav");
    wav(&take);
    let untitled = dir.join("autosave").join("untitled-2026-12-16-1432");
    std::fs::create_dir_all(&untitled).unwrap();
    let name = file_name(moment(16, 14), &Reason::Auto);
    std::fs::write(untitled.join(&name), song_naming(&[take.to_str().unwrap()])).unwrap();

    let song = dir.join("neon.phos");
    audio::adopt(&untitled, &song).unwrap();
    assert!(!untitled.exists(), "the untitled folder stayed");
    let moved = folder_of(&song).join(&name);
    let mut file = crate::session::load(&moved).unwrap();
    assert_eq!(audio::paths_mut(&mut file).into_iter().map(|p| p.clone()).collect::<Vec<_>>(), ["neon.samples/audio-1.wav"]);
    assert!(dir.join("neon.samples/audio-1.wav").is_file(), "the recording did not move into the sidecar");
    assert!(!take.exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&waiting);
}

/// A run that ended without exiting, with a version newer than its song,
/// is offered back once; one whose song is newer is not.
#[test]
fn a_run_that_did_not_exit_offers_its_newest_version_once() {
    let root = scratch("running");
    let song = root.join("neon.phos");
    std::fs::write(&song, song_naming(&[])).unwrap();
    let saved = std::fs::metadata(&song).unwrap().modified().map(wall_clock::of).unwrap();
    let newer = folder_of(&song).join(file_name(saved + 120, &Reason::Auto));
    crate::session::write_bytes(&newer, song_naming(&[]).as_bytes()).unwrap();
    // No process runs as the largest number a pid can be.
    let note = running::Note { song: Some(song.clone()), untitled: None };
    std::fs::write(root.join(format!("running-{}.json", i32::MAX)), serde_json::to_vec(&note).unwrap()).unwrap();

    let left = running::leftovers(&root);
    if cfg!(any(unix, windows)) {
        assert_eq!(left, std::slice::from_ref(&note), "the dead run's note was not found");
        assert_eq!(running::worth_offering(&left[0]).map(|v| v.path), Some(newer.clone()));
        assert!(running::leftovers(&root).is_empty(), "a crash was offered twice");
    }
    std::fs::remove_file(&newer).unwrap();
    let older = folder_of(&song).join(file_name(saved - 120, &Reason::Auto));
    crate::session::write_bytes(&older, song_naming(&[]).as_bytes()).unwrap();
    assert_eq!(running::worth_offering(&note), None, "a version older than the song was offered");
    running::remove(&root);
    assert!(!root.join(format!("running-{}.json", std::process::id())).exists(), "a clean exit left its note");
    let _ = std::fs::remove_dir_all(&root);
}

/// After a restart the system hands out process numbers again, and the
/// next run can be given the crashed one's: a note under this run's own
/// number, found before this run has left one, is a crash all the same.
#[test]
fn a_note_under_this_runs_own_number_is_a_crash_too() {
    let root = scratch("own-pid");
    let note = running::Note { song: None, untitled: Some(root.join("untitled-2026-12-16-1432")) };
    running::write(&root, &note);
    assert_eq!(running::leftovers(&root), [note], "a crash under a reused number was not offered");
    assert!(!root.join(format!("running-{}.json", std::process::id())).exists(), "the note stayed");
    let _ = std::fs::remove_dir_all(&root);
}

/// The prune after a write never takes the version just written, however
/// old its name — nor the one the job spares, which a restore is about to
/// bring back.
#[test]
fn the_prune_spares_what_was_just_written_and_what_a_restore_needs() {
    let dir = scratch("spare");
    let folder = dir.join("neon.versions");
    let now = moment(30, 20);
    // Twenty-five newer than the old day being written into, so the prune
    // would take anything else from it.
    for i in 0..25 {
        crate::session::write_bytes(&folder.join(file_name(now - i * 60, &Reason::Auto)), format!("{i}").as_bytes()).unwrap();
    }
    // The day's last is kept by the rule; the two before it are not.
    crate::session::write_bytes(&folder.join(file_name(moment(2, 9), &Reason::Auto)), b"later").unwrap();
    let chosen = folder.join(file_name(moment(2, 7), &Reason::Auto));
    crate::session::write_bytes(&chosen, b"the one going back to").unwrap();
    let old = moment(2, 8);
    let job = Job { folder: folder.clone(), at: old, reason: Reason::BeforeRestore, body: Body::Bytes(b"now".to_vec()), spare: Some(chosen.clone()) };
    let Done::Kept(written) = keep(job) else { panic!("not kept") };
    assert!(written.exists(), "the prune took the version it had just written");
    assert!(chosen.exists(), "the prune took the version being gone back to");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A player's own folder whose name happens to end `.versions` holds
/// songs: they open from it as songs, reading their audio beside
/// themselves.
#[test]
fn a_players_own_versions_folder_holds_songs() {
    let song = Path::new("/music/beats.versions/groove.phos");
    assert_eq!(home_of(song), None, "a song in the player's folder passed for a version");
    assert_eq!(crate::session_load::session_dir(song), PathBuf::from("/music/beats.versions"));
}

/// Untitled songs' folders nothing has been kept in for two weeks go at
/// launch; a recent one stays.
#[test]
fn old_untitled_folders_are_swept_and_recent_ones_stay() {
    let root = scratch("untitled-sweep");
    let now = wall_clock::now();
    let old = root.join("untitled-2026-11-01-0900");
    let recent = root.join("untitled-2026-12-15-0900");
    crate::session::write_bytes(&old.join(file_name(now - (DAYS + 1) * DAY, &Reason::Auto)), b"old").unwrap();
    crate::session::write_bytes(&recent.join(file_name(now - DAY, &Reason::Auto)), b"recent").unwrap();
    assert_eq!(sweep_untitled(&root, now), 1);
    assert!(!old.exists() && recent.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// A new recording is never given a name a kept version still names, even
/// when its file is gone: the version would come back playing the new one.
#[test]
fn a_name_a_version_holds_is_not_given_again() {
    let dir = scratch("free-name");
    let song = dir.join("neon.phos");
    let samples = dir.join("neon.samples");
    std::fs::create_dir_all(&samples).unwrap();
    crate::session::write_bytes(
        &folder_of(&song).join(file_name(moment(16, 14), &Reason::Auto)),
        song_naming(&["neon.samples/audio-1.wav"]).as_bytes(),
    )
    .unwrap();
    assert_eq!(crate::audio_track::recorder::free_name(&samples), samples.join("audio-2.wav"));
    let _ = std::fs::remove_dir_all(&dir);
}
