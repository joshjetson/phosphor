//! A compressor keyed off one pad of a drum kit, through the whole render:
//! a held bass ducks when the kick hits and not when the snare does. Keyed
//! off the whole kit instead, the snare ducks it too — the difference a
//! pad key exists for. And a song saved with a pad key opens with it.

use std::sync::Arc;

use phosphor_app::render::{self, Progress, Song, Span};
use phosphor_app::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType, TrackState};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;
use phosphor_dsp::fx::compressor::{
    PARAM_ATTACK_MS, PARAM_AUTO_MAKEUP, PARAM_KNEE_DB, PARAM_MAKEUP_DB, PARAM_RATIO, PARAM_RELEASE_MS, PARAM_THRESHOLD_DB,
};
use phosphor_plugin::pad_tap::PadRange;

const RATE: u32 = 48_000;
const PPQ: i64 = phosphor_core::transport::Transport::PPQ;
const BAR: i64 = 4 * PPQ;
/// Frames in one beat at 120.
const BEAT: usize = RATE as usize / 2;
const KICK: u8 = 36;
const SNARE: u8 = 38;

/// A muted 808 playing a kick on the first beat of bar 2 and a snare on its
/// third, and a bass held over both bars through a hard compressor keyed
/// off `key`: the drum track, and the pad of it.
fn song(key: Option<Option<PadRange>>, ratio: f32) -> Song {
    let mut drums = TrackState::new("Drums", 0, false, TrackKind::Instrument, Vec::new());
    drums.mixer_id = Some(0);
    drums.instrument_type = Some(InstrumentType::DrumRack);
    drums.synth_params = phosphor_app::preset::defaults(InstrumentType::DrumRack);
    drums.muted = true;
    drums.clips = vec![Clip::of_notes(
        BAR,
        BAR,
        vec![NoteSnapshot::new(KICK, 110, 0, PPQ / 2), NoteSnapshot::new(SNARE, 110, 2 * PPQ, PPQ / 2)],
    )];

    let mut bass = TrackState::new("Bass", 1, false, TrackKind::Instrument, Vec::new());
    bass.mixer_id = Some(1);
    bass.instrument_type = Some(InstrumentType::Synth);
    bass.synth_params = phosphor_app::preset::defaults(InstrumentType::Synth);
    // Held: how much it is ducked is measured against the same bass at 1:1,
    // so its own envelope cancels out.
    bass.clips = vec![Clip::of_notes(0, 2 * BAR, vec![NoteSnapshot::new(45, 110, 0, 2 * BAR)])];
    let mut comp = phosphor_app::fx::default_params(FxType::Compressor);
    comp[PARAM_THRESHOLD_DB] = -30.0;
    comp[PARAM_RATIO] = ratio;
    comp[PARAM_KNEE_DB] = 0.0;
    comp[PARAM_ATTACK_MS] = 0.5;
    comp[PARAM_RELEASE_MS] = 40.0;
    comp[PARAM_AUTO_MAKEUP] = 0.0;
    comp[PARAM_MAKEUP_DB] = 0.0;
    bass.fx_chain = vec![FxInstance::new(FxType::Compressor, comp)];
    // The key is the compressor slot's own.
    if let Some(pad) = key {
        bass.fx_chain[0].key = phosphor_app::sidechain::SlotKey { source: Some(0), pad, source_name: None };
    }

    let mut tracks = vec![drums, bass];
    tracks.extend(initial_tracks());
    Song { tracks, tempo: Arc::new(phosphor_core::tempo_map::TempoMap::constant(12_000)), chords: Arc::default() }
}

fn render(song: &Song) -> Vec<f32> {
    let mut out = Vec::new();
    render::render(song, Span { start: 0, end: 2 * BAR, tail: false }, RATE, 1, &Progress::default(), |block| {
        out.extend_from_slice(block);
        Ok(())
    })
    .expect("the render finishes");
    out
}

/// The left channel's level, in dB, over the 20–120 ms after beat `beat`
/// of bar 2: where a kick's ducking is deepest.
fn after(out: &[f32], beat: usize) -> f32 {
    let from = 4 * BEAT + beat * BEAT + RATE as usize / 50;
    let to = from + RATE as usize / 10;
    let left: Vec<f32> = out[from * 2..to * 2].iter().step_by(2).copied().collect();
    let rms = (left.iter().map(|s| s * s).sum::<f32>() / left.len() as f32).sqrt();
    20.0 * rms.max(1.0e-9).log10()
}

/// **The bass ducks for the kick and not for the snare.**
#[test]
fn a_bass_keyed_off_the_kick_pad_ducks_for_the_kick_only() {
    // The bass as it is, the compressor at 1:1.
    let plain = render(&song(Some(Some(PadRange::note(KICK))), 0.0));
    let (plain_kick, plain_snare) = (after(&plain, 0), after(&plain, 2));
    assert!(plain_kick > -60.0 && plain_snare > -60.0, "the bass is silent: {plain_kick} {plain_snare}");

    let pad = render(&song(Some(Some(PadRange::note(KICK))), 100.0));
    let (kick, snare) = (after(&pad, 0), after(&pad, 2));
    assert!(kick < plain_kick - 6.0, "the kick did not duck the bass: {kick:.1} dB against {plain_kick:.1}");
    assert!((snare - plain_snare).abs() < 1.0, "the snare ducked a bass keyed off the kick: {snare:.1} against {plain_snare:.1}");

    // Keyed off the whole kit, the snare ducks it as well.
    let whole = render(&song(Some(None), 100.0));
    let whole_snare = after(&whole, 2);
    assert!(whole_snare < plain_snare - 3.0, "a whole-kit key missed the snare: {whole_snare:.1} against {plain_snare:.1}");
}

/// A pad key is saved with the song and comes back from it, and a song
/// with no pad key writes nothing new.
#[test]
fn a_pad_key_is_saved_and_opened() {
    let song = song(Some(Some(PadRange::note(KICK))), 100.0);
    let transport = phosphor_core::transport::Transport::new(120.0);
    let nav = phosphor_app::state::NavState::new(song.tracks.clone());
    let file = phosphor_app::session::snapshot(&nav, &transport);
    // Written on the slot it belongs to, not on the track.
    assert_eq!(file.tracks[1].fx[0].key_track, Some(0));
    assert_eq!(file.tracks[1].fx[0].key_pad, Some([KICK, KICK]));
    assert_eq!(file.tracks[1].key_track, None);
    let keys = phosphor_app::session_load::resolve_keys(&file, &[Some(10), Some(11)]);
    let kick = phosphor_app::session_load::LoadedKey { track_id: 11, slot: 0, key_id: 10, pad: Some(PadRange::note(KICK)) };
    assert_eq!(keys, vec![kick]);

    let whole = phosphor_app::state::NavState::new(self::song(Some(None), 100.0).tracks);
    let file = phosphor_app::session::snapshot(&whole, &transport);
    assert_eq!(file.tracks[1].fx[0].key_pad, None, "a whole-track key wrote a pad");
}

/// **A song saved while a track had one key opens with that key on every
/// slot that listens to one**, so it renders sample for sample as it did:
/// the old file's track-level key, moved where an old save put it.
#[test]
fn an_old_song_s_track_key_becomes_its_compressors_keys() {
    let mut keyed = song(Some(Some(PadRange::note(KICK))), 100.0);
    // A second compressor and an EQ on the bass: the old key reached both
    // compressors, and the EQ never listened.
    let second = keyed.tracks[1].fx_chain[0].clone();
    keyed.tracks[1].fx_chain.push(FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq)));
    keyed.tracks[1].fx_chain.push(second);
    let transport = phosphor_core::transport::Transport::new(120.0);
    let mut file = phosphor_app::session::snapshot(&phosphor_app::state::NavState::new(keyed.tracks.clone()), &transport);
    // As a save from before keys were the slots' wrote it.
    for fx in &mut file.tracks[1].fx {
        fx.key_track = None;
        fx.key_pad = None;
    }
    file.tracks[1].key_track = Some(0);
    file.tracks[1].key_pad = Some([KICK, KICK]);
    let keys = phosphor_app::session_load::resolve_keys(&file, &[Some(0), Some(1)]);
    let slots: Vec<usize> = keys.iter().map(|k| k.slot).collect();
    assert_eq!(slots, [0, 2], "the old key did not reach exactly the compressors");
    assert!(keys.iter().all(|k| k.key_id == 0 && k.pad == Some(PadRange::note(KICK))));

    // Opened, it renders exactly as the song it was saved from.
    let restored = phosphor_app::session_load::restore(&file, std::path::Path::new("."));
    let reopened = Song {
        tracks: phosphor_app::session_load::song_tracks(&file, restored),
        tempo: Arc::clone(&keyed.tempo),
        chords: Arc::default(),
    };
    let (before, after) = (render(&keyed), render(&reopened));
    assert_eq!(before.len(), after.len());
    assert!(before.iter().zip(&after).all(|(a, b)| a.to_bits() == b.to_bits()), "the reopened old song sounds different");
}
