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
    assert!(engine_lanes(&track, false).is_empty());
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
    let lanes = engine_lanes(&track, false);
    assert_eq!(lanes.len(), 3);
    assert_eq!(lanes[0].taper, Taper::Linear { min: 0.0, max: 1.0 });
    assert!(matches!(lanes[1].taper, Taper::Decibels { .. }), "a fader travels in decibels");
    assert_eq!(lanes[1].base, track.volume, "let go, it goes back to the fader");
    assert_eq!(lanes[2].param, Param::Mute);
    // Overridden or lent, a lane is not played — and an export of the song
    // as it is, built by the same list, does not play it either.
    track.automation.watch_mut(0).unwrap().overridden = true;
    assert_eq!(engine_lanes(&track, false).len(), 2);
    let mut out = Vec::new();
    commands(&track, &mut out);
    let Some(MixerCommand::SetEnvelopes { envelopes: Some(e), .. }) = out.first() else { panic!("not built") };
    assert_eq!(e.lanes.len(), 2, "a build plays what is heard, overrides included");
    track.automation.reenable(0);
    assert_eq!(engine_lanes(&track, true).len(), 2, "a lent slot's controls wait");
}

#[test]
fn a_lane_on_another_instruments_control_waits_and_a_switch_has_none() {
    let mut track = synth_track(1);
    draw(&mut track, cutoff(), &[(0, 0.2)]);
    track.instrument_type = Some(InstrumentType::Rhodes);
    assert!(engine_lanes(&track, false).is_empty(), "made on the synth, it waits for it");
    // The Rhodes's own control of that number takes a lane of its own: the
    // waiting one never stands in for it.
    track.synth_params = crate::preset::defaults(InstrumentType::Rhodes);
    track.synth_params.resize(track.synth_params.len().max(phosphor_dsp::synth::P_CUTOFF + 1), 0.5);
    let knob = (0..track.synth_params.len()).find(|&i| taper(&track, Param::Control(Target::Instrument(i))).is_ok()).unwrap();
    // The first lane moved onto that same number, made on the synth.
    track.automation.get_mut(0).unwrap().param = Param::Control(Target::Instrument(knob));
    let at = show_param(&mut track, Param::Control(Target::Instrument(knob))).unwrap();
    assert_eq!(at, 1, "a new lane, not the waiting one");
    track.automation.get_mut(at).unwrap().write(0, 0.6);
    assert_eq!(engine_lanes(&track, false).len(), 1);
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    if taper(&track, Param::Control(Target::Instrument(knob))).is_ok() {
        assert_eq!(engine_lanes(&track, false).len(), 1, "back on the synth, one lane drives the control");
    }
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

/// The lane list a frame's follow sent, if it sent one.
fn envelopes_in(sent: &[MixerCommand]) -> Option<Option<usize>> {
    sent.iter().find_map(|c| match c {
        MixerCommand::SetEnvelopes { envelopes, .. } => Some(envelopes.as_ref().map(|e| e.lanes.len())),
        _ => None,
    })
}

#[test]
fn turning_an_automated_knob_overrides_its_lane_from_where_the_lane_had_it() {
    let mut tracks = vec![synth_track(4)];
    draw(&mut tracks[0], cutoff(), &[(0, 0.2), (3840, 0.9)]);
    let mut follow = Follow::default();
    let sent = follow.follow(&mut tracks, None, 0);
    assert_eq!(sent.len(), 1, "the lane is sent once");
    assert!(follow.follow(&mut tracks, None, 0).is_empty(), "and not again while nothing changes");

    // The player turns the knob a step: it lands a step from where the
    // lane has it (0.2 at the top of the song), not from its setting.
    tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] += 0.05;
    let sent = follow.follow(&mut tracks, None, 0);
    assert!(tracks[0].automation.get(0).unwrap().overridden);
    let landed = tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF];
    assert!((landed - 0.25).abs() < 1e-5, "no jump: the turn starts from the lane's 0.2, landed at {landed}");
    assert!(
        sent.iter().any(|c| matches!(c, MixerCommand::SetParameter { value, .. } if (value - 0.25).abs() < 1e-5)),
        "the engine was told where the turn landed"
    );
    assert_eq!(envelopes_in(&sent), Some(None), "the overridden lane is taken off the engine");
    assert!(follow.mark(4, cutoff()).is_some_and(|m| m.overridden));

    assert!(tracks[0].automation.reenable(0));
    let sent = follow.follow(&mut tracks, None, 0);
    assert_eq!(envelopes_in(&sent), Some(Some(1)), "re-enabled, it plays again");
}

/// Two automated knobs turned in the same frame — two hands on a
/// controller, or one slow frame — are both overridden; a sound recalled
/// says so itself, by forgetting what the lanes saw, and overrides none.
#[test]
fn two_knobs_turned_in_one_frame_both_override_and_a_recall_neither() {
    let reso = Param::Control(Target::Instrument(phosphor_dsp::synth::P_RESO));
    let turned = |recalled: bool| {
        let mut tracks = vec![synth_track(4)];
        draw(&mut tracks[0], cutoff(), &[(0, 0.2)]);
        draw(&mut tracks[0], reso, &[(0, 0.2)]);
        let mut follow = Follow::default();
        follow.follow(&mut tracks, None, 0);
        tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] += 0.05;
        tracks[0].synth_params[phosphor_dsp::synth::P_RESO] -= 0.05;
        if recalled {
            tracks[0].automation.forget_seen();
        }
        follow.follow(&mut tracks, None, 0);
        tracks[0].automation.iter().filter(|l| l.overridden).count()
    };
    assert_eq!(turned(false), 2, "two turns in one frame are two overrides");
    assert_eq!(turned(true), 0, "a recall is no hand on a knob");
}

/// A lane cleared and drawn again, after its control moved meanwhile, is
/// not overridden by a change it was not there to see; nor is one whose
/// effect came back after a while away.
#[test]
fn a_lane_away_from_its_control_starts_afresh() {
    let mut tracks = vec![synth_track(4)];
    draw(&mut tracks[0], Param::Control(Target::Volume), &[(0, 0.6)]);
    let mut follow = Follow::default();
    follow.follow(&mut tracks, None, 0);
    tracks[0].automation.get_mut(0).unwrap().clear_range(0, i64::MAX);
    follow.follow(&mut tracks, None, 0);
    tracks[0].volume = 0.3;
    follow.follow(&mut tracks, None, 0);
    tracks[0].automation.get_mut(0).unwrap().write(0, 0.6);
    follow.follow(&mut tracks, None, 0);
    assert!(!tracks[0].automation.get(0).unwrap().overridden, "drawn again, it plays");
    // An instrument swapped away and back, the knob moved meanwhile.
    draw(&mut tracks[0], cutoff(), &[(0, 0.2)]);
    follow.follow(&mut tracks, None, 0);
    tracks[0].instrument_type = Some(InstrumentType::Rhodes);
    follow.follow(&mut tracks, None, 0);
    tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.91;
    tracks[0].instrument_type = Some(InstrumentType::Synth);
    follow.follow(&mut tracks, None, 0);
    assert!(!tracks[0].automation.get(1).unwrap().overridden, "back on its control, it plays");
}

/// An override is the lane's: its effect moving along the chain takes it
/// along, and the transport's `auto` goes out when that lane goes.
#[test]
fn an_override_follows_its_lane_along_the_chain() {
    let mut tracks = vec![synth_track(4)];
    tracks[0].fx_chain = vec![FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb))];
    let on = |slot| Param::Control(Target::Effect { slot, param: 1 });
    draw(&mut tracks[0], on(0), &[(0, 0.4)]);
    tracks[0].automation.watch_mut(0).unwrap().overridden = true;
    tracks[0].fx_chain.insert(0, FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay)));
    tracks[0].follow_chain(ChainEdit::Insert(0));
    let mut follow = Follow::default();
    follow.follow(&mut tracks, None, 0);
    assert!(follow.mark(4, on(1)).is_some_and(|m| m.overridden), "the override moved with its effect");
    assert!(follow.mark(4, on(0)).is_none());
    tracks[0].fx_chain.remove(1);
    tracks[0].follow_chain(ChainEdit::Remove(1));
    assert!(!tracks[0].automation.iter().any(|l| l.overridden), "gone with its effect: nothing left overridden");
}

#[test]
fn a_lane_made_on_an_instrument_this_build_does_not_know_waits_and_keeps_its_word() {
    let json = r#"[{"target": "instrument/3", "points": [{"t": 0, "v": 0.5}], "instrument": "theremin-9000"}]"#;
    let saved: Vec<session::SessionLane> = serde_json::from_str(json).unwrap();
    let mut track = synth_track(1);
    assert_eq!(from_session(&mut track, &saved), 0, "kept, not dropped");
    assert!(engine_lanes(&track, false).is_empty(), "it drives no instrument this build plays");
    assert_eq!(to_session(&track)[0].instrument.as_deref(), Some("theremin-9000"), "saved back as it came");
}

/// The controls that set how late an effect plays — Tune's range and the
/// pitch shifter's mode — are switches, so neither an LFO nor a lane can
/// be put on one: the engine's delay only ever moves with a setting the
/// front end plans the other tracks' compensation from. A lane on one in
/// a song file (written by hand; no build has made one) loads, is kept
/// and saves back as it came, and moves nothing.
#[test]
fn a_control_that_sets_the_delay_takes_no_lane_and_a_saved_one_moves_nothing() {
    use phosphor_dsp::fx::{pitch::PARAM_MODE, tune::PARAM_RANGE};
    for (fx_type, param) in [(FxType::PitchShifter, PARAM_MODE), (FxType::Tune, PARAM_RANGE)] {
        let mut track = synth_track(1);
        track.fx_chain = vec![FxInstance::new(fx_type, crate::fx::default_params(fx_type))];
        let target = Target::Effect { slot: 0, param };
        assert_eq!(crate::lfo::taper(&track, target), Err(crate::lfo::Refusal::Switch), "{fx_type:?}: no LFO");
        assert_eq!(show_param(&mut track, Param::Control(target)), Err(Refusal::Switch), "{fx_type:?}: no lane");
        let json = format!(r#"[{{"target": "fx/0/{param}", "points": [{{"t": 0, "v": 0.0}}, {{"t": 3840, "v": 1.0}}]}}]"#);
        let saved: Vec<session::SessionLane> = serde_json::from_str(&json).unwrap();
        from_session(&mut track, &saved);
        assert_eq!(track.automation.get(0).map(|l| l.points.len()), Some(2), "{fx_type:?}: kept, not dropped");
        assert!(engine_lanes(&track, false).is_empty(), "{fx_type:?}: it moves nothing");
        assert_eq!(to_session(&track).len(), 1, "{fx_type:?}: saved back as it came");
        track.lfos.add(crate::lfo::Lfo::new(target, 1));
        assert!(crate::lfo::spec(&track, 0).is_none(), "{fx_type:?}: an LFO read from a file swings nothing");
    }
}

#[test]
fn an_edit_an_instrument_swap_and_a_track_gone_each_reach_the_engine_once() {
    let mut tracks = vec![synth_track(4), synth_track(5)];
    let i = draw(&mut tracks[0], cutoff(), &[(0, 0.2)]);
    let mut follow = Follow::default();
    follow.follow(&mut tracks, None, 0);
    tracks[0].automation.get_mut(i).unwrap().write(960, 0.8);
    assert_eq!(follow.follow(&mut tracks, None, 0).len(), 1, "an edit");
    assert!(follow.follow(&mut tracks, None, 0).is_empty());
    tracks[0].instrument_type = Some(InstrumentType::Rhodes);
    assert_eq!(follow.follow(&mut tracks, None, 0).len(), 1, "the lane's control went");
    tracks.remove(0);
    assert!(follow.follow(&mut tracks, None, 0).is_empty(), "a track gone is forgotten, not told");
}
