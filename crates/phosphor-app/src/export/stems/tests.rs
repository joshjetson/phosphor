use std::sync::Arc;

use super::*;
use crate::export::{ExportSettings, Format, Job};
use crate::render::{Progress, Song};
use crate::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::tempo_map::TempoMap;

const RATE: u32 = 48_000;
const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-stems-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A synth playing `notes` a bar at a time for two bars, quiet enough that
/// four of them leave the master's limiter alone.
fn synth(name: &str, id: usize, notes: &[u8]) -> TrackState {
    let mut track = TrackState::new(name, 0, false, TrackKind::Instrument, Vec::new());
    track.mixer_id = Some(id);
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    let bar = |at: i64| Clip::of_notes(at * BAR, BAR, notes.iter().map(|&n| NoteSnapshot::new(n, 70, 0, 1440)).collect());
    track.clips = (0..2).map(bar).collect();
    track.volume = 0.8;
    track
}

/// Four tracks: a lead through a delay, panned, sending to the reverb; a
/// group of two through its own delay, one sending to the second return;
/// and a muted pad. Then the two returns and the master.
fn song() -> Vec<TrackState> {
    let mut lead = synth("lead/1", 0, &[72, 76]);
    lead.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    lead.pan = -0.4;
    lead.sends[0] = 0.5;
    let mut group = TrackState::new("keys", 0, false, TrackKind::Group, Vec::new());
    group.mixer_id = Some(9);
    group.volume = 0.8;
    group.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    let mut low = synth("low", 1, &[48]);
    low.group = Some(9);
    let mut mid = synth("mid/2", 2, &[60, 64]);
    mid.group = Some(9);
    mid.sends[1] = 0.6;
    let mut pad = synth("pad", 3, &[55]);
    pad.muted = true;
    let mut tracks = vec![lead, group, low, mid, pad];
    tracks.extend(initial_tracks());
    tracks
}

fn nav(tracks: Vec<TrackState>) -> NavState {
    NavState::new(tracks)
}

fn read(path: &Path) -> Vec<f32> {
    hound::WavReader::open(path).unwrap().into_samples::<f32>().map(Result::unwrap).collect()
}

/// Export `tracks` as float stems into `dir`; answers the folder.
fn export(tracks: Vec<TrackState>, dir: &Path) -> (PathBuf, Vec<StemFile>, crate::export::Report) {
    let files = plan(&nav(tracks.clone()));
    let settings = ExportSettings { format: Format::WavFloat, files: crate::export::Files::Stems, ..ExportSettings::default() };
    let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
    let folder = folder_for(dir, "jam");
    let job = Job::new(song, &settings, RATE, (0, 0), &dir.join("jam.wav")).unwrap().with_stems(files.clone(), folder.clone());
    let report = job.run(&Progress::default()).expect("the stems export");
    (folder, files, report)
}

/// What gets a file is what is heard and has music: the lead, the group
/// (not its tracks), both returns the sends feed — but not the muted pad.
/// Numbered among the tracks, lettered among the returns, every name safe
/// for a file system.
#[test]
fn the_plan_is_every_heard_strip_into_the_master() {
    let files = plan(&nav(song()));
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["01 lead-1", "02 keys", "A rvb", "B dly"]);
    assert_eq!(files[1].stem, Stem::Strip(9));
    assert_eq!(files[2].stem, Stem::Return(0));

    // A solo: only the soloed get a file, and the returns, which solo
    // leaves audible. A soloed track in a group brings its group.
    let mut tracks = song();
    tracks[3].soloed = true;
    let files = plan(&nav(tracks.clone()));
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    // The reverb's only sender, the lead, is soloed out: it gets none.
    assert_eq!(names, ["01 keys", "B dly"]);
    assert_eq!(solo_note(&tracks).as_deref(), Some("1 soloed \u{00b7} only they get stems"));

    // A return only muted tracks send to is silent: no file.
    let mut tracks = song();
    tracks[0].muted = true;
    let names: Vec<String> = plan(&nav(tracks)).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["01 keys", "B dly"], "a return fed only by a muted track got a stem");

    // A return nothing sends to, or one muted, gets none; nor a track
    // with no music.
    let mut tracks = song();
    tracks[3].sends[1] = 0.0;
    let reverb = tracks.iter().position(|t| t.return_slot().is_some()).unwrap();
    tracks[reverb].muted = true;
    tracks[0].clips.clear();
    let names: Vec<String> = plan(&nav(tracks)).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["01 keys"]);
}

/// An external synth plays in the room, never in a render: its strip
/// gets no stem, though it has clips — a file of silence would only look
/// like a mistake.
#[test]
fn an_external_synth_gets_no_stem() {
    let mut tracks = song();
    tracks[0].instrument_type = Some(InstrumentType::External);
    tracks[0].external = Some(crate::midi_out::External::default());
    let names: Vec<String> = plan(&nav(tracks)).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["01 keys", "B dly"], "an external synth got a stem");
}

/// The stems promise: laid side by side at unity they add up to the mix
/// before the master — here the master has no inserts and the mix stays
/// under the limiter, so to `Master.wav` itself. Every file starts on the
/// same frame and lasts as long. Floating point adds the same samples in
/// another order, so the sum is held to 1e-6 of full scale, not to the bit.
#[test]
fn the_stems_add_up_to_the_mix() {
    let dir = scratch("sum");
    let (folder, files, report) = export(song(), &dir);
    let master = read(&folder.join("Master.wav"));
    let peak = master.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.05 && peak < 0.85, "the mix is silent or the limiter worked: {peak}");
    let mut sum = vec![0.0f32; master.len()];
    for file in &files {
        let stem = read(&folder.join(format!("{}.wav", file.name)));
        assert_eq!(stem.len(), master.len(), "{} is not as long as the mix", file.name);
        assert!(stem.iter().any(|s| s.abs() > 1e-4), "{} is silent", file.name);
        for (total, sample) in sum.iter_mut().zip(stem) {
            *total += sample;
        }
    }
    let worst = sum.iter().zip(&master).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "the stems do not add up to the mix: off by {worst}");
    // The card: the folder, how many, the master's note.
    let lines = report.lines();
    assert_eq!(lines[0], folder.display().to_string());
    assert_eq!(lines[1], "4 stems + Master.wav");
    assert!(lines[2].ends_with("all start at bar 1, same length"), "{lines:?}");
    assert!(lines.iter().any(|l| l == SKIPS_MASTER));
    assert!(lines.iter().all(|l| l.contains('/') || l.contains('\\') || l.chars().count() <= 60), "{lines:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The master's inserts are on `Master.wav` and on no stem — even one that
/// delays the mix: every stem is held back to meet it, so the stems of a
/// song with a limiter on its master are the very stems of the song
/// without, and still line up with the mix it made. The same with a return
/// that delays its sound, which holds the tracks' direct sum back.
#[test]
fn the_master_chain_is_on_the_mix_alone_and_every_stem_lines_up_with_it() {
    let dir = scratch("late");
    let mut plain = song();
    let reverb = plain.iter().position(|t| t.return_slot().is_some()).unwrap();
    plain[reverb].fx_chain.push(FxInstance::new(FxType::Limiter, crate::fx::default_params(FxType::Limiter)));
    let mut limited = plain.clone();
    let master = limited.iter().position(TrackState::is_master).unwrap();
    limited[master].fx_chain = vec![FxInstance::new(FxType::Limiter, crate::fx::default_params(FxType::Limiter))];
    assert!(crate::fx::latency_of(FxType::Limiter, &[], RATE) > 0, "the limiter no longer delays: the test proves nothing");

    let (a, files, _) = export(plain, &dir.join("a"));
    let (b, _, _) = export(limited, &dir.join("b"));
    // The mix without a master chain is the sum of the stems, the return
    // late and the tracks held back to meet it.
    let mix = read(&a.join("Master.wav"));
    let mut sum = vec![0.0f32; mix.len()];
    for file in &files {
        let name = format!("{}.wav", file.name);
        let (one, other) = (read(&a.join(&name)), read(&b.join(&name)));
        let common = one.len().min(other.len());
        assert!(one[..common] == other[..common], "the master's limiter reached {name}");
        for (total, sample) in sum.iter_mut().zip(one) {
            *total += sample;
        }
    }
    let worst = sum.iter().zip(&mix).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "a late return put the stems out of line with the mix: off by {worst}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A cancel leaves nothing: no folder, no `.part` folder, no file. And a
/// folder that is there already is never written into: the next name is.
#[test]
fn a_cancelled_export_leaves_nothing_and_a_folder_is_never_replaced() {
    let dir = scratch("cancel");
    std::fs::create_dir_all(dir.join("jam stems")).unwrap();
    std::fs::write(dir.join("jam stems/mine.txt"), b"the player's").unwrap();
    assert_eq!(folder_for(&dir, "jam"), dir.join("jam stems 2"));

    let tracks = song();
    let files = plan(&nav(tracks.clone()));
    let settings = ExportSettings { format: Format::Wav24, files: crate::export::Files::Stems, ..ExportSettings::default() };
    let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
    let folder = folder_for(&dir, "jam");
    let job = Job::new(song, &settings, RATE, (0, 0), &dir.join("jam.wav")).unwrap().with_stems(files, folder.clone());
    let progress = Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(job.run(&progress), Err(Failed::Cancelled)));
    assert!(!folder.exists() && !crate::audio_file::part_path(&folder).exists(), "a cancelled export left files");
    assert_eq!(std::fs::read(dir.join("jam stems/mine.txt")).unwrap(), b"the player's");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stem over full scale in a format that cannot hold it is named on the
/// card, with what to do about it.
#[test]
fn a_stem_that_clips_is_named() {
    let made = Made { count: 2, first_bar: 3, clipped: vec![("01 lead".into(), 1.24)] };
    let lines = made.lines("0:04".into(), "peak \u{2212}1.0 dBFS".into());
    assert_eq!(lines[1], "0:04 \u{00b7} all start at bar 3, same length");
    assert_eq!(lines[4], "01 lead clips (+1.2 dB) \u{00b7} use wav float or turn it down");
    assert!(lines.iter().all(|l| l.chars().count() <= 60), "{lines:?}");
}

/// Old songs, saved before stems, export one mix as ever.
#[test]
fn a_song_saved_before_stems_exports_one_mix() {
    let old: ExportSettings = serde_json::from_str(r#"{"what":"song","format":"wav24","mp3_kbps":320,"rate":0}"#).unwrap();
    assert_eq!(old.files, crate::export::Files::OneMix);
    assert!(!old.stems());
    let midi = ExportSettings { files: crate::export::Files::Stems, format: Format::Midi, ..ExportSettings::default() };
    assert!(!midi.stems(), "a MIDI file is one file of notes");
}
