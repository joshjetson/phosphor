//! The Dream Synth's patches: how they are written, how a song keeps them,
//! and that what a song renders is what its layers would play alone.

use std::sync::Arc;

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::dream::Field;
use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;

use super::library::{Bank, Library};
use super::snapshot::{params, set_value, value, DreamTrack, Link};
use super::*;
use crate::render::{Progress, Song, Span};
use crate::state::{Clip, NavState, TrackState};

/// A layer playing factory patch `index` of `instrument`.
pub(crate) fn factory_layer(instrument: InstrumentType, index: usize) -> Layer {
    let sound = crate::factory::sound(instrument, index).unwrap();
    Layer::new(Source::Sound(Sound::new(instrument, sound.params, SoundRef::factory(instrument, index)).unwrap()))
}

/// The owner's split: Juno-106 bass under C3, CS-80 brass from C3 an
/// octave up.
pub(crate) fn split() -> Patch {
    let mut bass = factory_layer(InstrumentType::Juno106, 3);
    set_value(&mut bass, Field::High, 47);
    let mut brass = factory_layer(InstrumentType::Cs80, 0);
    set_value(&mut brass, Field::Low, 48);
    set_value(&mut brass, Field::Shift, 12);
    let mut patch = Patch::new("Split");
    patch.layers = vec![bass, brass];
    patch
}

/// The file spelling: a layer at its defaults writes only its sound.
#[test]
fn a_default_layer_writes_only_its_sound() {
    let layer = Layer::new(Source::External(crate::midi_out::External::default()));
    let json = serde_json::to_string(&layer).unwrap();
    assert_eq!(json, r#"{"source":{"kind":"external"},"zone":{"low":0,"high":127},"mix":{}}"#);
    let back: Layer = serde_json::from_str(&json).unwrap();
    assert_eq!(back, layer);
    let patch = split();
    let back: Patch = serde_json::from_str(&serde_json::to_string(&patch).unwrap()).unwrap();
    assert_eq!(back, patch);
}

/// A sound copied into a layer plays its panel back whole, selectors and
/// all, and names itself after where it came from.
#[test]
fn a_copied_sound_plays_its_panel_back() {
    let layer = factory_layer(InstrumentType::Juno60, 5);
    let Source::Sound(sound) = &layer.source else { panic!() };
    assert_eq!(sound.panel(InstrumentType::Juno60), crate::factory::sound(InstrumentType::Juno60, 5).unwrap().params);
    assert!(layer.label().starts_with("Juno-60 \u{b7} "), "{}", layer.label());
    assert!(Sound::new(InstrumentType::Sampler, Vec::new(), None).is_none(), "a sampler cannot be a layer");
    assert!(Sound::new(InstrumentType::Dream, Vec::new(), None).is_none(), "a dream inside a dream");
}

/// The host's block says what the layers say, and the empty slots sit at
/// the defaults.
#[test]
fn the_host_block_follows_the_patch() {
    let block = params(Some(&split()), &[]);
    let read = |layer, field: Field| field.decode(block[phosphor_core::dream::index(layer, field)]);
    assert_eq!(read(0, Field::High), 47);
    assert_eq!(read(1, Field::Low), 48);
    assert_eq!(read(1, Field::Shift), 12);
    assert_eq!(read(2, Field::High), 127);
    assert_eq!(params(None, &[]), phosphor_core::dream::defaults().to_vec());
    assert_eq!(block.len(), crate::preset::defaults(InstrumentType::Dream).len());
}

/// A zone's edges never cross: one pushed past the other takes it along.
#[test]
fn zone_edges_never_cross() {
    let mut layer = factory_layer(InstrumentType::Rhodes, 0);
    set_value(&mut layer, Field::High, 40);
    set_value(&mut layer, Field::Low, 60);
    assert_eq!((value(&layer, Field::Low), value(&layer, Field::High)), (60, 60));
    set_value(&mut layer, Field::VelHigh, 0);
    assert_eq!((value(&layer, Field::VelLow), value(&layer, Field::VelHigh)), (1, 1));
    set_value(&mut layer, Field::Shift, 99);
    assert_eq!(value(&layer, Field::Shift), Field::Shift.range().1);
}

/// In step, newer, gone: what a song's copy is against the library.
#[test]
fn a_songs_copy_knows_where_it_stands() {
    let patch = split();
    let mut lib = Library::load(None);
    let track = DreamTrack::on("Live set", patch.clone());
    assert_eq!(track.link(&lib), Link::Gone);
    lib.edit(|banks| {
        banks.push(Bank::new("Live set"));
        banks[0].patches.push(patch.clone());
    });
    assert_eq!(track.link(&lib), Link::InStep);
    let mut changed = patch.clone();
    changed.layers.pop();
    lib.edit(|banks| library::replace(banks, &changed));
    assert_eq!(track.link(&lib), Link::Newer);
    assert_eq!(DreamTrack::default().link(&lib), Link::Empty);
}

pub(super) fn dream_track(patch: Option<Patch>) -> TrackState {
    let mut t = TrackState::new("dream", 0, false, TrackKind::Instrument, Vec::new());
    t.instrument_type = Some(InstrumentType::Dream);
    t.dream = Some(Box::new(DreamTrack { bank: "Live set".into(), patch }));
    t.synth_params = t.dream_track().unwrap().params(&[]);
    t
}

/// A song keeps its copy: saved, opened, the same patch and the controls
/// worked out from it — and they are not written twice.
#[test]
fn a_song_keeps_its_copy_of_the_patch() {
    let patch = split();
    let nav = NavState::new(vec![dream_track(Some(patch.clone()))]);
    let file = crate::session::snapshot(&nav, &phosphor_core::transport::Transport::new(120.0));
    let json = crate::session::to_json(&file).unwrap();
    let back: crate::session::SessionFile = serde_json::from_str(&json).unwrap();
    let dream = back.tracks.iter().find(|t| t.instrument_type == "dream").expect("the dream track was saved");
    assert!(dream.synth_params.is_empty(), "the controls were saved beside the patch");
    let restored = crate::session_load::restore(&back, std::path::Path::new("."));
    let track = restored.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Dream)).unwrap();
    assert_eq!(track.dream_track().unwrap().patch.as_ref(), Some(&patch));
    assert_eq!(track.synth_params, params(Some(&patch), &[]));
}

/// A song with no Dream track — every song before it existed — saves,
/// opens and saves again to the same bytes, with no word of it.
#[test]
fn an_old_song_saves_back_byte_for_byte() {
    let transport = phosphor_core::transport::Transport::new(120.0);
    let mut juno = plain(InstrumentType::Juno106, 7);
    juno.clips = with_notes(plain(InstrumentType::Juno106, 7), 0, &[60, 64]).clips;
    let first = crate::session::to_json(&crate::session::snapshot(&NavState::new(vec![juno]), &transport)).unwrap();
    assert!(!first.contains("dream"), "an old song learned a word");
    let file: crate::session::SessionFile = serde_json::from_str(&first).unwrap();
    let restored = crate::session_load::restore(&file, std::path::Path::new("."));
    let again = crate::session::to_json(&crate::session::snapshot(&NavState::new(restored.tracks), &transport)).unwrap();
    assert_eq!(first, again);
}

const RATE: u32 = 48_000;
const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

pub(super) fn render(tracks: Vec<TrackState>) -> Vec<f32> {
    let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
    let mut out = Vec::new();
    crate::render::render(&song, Span { start: 0, end: BAR, tail: false }, RATE, 1, &Progress::default(), |block| {
        out.extend_from_slice(block);
        Ok(())
    })
    .expect("the render finishes");
    out
}

pub(super) fn with_notes(mut track: TrackState, id: usize, notes: &[u8]) -> TrackState {
    track.mixer_id = Some(id);
    track.clips = vec![Clip::of_notes(0, BAR, notes.iter().map(|&n| NoteSnapshot::new(n, 100, 0, BAR / 2)).collect())];
    track
}

pub(super) fn plain(instrument: InstrumentType, index: usize) -> TrackState {
    let mut t = TrackState::new("plain", 0, false, TrackKind::Instrument, Vec::new());
    t.instrument_type = Some(instrument);
    t.synth_params = crate::factory::sound(instrument, index).unwrap().params;
    t
}

/// What the song renders: a split on one Dream track is the two synths on
/// tracks of their own, each playing its own hand — the bass where it was
/// played, the brass an octave up. To the sample.
#[test]
fn a_split_renders_as_its_two_synths_would() {
    let chord = [40, 43, 60, 64];
    let dream = render(vec![with_notes(dream_track(Some(split())), 0, &chord)]);
    let apart = render(vec![
        with_notes(plain(InstrumentType::Juno106, 3), 0, &[40, 43]),
        with_notes(plain(InstrumentType::Cs80, 0), 1, &[72, 76]),
    ]);
    assert_eq!(dream.len(), apart.len());
    let peak = apart.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.01, "nothing sounded");
    let worst = dream.iter().zip(&apart).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "the split rendered {worst} away from its synths");
}

/// A Dream track with no patch yet renders silence, never a crash.
#[test]
fn an_empty_dream_renders_silence() {
    let out = render(vec![with_notes(dream_track(None), 0, &[60])]);
    assert!(out.iter().all(|s| *s == 0.0));
}
