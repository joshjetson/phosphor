use std::collections::HashMap;
use std::path::Path;

use phosphor_core::project::TrackKind;

use super::*;
use crate::stretch::{Made, RenderKey};

pub(super) fn map(bpm: f64) -> TempoMap {
    TempoMap::constant(phosphor_core::tempo_map::centibpm(bpm))
}

/// A track with mixer id 5 and one clip of a bar.
pub(super) fn tracks() -> Vec<TrackState> {
    let mut track = TrackState::new("bass", 0, false, TrackKind::Instrument, Vec::new());
    track.mixer_id = Some(5);
    track.clips.push(crate::state::Clip::of_notes(0, Transport::PPQ * 4, Vec::new()));
    vec![track]
}

/// Where the test loop "lives": a full path on whatever system runs the
/// tests, since `/loops/…` has no drive letter and so is not a full path
/// on Windows, where a session would look for it beside itself instead.
fn break_path() -> std::path::PathBuf {
    std::env::temp_dir().join("loops").join("break.wav")
}

/// A file slot already read: a bar of 100-bpm audio at 48 kHz.
pub(super) fn read_slot(state: &mut PlaygroundState) -> usize {
    let frames = (4.0 * 60.0 / 100.0 * 48_000.0) as usize;
    let pcm = Arc::new(SamplePcm { data: vec![0.2; frames], channels: 1, sample_rate: 48_000.0 });
    state.add("break".into(), SlotSource::File { path: break_path(), bpm: 100.0, bars: 1, pcm: Some(pcm) })
}

fn launched(out: &Commands) -> Vec<(PlayerId, Source)> {
    out.iter()
        .filter_map(|c| match c {
            MixerCommand::Playground(PlaygroundCommand::Launch { player, source }) => Some((*player, source.clone())),
            _ => None,
        })
        .collect()
}

/// Empty A first, then B, then — both busy — the deck the crossfader is
/// leaning away from, so the deck on air is never cut.
#[test]
fn a_launch_goes_to_the_deck_that_is_not_on_air() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let file = read_slot(&mut state);
    let track = state.add_track_slot(5, 0, "bass".into());
    let mut out = Commands::new();
    assert_eq!(state.launch(file, song, &mut out), Ok(PlayerId::A));
    assert_eq!(state.launch(track, song, &mut out), Ok(PlayerId::B));
    assert_eq!(state.launch(file, song, &mut out), Ok(PlayerId::B), "A is on air at the fader's A end");
    state.set_crossfader(1.0, &mut out);
    assert_eq!(state.launch(file, song, &mut out), Ok(PlayerId::A), "B is on air at the fader's B end");
    let sent = launched(&out);
    assert_eq!(sent.len(), 4);
    // A track slot plays its clip on its own track, a bar round.
    match &sent[1].1.sound {
        Sound::Track { track_id, clip_index } => assert_eq!((*track_id, *clip_index), (5, 0)),
        Sound::Audio(_) => panic!("a track slot sent audio"),
    }
    assert_eq!(sent[1].1.loop_ticks, Transport::PPQ * 4);
    // A file a bar long at its own tempo: the whole recording is one bar.
    let Sound::Audio(audio) = &sent[0].1.sound else { panic!("a file slot sent no audio") };
    assert!((audio.frames - 115_200.0).abs() < 1e-6, "{}", audio.frames);
}

/// The preview toggles, and a deck's cue switch reaches the engine.
#[test]
fn a_slot_cued_twice_stops_listening() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let file = read_slot(&mut state);
    let mut out = Commands::new();
    assert_eq!(state.cue_slot(file, song, &mut out), Ok(true));
    assert_eq!(state.on(PlayerId::Preview), Some(state.slots[file].id));
    assert_eq!(state.cue_slot(file, song, &mut out), Ok(false));
    assert_eq!(state.on(PlayerId::Preview), None);
    state.cue_deck(PlayerId::B, true, &mut out);
    assert!(state.cued[1]);
    assert!(matches!(out.last(), Some(MixerCommand::Playground(PlaygroundCommand::Cue { player: PlayerId::B, on: true }))));
}

/// A file that is not there keeps its slot, says so, and refuses to play
/// with the reason; a track slot whose track is gone does the same.
#[test]
fn a_missing_file_keeps_its_slot_and_says_why_it_cannot_play() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let index = state.load_file("/nowhere/at/all/loop.wav".into(), song);
    assert!(!state.is_missing(index, song), "a file still loading was drawn missing");
    assert!(state.launch(index, song, &mut Commands::new()).unwrap_err().contains("loading"));
    state.loader.wait();
    let said = state.follow(song, &HashMap::<RenderKey, Made>::new(), &mut Asks::default(), &mut Commands::new());
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("loop could not be read"), "{}", said[0]);
    assert!(state.is_missing(index, song));
    assert!(state.launch(index, song, &mut Commands::new()).unwrap_err().contains("missing"));
    let gone = state.add_track_slot(99, 0, "lead".into());
    assert!(state.is_missing(gone, song));
    assert!(state.launch(gone, song, &mut Commands::new()).is_err());
}

/// The tempo follow: repitch reads the recording itself, locked to the
/// bar; beats asks for a render for the song's tempo, and once it lands
/// the players holding the slot are told, on the render, the bar still
/// one bar long.
#[test]
fn a_loop_follows_the_song_tempo_through_the_samplers_renders() {
    let (tracks, tempo) = (tracks(), map(128.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let index = read_slot(&mut state);
    let mut out = Commands::new();
    state.launch(index, song, &mut out).unwrap();

    state.slots[index].sync = SyncMode::Repitch;
    let mut asks = Asks::default();
    let mut table = HashMap::<RenderKey, Made>::new();
    state.follow(song, &table, &mut asks, &mut out);
    assert!(asks.jobs.is_empty(), "repitch asked for a render");

    state.slots[index].sync = SyncMode::Beats;
    state.follow(song, &table, &mut asks, &mut out);
    assert_eq!(asks.jobs.len(), 1, "beats at another tempo asked for no render");
    let job = asks.jobs.remove(0);
    table.insert(job.key, job.render(&mut |_| true).unwrap());
    let mut refreshed = Commands::new();
    state.follow(song, &table, &mut Asks::default(), &mut refreshed);
    let Some(MixerCommand::Playground(PlaygroundCommand::Refresh { sound: Sound::Audio(audio), .. })) = refreshed.first() else {
        panic!("the deck playing the slot was not told of its render");
    };
    // One bar at 128 bpm, in the render's frames.
    let bar = 4.0 * 60.0 / 128.0 * 48_000.0;
    assert!((audio.frames - bar).abs() < 48.0, "{} frames, a bar is {bar}", audio.frames);
    assert!(Arc::ptr_eq(&audio.pcm, &table[&job.key].pcm));
}

/// A deck the engine emptied — a loop played once that ended — is let go
/// once the meter has shown it; one just launched is not.
#[test]
fn a_deck_the_engine_emptied_is_let_go() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let index = read_slot(&mut state);
    state.launch(index, song, &mut Commands::new()).unwrap();
    let table = HashMap::<RenderKey, Made>::new();
    state.follow(song, &table, &mut Asks::default(), &mut Commands::new());
    assert_eq!(state.on(PlayerId::A), Some(state.slots[index].id), "a launch the engine had not shown yet was let go");
}

/// What a session keeps comes back: files by path with their tempo and
/// bars, track slots by the track's place in the file, the settings; an
/// unused playground writes nothing at all.
#[test]
fn the_playground_round_trips_through_a_session() {
    let mut state = PlaygroundState::default();
    assert!(state.to_session(|_| None).is_none(), "an unused playground wrote something");
    let file = read_slot(&mut state);
    state.slots[file].sync = SyncMode::Smooth;
    state.slots[file].once = true;
    state.add_track_slot(5, 0, "bass".into());
    state.quantum = Quantum::FourBars;
    state.crossfader = 0.25;
    let saved = state.to_session(|id| (id == 5).then_some(2)).unwrap();
    let text = serde_json::to_string(&saved).unwrap();
    let back: session::SessionPlayground = serde_json::from_str(&text).unwrap();
    assert_eq!(back, saved);

    let mut restored = PlaygroundState::default();
    let meter = Arc::clone(&restored.meter);
    let mut out = Commands::new();
    restored.restore(Some(&back), (Path::new("/songs"), &[None, None, Some(11)]), 120.0, &mut out);
    assert!(Arc::ptr_eq(&meter, &restored.meter), "the engine's meter was let go");
    assert_eq!((restored.quantum, restored.crossfader), (Quantum::FourBars, 0.25));
    assert_eq!(restored.slots.len(), 2);
    let (a, b) = (&restored.slots[0], &restored.slots[1]);
    assert_eq!((a.name.as_str(), a.sync, a.once), ("break", SyncMode::Smooth, true));
    match &a.source {
        SlotSource::File { path, bpm, bars, .. } => assert_eq!((path.as_path(), *bpm, *bars), (break_path().as_path(), 100.0, 1)),
        SlotSource::Track { .. } => panic!("a file came back as a track"),
    }
    match &b.source {
        SlotSource::Track { track, clip_start } => assert_eq!((*track, *clip_start), (11, 0)),
        SlotSource::File { .. } => panic!("a track came back as a file"),
    }
    assert!(out.iter().any(|c| matches!(c, MixerCommand::Playground(PlaygroundCommand::Quantum(Quantum::FourBars)))));
}

/// A session from before the playground opens unchanged, and saves without
/// a playground in it.
#[test]
fn an_old_session_opens_and_saves_without_a_playground() {
    let old = serde_json::json!({
        "version": 2,
        "transport": { "tempo_bpm": 120.0, "loop_enabled": false, "loop_start_bar": 1, "loop_end_bar": 3, "metronome": false },
        "tracks": [],
    });
    let file: crate::session::SessionFile = serde_json::from_value(old).unwrap();
    assert!(file.playground.is_none());
    let mut state = PlaygroundState::default();
    let mut out = Commands::new();
    state.restore(file.playground.as_ref(), (Path::new("/songs"), &[]), 120.0, &mut out);
    state.clear(&mut out);
    assert!(state.is_empty());
    assert!(out.is_empty(), "a song that never used the playground told the engine about it");
    let written = crate::session::to_json(&file).unwrap();
    assert!(!written.contains("playground"), "{written}");
}

/// One track plays on one player: a second clip of a track on deck A
/// launches on deck A in its place, and neither the other deck nor the cue
/// may have it while A does — each refusal says where it is.
#[test]
fn a_track_on_a_deck_is_not_taken_by_another_player() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut state = PlaygroundState::default();
    let first = state.add_track_slot(5, 0, "bass".into());
    let second = state.add_track_slot(5, 0, "bass again".into());
    let mut out = Commands::new();
    assert_eq!(state.launch(first, song, &mut out), Ok(PlayerId::A));
    assert_eq!(state.launch(second, song, &mut out), Ok(PlayerId::A), "the track's second clip went to another deck");
    let refused = state.launch_on(first, PlayerId::B, song, &mut out).unwrap_err();
    assert!(refused.contains("deck A"), "{refused}");
    assert!(state.cue_slot(first, song, &mut out).unwrap_err().contains("deck A"));
}

/// A track slot names its clip by where it starts: a clip added before it
/// moves its number, and the deck playing it is told the new one; the
/// clip deleted stops the deck, and says so.
#[test]
fn a_deck_follows_its_clip_when_the_tracks_clips_move() {
    let mut tracks = tracks();
    let tempo = map(120.0);
    let mut state = PlaygroundState::default();
    let index = state.add_track_slot(5, 0, "bass".into());
    let table = HashMap::<RenderKey, Made>::new();
    let mut out = Commands::new();
    state.launch(index, Song { tracks: &tracks, tempo: &tempo }, &mut out).unwrap();

    tracks[0].clips[0].start_tick = Transport::PPQ * 8;
    state.slots[index].source = SlotSource::Track { track: 5, clip_start: Transport::PPQ * 8 };
    tracks[0].clips.insert(0, crate::state::Clip::of_notes(0, Transport::PPQ * 4, Vec::new()));
    let mut moved = Commands::new();
    state.follow(Song { tracks: &tracks, tempo: &tempo }, &table, &mut Asks::default(), &mut moved);
    assert!(
        matches!(moved.as_slice(), [MixerCommand::Playground(PlaygroundCommand::Refresh { sound: Sound::Track { clip_index: 1, .. }, .. })]),
        "the deck was not told where its clip went"
    );

    tracks[0].clips.remove(1);
    let mut gone = Commands::new();
    let said = state.follow(Song { tracks: &tracks, tempo: &tempo }, &table, &mut Asks::default(), &mut gone);
    assert!(matches!(gone.as_slice(), [MixerCommand::Playground(PlaygroundCommand::Stop { player: PlayerId::A })]));
    assert!(said.iter().any(|s| s.starts_with("deck A stopped")), "{said:?}");
}
