use super::*;
use crate::chords::ChordTrack;
use phosphor_core::chord_map::ChordMap;
use crate::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;

pub(super) const RATE: u32 = 48_000;
pub(super) const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

pub(super) fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-freeze-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A synth playing a chord a bar for `bars` bars through a delay, its fader
/// down and panned, sending to the reverb — then the buses and the master.
pub(super) fn song(bars: i64) -> Vec<TrackState> {
    let mut synth = TrackState::new("synth", 0, false, TrackKind::Instrument, Vec::new());
    synth.mixer_id = Some(0);
    synth.instrument_type = Some(InstrumentType::Synth);
    synth.synth_params = crate::preset::defaults(InstrumentType::Synth);
    let chord = |bar: i64| {
        let notes = [60u8, 64, 67]
            .iter()
            .map(|&note| NoteSnapshot::new(note, 100, 0, 1920))
            .collect();
        Clip::of_notes(bar * BAR, BAR, notes)
    };
    synth.clips = (0..bars).map(chord).collect();
    synth.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    synth.volume = 0.6;
    synth.pan = -0.3;
    synth.sends[0] = 0.4;
    let mut tracks = vec![synth];
    tracks.extend(initial_tracks());
    tracks
}

pub(super) fn render_all(tracks: Vec<TrackState>, map: &Arc<TempoMap>, end: i64) -> Vec<f32> {
    render_span(tracks, map, Span { start: 0, end, tail: false })
}

fn render_span(tracks: Vec<TrackState>, map: &Arc<TempoMap>, span: Span) -> Vec<f32> {
    let song = Song { tracks, tempo: Arc::clone(map), chords: Arc::default() };
    let mut out = Vec::new();
    render::render(&song, span, RATE, 1, &Progress::default(), |block| {
        out.extend_from_slice(block);
        Ok(())
    })
    .expect("the render finishes");
    out
}

/// Frames of the audio player's fade at this rate, which a loop's seam is
/// given and a live instrument is not.
const FADE: usize = (RATE as usize * 5).div_ceil(1000);

/// The first sample at which `a` and `b` differ, outside the stretches in
/// `edges` (first and last frame, either side of a fade).
pub(super) fn differs(a: &[f32], b: &[f32], edges: &[(usize, usize)]) -> Option<usize> {
    let skip = |i: usize| edges.iter().any(|&(from, to)| (from..to).contains(&(i / 2)));
    a.iter().zip(b).enumerate().find(|&(i, (x, y))| !skip(i) && x.to_bits() != y.to_bits()).map(|(i, _)| i)
}

/// The freeze promise: a frozen track sounds exactly as it did live — its
/// delay baked in, its fader, pan and reverb send still working on the
/// frozen audio — sample for sample through the whole song, from the very
/// first frame: a render's own ends are not faded the way a recording's
/// are.
#[test]
fn a_frozen_track_plays_exactly_what_it_played_live() {
    let dir = scratch("same");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let tracks = song(2);
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    assert!(dir.join(&frozen.path).is_file(), "no frozen file at {}", frozen.path.display());
    assert_eq!(frozen.path, Path::new("song.samples/freeze/synth.wav"));

    let live = render_all(tracks.clone(), &map, 2 * BAR);
    let mut frozen_tracks = tracks;
    frozen_tracks[0].frozen = Some(frozen);
    // The instrument and the delay are not what plays now: change them and
    // the frozen track must not.
    frozen_tracks[0].synth_params[0] = 1.0 - frozen_tracks[0].synth_params[0];
    frozen_tracks[0].fx_chain.clear();
    let played = render_all(frozen_tracks, &map, 2 * BAR);
    let loud = live.iter().filter(|s| s.abs() > 0.01).count();
    assert!(loud > live.len() / 10, "the song is mostly silence");
    let first = differs(&live, &played, &[]);
    assert_eq!(first, None, "the frozen track left the live one at sample {first:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What you hear is what you freeze through the vintage sampler too: its
/// clock, its twelve-bit words, its clip and its hiss come out of a freeze
/// sample for sample as the chain renders them live.
#[test]
fn a_frozen_track_through_the_vintage_sampler_plays_what_it_played_live() {
    use phosphor_dsp::fx::vintage_sampler::{PARAM_BANDWIDTH_HZ, PARAM_INPUT_DB};
    let dir = scratch("vintage");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    // No send, as with the pitch shifter: the sampler declares a delay, so
    // a live render starts that many frames in and the reverb's slow
    // modulation has run further by its first frame.
    tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
    let mut params = crate::fx::default_params(FxType::VintageSampler);
    params[PARAM_BANDWIDTH_HZ] = 7_300.0;
    params[PARAM_INPUT_DB] = 9.0;
    tracks[0].fx_chain.insert(0, FxInstance::new(FxType::VintageSampler, params));
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();

    let live = render_all(tracks.clone(), &map, 2 * BAR);
    let mut frozen_tracks = tracks;
    frozen_tracks[0].frozen = Some(frozen);
    frozen_tracks[0].fx_chain.clear();
    let played = render_all(frozen_tracks, &map, 2 * BAR);
    assert!(live.iter().filter(|s| s.abs() > 0.01).count() > live.len() / 10, "the song is mostly silence");
    let first = differs(&live, &played, &[]);
    assert_eq!(first, None, "the frozen track left the live one at sample {first:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What you hear is what you freeze through the time processor: its synced
/// sweep, its feedback and its hiss come out of a freeze sample for sample
/// as the chain renders them live.
#[test]
fn a_frozen_track_through_the_time_processor_plays_what_it_played_live() {
    use phosphor_dsp::fx::time_processor::{recall, PARAM_SYNC};
    let dir = scratch("time-processor");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    let mut params = crate::fx::default_params(FxType::TimeProcessor);
    recall(6, &mut params);
    params[PARAM_SYNC] = 1.0;
    tracks[0].fx_chain.insert(0, FxInstance::new(FxType::TimeProcessor, params));
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();

    let live = render_all(tracks.clone(), &map, 2 * BAR);
    let nans = live.iter().filter(|s| !s.is_finite()).count();
    let loudest = live.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    eprintln!("DEBUG len {} nans {nans} loudest {loudest} first {:?}", live.len(), &live[..8]);
    let mut frozen_tracks = tracks;
    frozen_tracks[0].frozen = Some(frozen);
    frozen_tracks[0].fx_chain.clear();
    let played = render_all(frozen_tracks, &map, 2 * BAR);
    assert!(live.iter().filter(|s| s.abs() > 0.01).count() > live.len() / 10, "the song is mostly silence");
    let first = differs(&live, &played, &[]);
    assert_eq!(first, None, "the frozen track left the live one at sample {first:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What you hear is what you freeze through the pitch shifter, in every
/// mode: its delay is compensated in the live render and taken out of the
/// stem, so the frozen track plays sample for sample what the chain did
/// live — tape a fourth up, the harmonizer falling, clean down with the
/// formants kept.
#[test]
fn a_frozen_track_through_the_pitch_shifter_plays_what_it_played_live() {
    use phosphor_dsp::fx::pitch::recall;
    for sound in [6, 10, 11] {
        let dir = scratch(&format!("pitch-{sound}"));
        let session = dir.join("song.phos");
        let map = Arc::new(TempoMap::constant(12_000));
        let mut tracks = song(2);
        // No send: a live render with a delay on its path starts that many
        // frames in, so the reverb's own slow modulation has run that much
        // further by the first frame than it has in a render with no delay
        // — a millionth-scale difference that is the reverb's, not the
        // freeze's.
        tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
        let mut params = crate::fx::default_params(FxType::PitchShifter);
        recall(sound, &mut params);
        tracks[0].fx_chain.insert(0, FxInstance::new(FxType::PitchShifter, params));
        let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
        let live = render_all(tracks.clone(), &map, 2 * BAR);
        let mut frozen_tracks = tracks;
        frozen_tracks[0].frozen = Some(frozen);
        frozen_tracks[0].fx_chain.clear();
        let played = render_all(frozen_tracks, &map, 2 * BAR);
        assert!(live.iter().filter(|s| s.abs() > 0.01).count() > live.len() / 10, "sound {sound}: the song is mostly silence");
        let first = differs(&live, &played, &[]);
        assert_eq!(first, None, "sound {sound}: the frozen track left the live one at sample {first:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A track pushed into a limiter freezes to what it played live, sample for
/// sample, in the default style and the fastest: the limiter's delay is
/// planned the same way in both renders.
#[test]
fn a_frozen_track_through_the_limiter_plays_what_it_played_live() {
    use phosphor_dsp::fx::limiter::{recall, PARAM_GAIN};
    for style in [0, 2] {
        let dir = scratch(&format!("limiter-{style}"));
        let session = dir.join("song.phos");
        let map = Arc::new(TempoMap::constant(12_000));
        let mut tracks = song(2);
        tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
        let mut params = crate::fx::default_params(FxType::Limiter);
        recall(style, &mut params);
        params[PARAM_GAIN] = 12.0;
        tracks[0].fx_chain.push(FxInstance::new(FxType::Limiter, params));
        let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
        let live = render_all(tracks.clone(), &map, 2 * BAR);
        let mut frozen_tracks = tracks;
        frozen_tracks[0].frozen = Some(frozen);
        frozen_tracks[0].fx_chain.clear();
        let played = render_all(frozen_tracks, &map, 2 * BAR);
        assert!(live.iter().filter(|s| s.abs() > 0.01).count() > live.len() / 10, "style {style}: the song is mostly silence");
        let first = differs(&live, &played, &[]);
        assert_eq!(first, None, "style {style}: the frozen track left the live one at sample {first:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A synth through a vocoder, sung by another track muted as the setup
/// leaves a voice, freezes to what it played live, sample for sample: the
/// stem brings the voice with it, and the frozen synth plays the vocoder
/// baked in while the voice plays on muted.
#[test]
fn a_frozen_track_through_the_vocoder_plays_what_it_played_live() {
    let dir = scratch("vocoder");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
    let mut voice = tracks[0].clone();
    (voice.mixer_id, voice.name, voice.muted) = (Some(7), "voice".into(), true);
    voice.fx_chain.clear();
    // An octave over the synth, so every band the voice fills the synth
    // has something in to shape.
    for clip in &mut voice.clips {
        clip.notes.iter_mut().for_each(|n| n.note += 12);
    }
    tracks.push(voice);
    let dry = render_all(tracks.clone(), &map, 2 * BAR);
    let mut vocoder = FxInstance::new(FxType::Vocoder, crate::fx::default_params(FxType::Vocoder));
    vocoder.key = crate::sidechain::SlotKey { source: Some(7), pad: None, source_name: None };
    tracks[0].fx_chain.push(vocoder);
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    let live = render_all(tracks.clone(), &map, 2 * BAR);
    assert!(differs(&live, &dry, &[]).is_some(), "the vocoder changed nothing");
    let mut frozen_tracks = tracks;
    frozen_tracks[0].frozen = Some(frozen);
    frozen_tracks[0].fx_chain.clear();
    let played = render_all(frozen_tracks, &map, 2 * BAR);
    // A vocoder follows its voice's level, and this voice is a synth well
    // under a sung one's: the bar for "sounding" is lower than the others'.
    let loud = live.iter().filter(|s| s.abs() > 0.001).count();
    assert!(loud > live.len() / 10, "the song is mostly silence: {loud} of {} sound", live.len());
    let first = differs(&live, &played, &[]);
    assert_eq!(first, None, "the frozen track left the live one at sample {first:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An export that rings out: the song stops at its end and the frozen
/// track's delay rings on exactly as the live one does, rather than being
/// cut by the stop's fade.
#[test]
fn a_frozen_track_rings_out_in_an_export_as_it_did_live() {
    let dir = scratch("ring");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let tracks = song(2);
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    let span = Span { start: 0, end: 2 * BAR, tail: true };
    let live = render_span(tracks.clone(), &map, span);
    let mut frozen_tracks = tracks;
    frozen_tracks[0].frozen = Some(frozen);
    let played = render_span(frozen_tracks, &map, span);
    let song_frames = 2 * 4 * RATE as usize / 2 * 2;
    assert!(live.len() > song_frames + RATE as usize / 2, "the live song did not ring");
    // Half a second of ring after the song's end, sample for sample.
    let upto = song_frames + RATE as usize;
    let first = differs(&live[..upto], &played[..upto], &[]);
    assert_eq!(first, None, "the frozen ring left the live one at sample {first:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Through a loop: the frozen audio goes round on the very frame the
/// transport does — the audio player splits the block there — so every
/// pass is the first one, sample for sample, but for the fades at the
/// seam. The blocks do not divide a pass, so each wrap falls inside one.
/// (A live instrument goes round on a block's edge, so this is where
/// frozen audio is the more exact of the two.)
#[test]
fn a_frozen_track_goes_round_a_loop_exactly() {
    let dir = scratch("loop");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    tracks[0].sends = [0.0; phosphor_core::fx::MAX_RETURNS];
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    tracks[0].frozen = Some(frozen);

    let tracks = render::prepare(&tracks, Span { start: 0, end: 2 * BAR, tail: false });
    let mut engine = render::Engine::offline(RATE, render::BLOCK, 120.0, 1);
    engine.send(phosphor_core::mixer::MixerCommand::SetTempoMap(Arc::clone(&map)));
    let mut commands = crate::engine_build::song(&tracks, &map, &ChordMap::EMPTY, RATE);
    crate::engine_build::frozen(&tracks, &map, &ChordMap::EMPTY, &[], &mut commands);
    for command in commands {
        engine.send(command);
    }
    engine.apply_pending();
    engine.transport.set_loop_range(0, 2 * BAR);
    engine.transport.toggle_loop();
    engine.transport.play();
    // Two bars at 120 are four seconds; three passes, in blocks of 441.
    let pass = RATE as usize * 4;
    let mut played = Vec::new();
    while played.len() < pass * 3 * 2 {
        played.extend_from_slice(engine.block(441, &[]));
    }
    let loud = played[..pass * 2].iter().filter(|s| s.abs() > 0.01).count();
    assert!(loud > pass / 10, "the first pass is mostly silence");
    for k in 1..3 {
        let again = &played[k * pass * 2..(k + 1) * pass * 2];
        let first = differs(&played[..pass * 2], again, &[(0, FADE), (pass - FADE, pass)]);
        assert_eq!(first, None, "pass {} left the first at sample {first:?}", k + 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A compressor on `track` keyed off the track with mixer id `id`: the key
/// is the slot's.
pub(super) fn key_off(track: &mut TrackState, id: usize, pad: Option<phosphor_plugin::pad_tap::PadRange>) {
    let mut comp = FxInstance::new(FxType::Compressor, crate::fx::default_params(FxType::Compressor));
    comp.key = crate::sidechain::SlotKey { source: Some(id), pad, source_name: None };
    track.fx_chain.push(comp);
}

/// The stem is the track on its own at unity, and the track its key names,
/// muted.
#[test]
fn the_stem_is_the_track_alone_with_its_key() {
    let mut tracks = song(1);
    let mut kick = tracks[0].clone();
    kick.mixer_id = Some(7);
    kick.name = "kick".into();
    tracks.push(kick);
    key_off(&mut tracks[0], 7, None);
    tracks[0].group = Some(3);
    let map = TempoMap::constant(12_000);
    let stem = stem(&tracks, 0, (&map, &ChordMap::EMPTY));
    assert_eq!(stem.len(), 2);
    let (alone, key) = (&stem[0], &stem[1]);
    assert_eq!((alone.volume, alone.pan, alone.sends, alone.group), (1.0, 0.0, [0.0; phosphor_core::fx::MAX_RETURNS], None));
    assert_eq!(key.name, "kick");
    assert!(key.muted);
}

/// Two slots keyed off two tracks bring both into the stem, each once:
/// every slot hears its own key in the freeze as in the song.
#[test]
fn the_stem_brings_every_slot_s_key() {
    let mut tracks = song(1);
    for (id, name) in [(7, "kick"), (8, "voice")] {
        let mut key = tracks[0].clone();
        key.mixer_id = Some(id);
        key.name = name.into();
        tracks.push(key);
    }
    key_off(&mut tracks[0], 8, None);
    key_off(&mut tracks[0], 7, None);
    key_off(&mut tracks[0], 7, None);
    let map = TempoMap::constant(12_000);
    let stem = stem(&tracks, 0, (&map, &ChordMap::EMPTY));
    let names: Vec<&str> = stem.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["synth", "voice", "kick"]);
    assert!(stem[1..].iter().all(|t| t.muted));
}

/// **A key track that is frozen is left out of the stem**, as the song
/// leaves it out: live, a strip keyed off a frozen track keys off its own
/// sound, so its freeze must too — whether the key named the whole track
/// or one pad of it.
#[test]
fn a_frozen_key_track_is_left_out_of_the_stem() {
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(1);
    let mut kick = tracks[0].clone();
    kick.mixer_id = Some(7);
    kick.name = "kick".into();
    let pcm = Arc::new(SamplePcm { data: vec![0.0; 4], channels: 2, sample_rate: RATE as f32 });
    kick.frozen = Some(Frozen::new(PathBuf::from("kick.wav"), Some(pcm), Arc::clone(&map), None));
    tracks.push(kick);
    key_off(&mut tracks[0], 7, Some(phosphor_plugin::pad_tap::PadRange::note(36)));
    let stem = stem(&tracks, 0, (&map, &ChordMap::EMPTY));
    assert_eq!(stem.len(), 1, "the frozen key track was rendered live into the stem");
    // Out of date, it plays live in the song, and so in the stem.
    let faster = crate::state::ruler::set_tempo(&map, 0, 14_000);
    assert_eq!(super::stem(&tracks, 0, (&faster, &ChordMap::EMPTY)).len(), 2);
}

/// A track frozen on its own throws its chance for its seat in the song,
/// not for its place in the stem, so the freeze holds the notes it played.
#[test]
fn a_stem_keeps_the_tracks_seat_in_the_song() {
    let mut tracks = song(1);
    tracks.insert(0, tracks[0].clone());
    for track in &mut tracks {
        track.handle = Some(std::sync::Arc::new(phosphor_core::project::TrackHandle::new(0, track.kind)));
    }
    for (seat, track) in tracks.iter().enumerate() {
        track.take_seat(seat);
    }
    let span = Span { start: 0, end: BAR, tail: false };
    let prepared = crate::render::prepare(&stem(&tracks, 1, (&TempoMap::constant(12_000), &ChordMap::EMPTY)), span);
    assert_eq!(prepared[0].seat(0), 1, "the stem's track lost its seat");
    assert!(!std::sync::Arc::ptr_eq(prepared[0].handle.as_ref().unwrap(), tracks[1].handle.as_ref().unwrap()));
    // Headless, with no live engine to ask, the seat is the place in the list.
    assert_eq!(song(1)[0].seat(4), 4);
}

/// Audio rendered through other tempos plays live; a section edit does not
/// matter; missing audio plays live.
#[test]
fn frozen_audio_goes_out_of_date_with_the_tempo_not_the_sections() {
    let map = Arc::new(TempoMap::constant(12_000));
    let pcm = Arc::new(SamplePcm { data: vec![0.0; 4], channels: 2, sample_rate: RATE as f32 });
    let frozen = Frozen::new(PathBuf::from("x.wav"), Some(pcm), Arc::clone(&map), None);
    assert!(frozen.audio_for(&map, &ChordMap::EMPTY).is_ok());
    let named = crate::state::arrange::name_section(&map, 0, "intro");
    assert!(frozen.audio_for(&named, &ChordMap::EMPTY).is_ok(), "a section made the audio out of date");
    // At the top: this audio is two frames long, and only a change inside
    // it puts it out of date.
    let faster = crate::state::ruler::set_tempo(&map, 0, 14_000);
    assert_eq!(frozen.audio_for(&faster, &ChordMap::EMPTY).unwrap_err(), Live::OutOfDate);
    let gone = Frozen { pcm: None, ..frozen };
    assert_eq!(gone.audio_for(&map, &ChordMap::EMPTY).unwrap_err(), Live::Missing);
}

/// A save writes the audio a track names where it is not on disk — a Save
/// As, a file swept while undo still held it — and sweeps the files no
/// track names; a file the player put there is left alone.
#[test]
fn a_save_writes_what_is_missing_and_sweeps_what_is_not_named() {
    let dir = scratch("save");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(1);
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    std::fs::write(freeze_dir(&session).join("orphan.wav"), b"x").unwrap();
    std::fs::write(freeze_dir(&session).join("notes.txt"), b"mine").unwrap();
    tracks[0].frozen = Some(frozen);

    let swept = write_and_sweep(&session, tracks.iter_mut()).unwrap();
    assert_eq!(swept, 1, "the unnamed wav was not swept");
    assert!(freeze_dir(&session).join("notes.txt").is_file(), "a file that is not ours went");

    // Saved under another name: a copy in the new sidecar, named by it.
    let other = dir.join("other.phos");
    write_and_sweep(&other, tracks.iter_mut()).unwrap();
    let path = &tracks[0].frozen.as_ref().unwrap().path;
    assert_eq!(path, Path::new("other.samples/freeze/synth.wav"));
    assert!(dir.join(path).is_file());

    // Read back beside the session; not there, it plays live.
    let mut wavs = crate::sampler::wav::WavCache::new();
    assert!(load(&dir, path, (&map, None), &mut wavs).pcm.is_some());
    assert!(load(&dir, Path::new("gone.wav"), (&map, None), &mut wavs).pcm.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A cancelled freeze writes nothing.
#[test]
fn a_cancelled_freeze_writes_nothing() {
    let dir = scratch("cancel");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let progress = Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let outcome = Job::new(&song(4), 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&progress);
    assert_eq!(outcome.unwrap_err(), "freeze cancelled \u{00b7} nothing written");
    let left = std::fs::read_dir(freeze_dir(&session)).map(|d| d.count()).unwrap_or(0);
    assert_eq!(left, 0, "a cancelled freeze left a file behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A song with a group and a frozen track in it renders the same samples on
/// any number of threads: the group's inserts run beside the other strips,
/// and the frozen region is read in the same order whatever runs it.
#[test]
fn a_group_and_a_frozen_track_render_the_same_on_any_number_of_threads() {
    let dir = scratch("threads");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(2);
    let mut second = tracks[0].clone();
    second.mixer_id = Some(1);
    second.name = "synth2".into();
    second.synth_params[0] = 1.0 - second.synth_params[0];
    tracks.insert(1, second);
    let mut group = TrackState::new("group 1", 0, false, TrackKind::Group, Vec::new());
    group.mixer_id = Some(9);
    group.volume = 0.7;
    group.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    tracks[0].group = Some(9);
    tracks[1].group = Some(9);
    tracks.insert(0, group);
    let frozen = Job::new(&tracks, 1, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    tracks[1].frozen = Some(frozen);

    let song = Song { tracks, tempo: Arc::clone(&map), chords: Arc::default() };
    let render_on = |threads: usize| {
        let mut out = Vec::new();
        render::render(&song, Span { start: 0, end: 2 * BAR, tail: false }, RATE, threads, &Progress::default(), |block| {
            out.extend_from_slice(block);
            Ok(())
        })
        .expect("the render finishes");
        out
    };
    let one = render_on(1);
    assert!(one.iter().filter(|s| s.abs() > 0.01).count() > one.len() / 20, "the song is mostly silence");
    for threads in [2, 3, 4, 8] {
        let again = render_on(threads);
        assert_eq!(differs(&one, &again, &[]), None, "{threads} threads rendered another song");
        assert_eq!(again.len(), one.len());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A freeze reaches as far as anything could play: music past the end mark
/// is in it, since a loop or a jump can still get there.
#[test]
fn a_freeze_reaches_past_the_end_mark_to_the_music() {
    let dir = scratch("reach");
    let session = dir.join("song.phos");
    let map = TempoMap::constant(12_000);
    let map = Arc::new(map.clone().with_sections(Vec::new(), Some(BAR)));
    let job = Job::new(&song(2), 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap();
    assert_eq!(job.span.end, 2 * BAR, "the freeze stopped at the end mark");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A track that hears the chord track records the chords it was rendered
/// through, even none — and chords added since make its audio out of date.
#[test]
fn a_freeze_that_heard_the_chords_goes_out_of_date_when_they_change() {
    use crate::freeze::{Followed, Live};
    let map = Arc::new(TempoMap::default());
    let pcm = Arc::new(phosphor_plugin::sample::SamplePcm { data: vec![0.0; 64], channels: 2, sample_rate: 48_000.0 });
    let none = Followed::of(ChordTrack::default());
    let frozen = Frozen::new(PathBuf::from("x.wav"), Some(pcm), Arc::clone(&map), Some(none));
    assert!(frozen.audio_for(&map, &ChordMap::EMPTY).is_ok());
    let later = ChordTrack::new(vec![crate::chords::ChordPoint { tick: 0, chord: crate::chords::parse("Cm7").unwrap() }]);
    assert_eq!(frozen.audio_for(&map, &later.to_engine()).unwrap_err(), Live::ChordsChanged);
    // A track that never heard them does not care.
    let deaf = Frozen { chords: None, ..frozen };
    assert!(deaf.audio_for(&map, &later.to_engine()).is_ok());
}

/// A tempo change after the frozen track has rung out leaves its audio in
/// date — even with the song going on for bars after it; one while it
/// sounds does not.
#[test]
fn only_a_tempo_change_inside_the_frozen_audio_makes_it_stale() {
    let dir = scratch("span");
    let session = dir.join("song.phos");
    let map = Arc::new(TempoMap::constant(12_000));
    let mut tracks = song(1);
    // A second track playing on to bar 40: the freeze renders that far.
    let mut other = tracks[0].clone();
    other.mixer_id = Some(1);
    other.clips = vec![Clip::of_notes(39 * BAR, BAR, other.clips[0].notes.clone())];
    tracks.insert(1, other);
    let frozen = Job::new(&tracks, 0, (&map, &ChordTrack::default(), &Arc::default()), RATE, &session).unwrap().run(&Progress::default()).unwrap();
    let at = |tick: i64| {
        TempoMap::new(
            vec![
                phosphor_core::tempo_map::TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                phosphor_core::tempo_map::TempoPoint { tick, centibpm: 9_000, ramp: false },
            ],
            map.meters().to_vec(),
        )
    };
    assert!(frozen.timed_by(&at(20 * BAR)), "a change long after the track rang out made it stale");
    assert!(!frozen.timed_by(&at(BAR / 2)), "a change inside the audio left it in date");
    let _ = std::fs::remove_dir_all(&dir);
}
