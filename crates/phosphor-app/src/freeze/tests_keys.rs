//! A frozen track goes out of date with its sidechain keys: what you hear
//! after the voice under a vocoder moves, or the kick a compressor ducks
//! to changes, is the song as it is now — never the old key baked in.

use super::tests::{differs, key_off, render_all, scratch, song, BAR, RATE};
use super::*;
use crate::chords::ChordTrack;
use crate::state::{FxInstance, FxType};
use phosphor_core::chord_map::ChordMap;

/// A synth through a vocoder keyed to a voice an octave over it, frozen:
/// the tracks, the voice at index 1 and the map.
fn vocoded(tag: &str) -> (Vec<TrackState>, Arc<TempoMap>, PathBuf) {
    let dir = scratch(tag);
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
    let mut voice = tracks[0].clone();
    (voice.mixer_id, voice.name, voice.muted) = (Some(7), "voice".into(), true);
    voice.fx_chain.clear();
    for clip in &mut voice.clips {
        clip.notes.iter_mut().for_each(|n| n.note += 12);
    }
    // Only the first bar sings, so moving it is heard.
    voice.clips.truncate(1);
    tracks.insert(1, voice);
    let mut vocoder = FxInstance::new(FxType::Vocoder, crate::fx::default_params(FxType::Vocoder));
    vocoder.key = crate::sidechain::SlotKey { source: Some(7), pad: None, source_name: None };
    tracks[0].fx_chain.push(vocoder);
    let job = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &dir.join("song.phos")).unwrap();
    tracks[0].frozen = Some(job.run(&Progress::default()).unwrap());
    (tracks, map, dir)
}

/// **The bug hunt's song**: the voice moved a bar later, the frozen synth
/// goes out of date and plays live, and the song renders exactly as it
/// does unfrozen; moved back, the frozen audio is good again.
#[test]
fn moving_the_voice_under_a_frozen_vocoder_puts_it_out_of_date() {
    let (mut tracks, map, dir) = vocoded("voice-moved");
    assert!(tracks[0].frozen.as_ref().unwrap().keys.is_some(), "the freeze kept no print of its key");
    assert!(!keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY)), "nothing changed, yet the marks moved");
    assert!(tracks[0].frozen.as_ref().unwrap().audio_for(&map, &ChordMap::EMPTY).is_ok());

    tracks[1].clips[0].start_tick += BAR;
    assert!(keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY)));
    let frozen = tracks[0].frozen.clone().unwrap();
    assert_eq!(frozen.audio_for(&map, &ChordMap::EMPTY).unwrap_err(), Live::KeyChanged);
    // What plays is the song as it is: the frozen track live, sample for
    // sample.
    let played = render_all(tracks.clone(), &map, 2 * BAR);
    let mut unfrozen = tracks.clone();
    unfrozen[0].frozen = None;
    let live = render_all(unfrozen, &map, 2 * BAR);
    assert_eq!(differs(&live, &played, &[]), None, "the stale freeze still played the old voice");

    tracks[1].clips[0].start_tick -= BAR;
    assert!(keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY)));
    assert!(tracks[0].frozen.as_ref().unwrap().audio_for(&map, &ChordMap::EMPTY).is_ok(), "moved back, still stale");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every part of a key track's sound before its inserts counts — a note,
/// its patch — and nothing after them does: its fader, mute and inserts
/// are not what a key hears.
#[test]
fn a_key_s_notes_and_patch_count_and_its_strip_does_not() {
    let (tracks, map, dir) = vocoded("what-counts");
    let at = |tracks: &[TrackState]| keys::print(tracks, 0, (&map, &ChordMap::EMPTY));
    let before = at(&tracks);
    let mut strip = tracks.clone();
    strip[1].volume = 0.1;
    strip[1].muted = false;
    strip[1].fx_chain.push(FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay)));
    assert_eq!(at(&strip), before, "the key track's strip changed the print");
    let mut note = tracks.clone();
    note[1].clips[0].notes[0].velocity = 40;
    assert_ne!(at(&note), before, "a key's note did not change the print");
    let mut patch = tracks.clone();
    patch[1].synth_params[0] = 1.0 - patch[1].synth_params[0];
    assert_ne!(at(&patch), before, "a key's patch did not change the print");
    let mut gone = tracks.clone();
    gone.remove(1);
    assert_ne!(at(&gone), before, "a key track deleted did not change the print");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A swing turned on a key track plays its notes elsewhere, so the print
/// moves; a key that never had a groove prints as before grooves were.
#[test]
fn a_key_s_groove_counts() {
    let (tracks, map, dir) = vocoded("groove");
    let at = |tracks: &[TrackState]| keys::print(tracks, 0, (&map, &ChordMap::EMPTY));
    let before = at(&tracks);
    let mut swung = tracks.clone();
    swung[1].clips[0].groove = Some(phosphor_core::groove::Groove { swing: 62, ..phosphor_core::groove::Groove::straight(240) });
    assert_ne!(at(&swung), before, "a groove on the key did not change the print");
    let mut pushed = swung.clone();
    pushed[1].clips[0].groove = Some(phosphor_core::groove::Groove { push_ms: 8, ..swung[1].clips[0].groove.unwrap() });
    assert_ne!(at(&pushed), at(&swung), "a push on the key did not change the print");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The notes a key print hashes are written as they were before a note
/// kept where it was played, so a freeze saved then is still in date.
#[test]
fn a_note_reads_as_it_did_before_played_timing_was_kept() {
    let note = phosphor_core::clip::NoteSnapshot::new(60, 100, 0, 480);
    assert_eq!(
        format!("{note:?}"),
        "NoteSnapshot { note: 60, velocity: 100, start_tick: 0, duration_ticks: 480, muted: false, chance: 100, pressure: NotePressure(None) }"
    );
}

/// A step-sequenced kick keying a frozen bass: a step turned on is a new
/// key, so the print moves.
#[test]
fn a_key_s_sequencer_steps_count_and_its_cursor_does_not() {
    let (mut tracks, map, dir) = vocoded("sequencer");
    tracks[1].sequencer = Some(Box::new(crate::sequencer::SequencerState::new(crate::state::InstrumentType::Synth)));
    let at = |tracks: &[TrackState]| keys::print(tracks, 0, (&map, &ChordMap::EMPTY));
    let before = at(&tracks);
    let mut stepped = tracks.clone();
    let sequencer = stepped[1].sequencer.as_deref_mut().unwrap();
    let mut block = *sequencer.pattern_at(0);
    block.lanes[0].steps[0].on = !block.lanes[0].steps[0].on;
    sequencer.write_pattern(0, block);
    assert_ne!(at(&stepped), before, "a key's sequencer step did not change the print");
    assert_eq!(at(&tracks.clone()), before, "the same sequencer printed otherwise");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A key track that is frozen keys nothing, so its print is that it is
/// frozen. When its own audio goes out of date it plays live and keys
/// again — and the track keyed to it goes out of date with it.
#[test]
fn a_frozen_key_going_stale_puts_the_track_keyed_to_it_out_of_date() {
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(1);
    let mut kick = tracks[0].clone();
    (kick.mixer_id, kick.name) = (Some(7), "kick".into());
    let pcm = Arc::new(SamplePcm { data: vec![0.5; 4], channels: 2, sample_rate: RATE as f32 });
    kick.frozen = Some(Frozen::new(PathBuf::from("kick.wav"), Some(pcm), Arc::clone(&map), None));
    tracks.insert(1, kick);
    key_off(&mut tracks[0], 7, None);
    let pcm = Arc::new(SamplePcm { data: vec![0.5; 4], channels: 2, sample_rate: RATE as f32 });
    let print = keys::print(&tracks, 0, (&map, &ChordMap::EMPTY));
    tracks[0].frozen = Some(Frozen::new(PathBuf::from("synth.wav"), Some(pcm), Arc::clone(&map), None).keyed(print));
    // The kick's notes are in its frozen audio: editing them is not the
    // song's sound until it is unfrozen.
    let mut edited = tracks.clone();
    edited[1].clips[0].notes[0].velocity = 1;
    assert!(!keys::refresh(&mut edited, (&map, &ChordMap::EMPTY)));
    // The kick's freeze lost (its file gone): it keys again.
    tracks[1].frozen.as_mut().unwrap().pcm = None;
    assert!(keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY)));
    assert_eq!(tracks[0].frozen.as_ref().unwrap().audio_for(&map, &ChordMap::EMPTY).unwrap_err(), Live::KeyChanged);
}

/// Two frozen tracks keyed to each other settle rather than going round
/// for ever.
#[test]
fn a_ring_of_keys_settles() {
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(1);
    let mut other = tracks[0].clone();
    (other.mixer_id, other.name) = (Some(7), "other".into());
    tracks.insert(1, other);
    key_off(&mut tracks[0], 7, None);
    key_off(&mut tracks[1], 0, None);
    for i in [0, 1] {
        let pcm = Arc::new(SamplePcm { data: vec![0.5; 4], channels: 2, sample_rate: RATE as f32 });
        tracks[i].frozen = Some(Frozen::new(PathBuf::from("x.wav"), Some(pcm), Arc::clone(&map), None).keyed(Some(1)));
    }
    let _ = keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY));
    assert!(!keys::refresh(&mut tracks, (&map, &ChordMap::EMPTY)), "the marks did not settle");
    assert!(tracks[..2].iter().all(|t| t.frozen.as_ref().unwrap().keys_changed), "a ring plays live");
}
