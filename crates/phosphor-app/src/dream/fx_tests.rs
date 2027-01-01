//! A Dream layer's own effects, sends and hold, as a song keeps and
//! renders them: what a layer plays through its effects is what its synth
//! plays through the same effects on a track of its own, a layer's send is
//! a track's send, and a library written before any of it opens unchanged.

use super::snapshot::retell;
use super::tests::{dream_track, factory_layer, plain, render, with_notes};
use super::*;
use crate::state::{initial_tracks, FxInstance, FxType};
use phosphor_core::fx::ReturnSlot;

/// A Dream library as v0.3.185 wrote it: one bank, a two-layer split, a
/// hardware layer — every field those versions knew.
const OLD_LIBRARY: &str = r#"{
  "version": 1,
  "banks": [
    {
      "id": "00aa11bb22cc33dd",
      "name": "Live set",
      "patches": [
        {
          "id": "0123456789abcdef",
          "name": "Split",
          "layers": [
            {
              "source": { "kind": "sound", "instrument": "juno60", "params": [0.5, 0.25, 0.75] },
              "zone": { "low": 0, "high": 47, "shift": 12 },
              "mix": { "db": -3, "pan": -20, "pedal": false }
            },
            {
              "source": { "kind": "external", "port": "IAC Bus 1", "channel": 2 },
              "zone": { "low": 48, "high": 127, "vel_low": 40 },
              "mix": { "muted": true }
            }
          ]
        }
      ]
    }
  ]
}"#;

/// Nothing lost: the old library opens with every patch as it was, its
/// layers dry, holding nothing, sending nowhere — and writing it back
/// changes none of what it said.
#[test]
fn a_library_from_before_opens_unchanged() {
    let dir = crate::paths::ScratchDir::new("phosphor-dream-old-library");
    let path = dir.join("dream.json");
    std::fs::write(&path, OLD_LIBRARY).unwrap();
    let mut lib = library::Library::load(Some(path.clone()));
    let patch = lib.patch("0123456789abcdef").expect("the old patch is gone").clone();
    assert_eq!(patch.layers.len(), 2);
    assert!(patch.layers.iter().all(|l| l.fx.is_empty() && l.sends.is_empty() && !l.mix.hold));
    assert_eq!(patch.layers[0].zone.high, 47);
    assert_eq!(patch.layers[0].mix.db, -3);
    assert!(patch.layers[1].mix.muted);
    // A save of anything writes the old patch back as it was read.
    lib.edit(|banks| banks.push(library::Bank::new("another")));
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let old: serde_json::Value = serde_json::from_str(OLD_LIBRARY).unwrap();
    assert_eq!(written["banks"][0], old["banks"][0], "the old bank came back changed");
}

/// A field a newer Phosphor writes on a patch or a layer — unknown here —
/// comes back from an edit here as it was written.
#[test]
fn a_newer_builds_fields_survive_an_edit() {
    let json = r#"{"id":"abc","name":"Pad","future_patch":{"x":1},"layers":[{"source":{"kind":"external"},"zone":{"low":0,"high":127},"mix":{},"glide":[2,3]}]}"#;
    let mut patch: Patch = serde_json::from_str(json).unwrap();
    patch.name = "Warm pad".into();
    patch.layers[0].mix.db = -3;
    let back: serde_json::Value = serde_json::to_value(&patch).unwrap();
    assert_eq!(back["future_patch"], serde_json::json!({"x": 1}));
    assert_eq!(back["layers"][0]["glide"], serde_json::json!([2, 3]));
    assert_eq!(back["name"], "Warm pad");
}

/// The new fields are written, and read back the same.
#[test]
fn effects_sends_and_hold_round_trip() {
    let mut layer = factory_layer(InstrumentType::Juno60, 2);
    fx::add(&mut layer, FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb))).unwrap();
    layer.fx[0].bypass = true;
    fx::set_send(&mut layer, 1, 0.4);
    layer.mix.hold = true;
    let json = serde_json::to_string(&layer).unwrap();
    assert!(json.contains("\"hold\":true") && json.contains("\"sends\":[0.0,0.4]") && json.contains("reverb"), "{json}");
    let back: Layer = serde_json::from_str(&json).unwrap();
    assert_eq!(back, layer);
}

/// A layer's effects are its synth's on a track with the same chain: the
/// render of the one is the render of the other, to the sample.
#[test]
fn a_layer_through_its_effects_renders_as_a_track_would() {
    let mut layer = factory_layer(InstrumentType::Juno60, 4);
    let mut delay = FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay));
    delay.params[0] = 120.0;
    fx::add(&mut layer, delay.clone()).unwrap();
    fx::add(&mut layer, FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq))).unwrap();
    let mut patch = Patch::new("wet");
    patch.layers = vec![layer.clone()];
    let dream = render(vec![with_notes(dream_track(Some(patch)), 0, &[60, 64])]);
    let mut track = plain(InstrumentType::Juno60, 4);
    track.fx_chain = layer.fx.clone();
    let alone = render(vec![with_notes(track, 0, &[60, 64])]);
    assert_eq!(dream.len(), alone.len());
    assert!(alone.iter().any(|s| s.abs() > 0.01), "nothing sounded");
    let worst = dream.iter().zip(&alone).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "the layer rendered {worst} away from its synth on a track");
}

/// A layer's send lines up with its dry sound to the sample when the mix
/// holds the track back: for a pitch shifter on another track, and for a
/// delaying insert on the Dream track itself. The track's own send, taken
/// after its inserts and its line, is where the dry sound is; a layer's
/// send into the same return must land on the very same samples.
#[test]
fn a_layer_send_keeps_time_with_the_dry_sound() {
    let song = |layer_send: f32, track_send: f32, own_insert: Option<FxType>| {
        let mut layer = factory_layer(InstrumentType::Juno60, 4);
        // Into B, the delay: its echoes stand out of the dry sound.
        fx::set_send(&mut layer, 1, layer_send);
        let mut patch = Patch::new("sent");
        patch.layers = vec![layer];
        let mut dream = with_notes(dream_track(Some(patch)), 0, &[60]);
        dream.set_send(ReturnSlot::at(1), track_send);
        if let Some(fx) = own_insert {
            dream.fx_chain = vec![FxInstance::new(fx, crate::fx::default_params(fx))];
        }
        // Another track, silent, through a pitch shifter: the whole mix is
        // held back for it.
        let mut shifted = with_notes(plain(InstrumentType::Juno60, 4), 1, &[]);
        shifted.fx_chain = vec![FxInstance::new(FxType::PitchShifter, crate::fx::default_params(FxType::PitchShifter))];
        let mut tracks = vec![dream, shifted];
        tracks.extend(initial_tracks());
        retell(&mut tracks);
        render(tracks)
    };
    for own in [None, Some(FxType::Limiter)] {
        let (layer, track) = (song(0.5, 0.0, own), song(0.0, 0.5, own));
        let dry = song(0.0, 0.0, own);
        let apart = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(apart(&track, &dry) > 1e-3, "{own:?}: the return added nothing, so this proves nothing");
        let worst = layer.iter().zip(&track).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "{own:?}: the layer's send is {worst} away from the dry sound's");
    }
}

/// A layer's send into B is its synth's send into B from a track of its
/// own: the same reverb in the render, by the return's letter.
#[test]
fn a_layer_send_renders_as_a_track_send_would() {
    let with_returns = |track| {
        let mut tracks = vec![track];
        tracks.extend(initial_tracks());
        retell(&mut tracks);
        tracks
    };
    let mut layer = factory_layer(InstrumentType::Juno60, 4);
    fx::set_send(&mut layer, 1, 0.5);
    let mut patch = Patch::new("sent");
    patch.layers = vec![layer];
    let dream = render(with_returns(with_notes(dream_track(Some(patch)), 0, &[60])));
    let mut track = plain(InstrumentType::Juno60, 4);
    track.set_send(ReturnSlot::at(1), 0.5);
    let alone = render(with_returns(with_notes(track, 0, &[60])));
    let dry = render(with_returns(with_notes(plain(InstrumentType::Juno60, 4), 0, &[60])));
    let energy = |v: &[f32]| v.iter().map(|s| s * s).sum::<f32>();
    assert!(energy(&alone) > energy(&dry) * 1.05, "the return added nothing, so this proves nothing");
    let worst = dream.iter().zip(&alone).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-4, "the layer's send rendered {worst} away from the track's");
}
