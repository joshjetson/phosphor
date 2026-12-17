use super::panel::{self, Row};
use super::session::{from_session, target_from_key, target_key, to_session};
use super::*;
use crate::state::FxInstance;
use phosphor_core::project::TrackKind;

fn synth_track() -> TrackState {
    let mut track = TrackState::new("synth", 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    track
}

fn cutoff() -> Target {
    Target::Instrument(phosphor_dsp::synth::P_CUTOFF)
}

#[test]
fn eight_places_and_no_more_one_to_a_control() {
    let mut lfos = Lfos::default();
    for n in 0..MAX_LFOS {
        assert_eq!(lfos.add(Lfo::new(Target::Instrument(n), 1)), Some(n));
    }
    assert!(lfos.is_full());
    assert_eq!(lfos.add(Lfo::new(Target::Pan, 1)), None);
    assert_eq!(lfos.slot_of(Target::Instrument(3)), Some(3));
    assert!(lfos.remove(3).is_some());
    assert_eq!(lfos.add(Lfo::new(Target::Pan, 1)), Some(3), "a freed place is used again");
    assert_eq!(lfos.len(), MAX_LFOS);
}

#[test]
fn an_lfo_follows_its_effect_on_the_screen_as_in_the_engine() {
    let mut lfos = Lfos::default();
    let on = |slot| Target::Effect { slot, param: 1 };
    lfos.add(Lfo::new(on(1), 1));
    lfos.add(Lfo::new(Target::Pan, 1));
    lfos.follow(ChainEdit::Insert(0));
    assert_eq!(lfos.get(0).map(|l| l.target), Some(on(2)));
    lfos.follow(ChainEdit::Remove(2));
    assert_eq!(lfos.get(0), None, "its effect went, and so did it");
    assert_eq!(lfos.get(1).map(|l| l.target), Some(Target::Pan));
}

#[test]
fn a_knob_carries_one_and_a_switch_is_refused() {
    let mut track = synth_track();
    assert_eq!(taper(&track, cutoff()), Ok(Taper::Linear { min: 0.0, max: 1.0 }));
    assert_eq!(taper(&track, Target::Instrument(phosphor_dsp::synth::P_PATCH)), Err(Refusal::Switch));
    assert_eq!(taper(&track, Target::Instrument(10_000)), Err(Refusal::Switch), "no such control");

    let eq = FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq));
    let reverb = FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb));
    track.fx_chain = vec![eq, reverb];
    let fx = |slot, param| taper(&track, Target::Effect { slot, param });
    assert_eq!(fx(0, 0), Err(Refusal::Switch), "a band's type is a list");
    assert!(matches!(fx(0, 1), Ok(Taper::Log { .. })), "a frequency travels by ratio");
    assert!(matches!(fx(0, 2), Ok(Taper::Linear { .. })), "a gain travels evenly");
    assert!(matches!(fx(0, 3), Ok(Taper::Log { .. })), "Q travels by ratio");
    assert_eq!(fx(0, 4), Err(Refusal::Switch), "a slope is a list");
    assert_eq!(fx(1, phosphor_dsp::fx::reverb::PARAM_ALGORITHM), Err(Refusal::Switch));
    assert!(matches!(fx(1, phosphor_dsp::fx::reverb::PARAM_SIZE), Ok(Taper::Linear { .. })));
    assert!(matches!(fx(1, phosphor_dsp::fx::reverb::PARAM_DECAY_S), Ok(Taper::Log { .. })));
    assert_eq!(fx(5, 0), Err(Refusal::Switch), "no effect there");

    for strip in [Target::Volume, Target::Pan, Target::Send(SendSlot::A)] {
        assert!(taper(&track, strip).is_ok());
    }
    let bus = TrackState::new("rvb", 0, false, TrackKind::SendA, Vec::new());
    assert!(!takes_lfos(&bus));
    assert!(takes_lfos(&track));
}

#[test]
fn the_fader_swings_in_decibels_round_its_own_setting() {
    let track = synth_track();
    let taper = taper(&track, Target::Volume).unwrap();
    let at = taper.position(track.volume);
    assert!((taper.value(at) - track.volume).abs() < 1e-5, "the setting reads back");
    assert!((taper.value(1.0) - phosphor_core::project::TrackConfig::MAX_VOLUME).abs() < 1e-4, "the top is the fader's top");
}

#[test]
fn names_are_the_players_words() {
    let mut track = synth_track();
    assert_eq!(name(&track, cutoff()), "cutoff");
    track.fx_chain = vec![
        FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq)),
        FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb)),
    ];
    assert_eq!(name(&track, Target::Effect { slot: 0, param: 13 }), "eq 3freq");
    assert_eq!(name(&track, Target::Effect { slot: 1, param: phosphor_dsp::fx::reverb::PARAM_MIX }), "rvb mix");
    assert_eq!(name(&track, Target::Send(SendSlot::B)), "send b");
}

#[test]
fn every_target_survives_its_own_words() {
    let all = [
        Target::Instrument(31),
        Target::Effect { slot: 2, param: 11 },
        Target::Volume,
        Target::Pan,
        Target::Send(SendSlot::A),
        Target::Send(SendSlot::B),
    ];
    for target in all {
        assert_eq!(target_from_key(&target_key(target)), Some(target), "{}", target_key(target));
    }
    assert_eq!(target_key(Target::Pan), "mix/pan");
    for key in ["", "mix/fader", "fx/1", "instrument/x", "plugin/clap:x/1", "mix/pan/extra"] {
        assert_eq!(target_from_key(key), None, "{key}");
    }
}

#[test]
fn a_saved_song_holds_the_setting_not_the_swing() {
    let mut track = synth_track();
    track.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.4;
    let lfo = Lfo { depth: -60, phase: 45, muted: true, sync: false, hz: 3.0, ..Lfo::new(cutoff(), 99) };
    track.lfos.add(lfo);
    track.lfos.add(Lfo::new(Target::Pan, 7));
    let saved = to_session(&track);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].base, 0.4);
    assert_eq!(saved[0].target, "instrument/31");

    // A plugin's state read back mid-swing: the panel holds the swing, and
    // the song puts the setting back over it.
    let mut opened = synth_track();
    opened.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.93;
    assert_eq!(from_session(&mut opened, &saved), 0);
    assert_eq!(opened.synth_params[phosphor_dsp::synth::P_CUTOFF], 0.4);
    assert_eq!(opened.lfos, track.lfos, "every setting of every LFO came back");
    assert_eq!(to_session(&opened), saved);
}

#[test]
fn an_lfo_this_build_does_not_know_is_left_out_and_counted() {
    let mut track = synth_track();
    let mut saved = to_session(&{
        let mut t = synth_track();
        t.lfos.add(Lfo::new(cutoff(), 1));
        t
    });
    saved.push(super::session::SessionLfo { target: "mix/wobble".into(), ..saved[0].clone() });
    saved.push(saved[0].clone());
    assert_eq!(from_session(&mut track, &saved), 2, "one unknown, one a second on the same control");
    assert_eq!(track.lfos.len(), 1);
}

#[test]
fn the_engine_is_told_the_setting_then_the_lfo() {
    let mut track = synth_track();
    track.mixer_id = Some(4);
    track.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.3;
    track.lfos.add(Lfo::new(cutoff(), 1));
    let mut out = Vec::new();
    commands(&track, &mut out);
    assert!(matches!(
        out.as_slice(),
        [MixerCommand::SetParameter { track_id: 4, value, .. }, MixerCommand::SetLfo { track_id: 4, slot: 0, spec: Some(spec) }]
            if *value == 0.3 && spec.base == 0.3
    ));
    let mut all = Vec::new();
    resync(&track, &mut all);
    assert_eq!(all.iter().filter(|c| matches!(c, MixerCommand::SetLfo { spec: None, .. })).count(), MAX_LFOS - 1);
}

#[test]
fn the_panel_turns_each_row_its_own_way() {
    let mut lfo = Lfo::new(cutoff(), 1);
    panel::turn(&mut lfo, Row::Rate, 1, false);
    assert_eq!(lfo.division.label(), "1/2.", "l is faster");
    panel::turn(&mut lfo, Row::Rate, 1, true);
    assert_eq!(lfo.division.label(), "1/2", "a stride lands on a straight value");
    panel::turn(&mut lfo, Row::Sync, -1, false);
    assert!(!lfo.sync);
    panel::turn(&mut lfo, Row::Rate, 1, false);
    assert_eq!(panel::reading(&lfo, Row::Rate), "1.5 Hz");
    panel::turn(&mut lfo, Row::Sync, 1, false);
    assert_eq!(panel::reading(&lfo, Row::Rate), "1/2", "each mode keeps its own rate");
    panel::turn(&mut lfo, Row::Depth, -6, true);
    assert_eq!(panel::reading(&lfo, Row::Depth), "\u{2212}35%", "straight through zero");
    panel::turn(&mut lfo, Row::Depth, -20, true);
    assert_eq!(lfo.depth, -100);
    panel::turn(&mut lfo, Row::Phase, -1, false);
    assert_eq!(lfo.phase, 345, "phase goes round");
    panel::turn(&mut lfo, Row::Shape, -1, false);
    assert_eq!(lfo.shape, Shape::SampleHold, "shapes go round");
    assert_eq!(panel::summary(&Lfo::new(cutoff(), 1)), "sine 1/1 \u{00b1}25%");
}
