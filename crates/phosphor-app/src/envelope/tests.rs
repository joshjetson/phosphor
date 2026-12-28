use super::follow::Follow;
use super::session::{from_session, param_from_key, param_key, to_session};
use super::*;
use crate::state::{FxInstance, FxType};
use phosphor_core::fx::ReturnSlot;
use phosphor_core::project::TrackKind;

fn synth_track(id: usize) -> TrackState {
    let mut track = TrackState::new("synth", 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    track.mixer_id = Some(id);
    track
}

fn cutoff() -> Param {
    Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF))
}

/// A lane on `param` of `track` with `points`, added to the track.
fn draw(track: &mut TrackState, param: Param, points: &[(i64, f32)]) -> usize {
    let mut lane = Lane::on(track, param);
    for &(t, p) in points {
        lane.write(t, p);
    }
    track.automation.add(lane).unwrap()
}

#[test]
fn a_lane_with_no_points_is_not_automation() {
    let mut track = synth_track(1);
    track.automation.add(Lane::on(&track, cutoff()));
    assert!(!track.automation.any_points());
    assert!(engine_lanes(&track, |_| false, false).is_empty());
    let mut out = Vec::new();
    commands(&track, &mut out);
    assert!(out.is_empty(), "a track with no points builds as it always did");
    assert!(to_session(&track).is_empty(), "and saves as it always did");
}

#[test]
fn the_engine_plays_each_lane_on_its_control_with_its_travel() {
    let mut track = synth_track(1);
    draw(&mut track, cutoff(), &[(0, 0.2), (3840, 0.9)]);
    draw(&mut track, Param::Control(Target::Volume), &[(0, 0.5)]);
    draw(&mut track, Param::Mute, &[(0, 0.0), (960, 1.0)]);
    let lanes = engine_lanes(&track, |_| false, false);
    assert_eq!(lanes.len(), 3);
    assert_eq!(lanes[0].taper, Taper::Linear { min: 0.0, max: 1.0 });
    assert!(matches!(lanes[1].taper, Taper::Decibels { .. }), "a fader travels in decibels");
    assert_eq!(lanes[1].base, track.volume, "let go, it goes back to the fader");
    assert_eq!(lanes[2].param, Param::Mute);
    // Overridden or lent, a lane is not played.
    assert_eq!(engine_lanes(&track, |p| p == cutoff(), false).len(), 2);
    assert_eq!(engine_lanes(&track, |_| false, true).len(), 2, "a lent slot's controls wait");
}

#[test]
fn a_lane_on_another_instruments_control_waits_and_a_switch_has_none() {
    let mut track = synth_track(1);
    draw(&mut track, cutoff(), &[(0, 0.2)]);
    track.instrument_type = Some(InstrumentType::Rhodes);
    assert!(engine_lanes(&track, |_| false, false).is_empty(), "made on the synth, it waits for it");
    track.instrument_type = Some(InstrumentType::Synth);
    assert_eq!(engine_lanes(&track, |_| false, false).len(), 1, "and plays when it comes back");
    let switch = Param::Control(Target::Instrument(phosphor_dsp::synth::P_PATCH));
    assert_eq!(taper(&track, switch), Err(Refusal::Switch));
    assert!(taper(&track, Param::Mute).is_ok(), "mute is the one switch with a lane");
}

#[test]
fn a_lane_follows_its_effect_and_goes_with_it() {
    let mut track = synth_track(1);
    track.fx_chain = vec![FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb))];
    let on = |slot| Param::Control(Target::Effect { slot, param: 1 });
    draw(&mut track, on(0), &[(0, 0.3)]);
    draw(&mut track, Param::Control(Target::Pan), &[(0, 0.3)]);
    track.follow_chain(ChainEdit::Insert(0));
    assert_eq!(track.automation.get(0).map(|l| l.param), Some(on(1)));
    track.follow_chain(ChainEdit::Remove(1));
    assert_eq!(track.automation.len(), 1, "its effect went, and so did it");
    assert_eq!(track.automation.get(0).map(|l| l.param), Some(Param::Control(Target::Pan)));
}

#[test]
fn lanes_save_and_open_as_drawn() {
    let mut track = synth_track(1);
    let i = draw(&mut track, cutoff(), &[(0, 0.2), (960, 0.7), (3840, 0.1)]);
    {
        let lane = track.automation.get_mut(i).unwrap();
        lane.bend(0, 4);
        lane.toggle_hold(1);
    }
    draw(&mut track, Param::Control(Target::Send(ReturnSlot::at(1))), &[(0, 0.4)]);
    draw(&mut track, Param::Mute, &[(480, 1.0)]);
    let saved = to_session(&track);
    let json = serde_json::to_string(&saved).unwrap();
    assert!(!json.contains("\"hold\":false") && !json.contains("\"bend\":0.0"), "a straight point says nothing more: {json}");
    let back: Vec<session::SessionLane> = serde_json::from_str(&json).unwrap();
    let mut opened = synth_track(2);
    assert_eq!(from_session(&mut opened, &back), 0);
    assert_eq!(opened.automation, track.automation);
    for param in [cutoff(), Param::Mute, Param::Control(Target::Volume), Param::Control(Target::Send(ReturnSlot::at(3)))] {
        assert_eq!(param_from_key(&param_key(param)), Some(param));
    }
}

#[test]
fn a_file_with_odd_points_opens_tidy_and_unknown_words_are_left_out() {
    let json = r#"[
        {"target": "instrument/7", "points": [{"t": 900, "v": 3.0}, {"t": -5, "v": 0.5}, {"t": 900, "v": 0.25, "bend": 9.0}]},
        {"target": "theremin/1", "points": [{"t": 0, "v": 0.5}]},
        {"target": "instrument/7", "points": [{"t": 0, "v": 0.5}]}
    ]"#;
    let saved: Vec<session::SessionLane> = serde_json::from_str(json).unwrap();
    let mut track = synth_track(1);
    assert_eq!(from_session(&mut track, &saved), 2, "an unknown control and a second lane on one");
    let lane = track.automation.get(0).unwrap();
    let ticks: Vec<i64> = lane.points.iter().map(|p| p.tick).collect();
    assert_eq!(ticks, [0, 900], "in order, one a tick, none before the song");
    assert_eq!(lane.points[1].position, 0.25);
    assert_eq!(lane.points[1].bend, 1.0, "a bend held to its travel");
}

#[test]
fn turning_an_automated_knob_overrides_its_lane_until_it_is_re_enabled() {
    let mut tracks = vec![synth_track(4)];
    draw(&mut tracks[0], cutoff(), &[(0, 0.2), (3840, 0.9)]);
    let mut follow = Follow::default();
    let sent = follow.follow(&tracks, None);
    assert_eq!(sent.len(), 1, "the lane is sent once");
    assert!(follow.follow(&tracks, None).is_empty(), "and not again while nothing changes");

    // The player turns the knob.
    tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] += 0.1;
    let sent = follow.follow(&tracks, None);
    assert!(follow.is_overridden(4, cutoff()));
    assert!(follow.any_overridden());
    let Some(MixerCommand::SetEnvelopes { envelopes, .. }) = sent.first() else { panic!("not sent") };
    assert!(envelopes.is_none(), "the overridden lane is taken off the engine");

    assert!(follow.reenable(4, cutoff()));
    let sent = follow.follow(&tracks, None);
    let Some(MixerCommand::SetEnvelopes { envelopes: Some(e), .. }) = sent.first() else { panic!("not sent") };
    assert_eq!(e.lanes.len(), 1, "re-enabled, it plays again");
}

#[test]
fn an_edit_an_instrument_swap_and_a_track_gone_each_reach_the_engine_once() {
    let mut tracks = vec![synth_track(4), synth_track(5)];
    let i = draw(&mut tracks[0], cutoff(), &[(0, 0.2)]);
    let mut follow = Follow::default();
    follow.follow(&tracks, None);
    tracks[0].automation.get_mut(i).unwrap().write(960, 0.8);
    assert_eq!(follow.follow(&tracks, None).len(), 1, "an edit");
    assert!(follow.follow(&tracks, None).is_empty());
    tracks[0].instrument_type = Some(InstrumentType::Rhodes);
    assert_eq!(follow.follow(&tracks, None).len(), 1, "the lane's control went");
    tracks.remove(0);
    assert!(follow.follow(&tracks, None).is_empty(), "a track gone is forgotten, not told");
}
