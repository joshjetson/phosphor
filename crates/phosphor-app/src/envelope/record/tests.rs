use std::sync::Arc;
use std::time::{Duration, Instant};

use phosphor_core::modulation::Target;
use phosphor_core::project::TrackKind;
use phosphor_core::transport::Transport;

use super::super::{position_at, Lane, Param};
use super::{Mode, LET_GO};
use crate::state::undo::{UndoGesture, UndoScope};
use crate::state::{InstrumentType, NavState, TrackState};

/// Half a second at the song's 120 BPM.
const HALF: i64 = Transport::PPQ;

fn cutoff() -> Param {
    Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF))
}

fn volume() -> Param {
    Param::Control(Target::Volume)
}

/// A song with one synth track, armed to write, its transport stopped.
fn rig() -> (NavState, Arc<Transport>) {
    let mut nav = NavState::new(Vec::new());
    let mut track = TrackState::new("bass", 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    track.mixer_id = Some(7);
    nav.tracks.push(track);
    let clock = Arc::new(Transport::new(120.0));
    nav.automation.record.set_clock(Arc::clone(&clock));
    nav.automation.record.armed = true;
    (nav, clock)
}

/// The song playing from `tick`, the run begun.
fn play_from(nav: &mut NavState, clock: &Transport, tick: i64, now: Instant) {
    clock.set_position(tick);
    clock.play();
    nav.record_frame(now);
}

fn lane_points(nav: &NavState, param: Param) -> Vec<(i64, f32)> {
    let track = &nav.tracks[0];
    let at = super::super::find_live(track, param).expect("a lane");
    track.automation.get(at).unwrap().points.iter().map(|p| (p.tick, p.position)).collect()
}

fn heard(nav: &NavState, param: Param, tick: i64) -> f32 {
    let track = &nav.tracks[0];
    let at = super::super::find_live(track, param).expect("a lane");
    position_at(&track.automation.get(at).unwrap().points, tick as f64).unwrap()
}

#[test]
fn a_turn_while_writing_makes_a_lane_and_leaves_the_setting() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 4 * HALF, t0);
    let was = nav.tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF];
    clock.set_position(5 * HALF);
    nav.tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.9;
    nav.record_frame(t0 + Duration::from_millis(500));
    assert_eq!(nav.tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF], was, "the setting is put back");
    assert!((heard(&nav, cutoff(), 5 * HALF) - 0.9).abs() < 1e-6, "the lane plays the turn");
    assert!((heard(&nav, cutoff(), 5 * HALF - 1) - was).abs() < 1e-6, "what was heard up to it holds before");
    assert!((heard(&nav, cutoff(), 0) - was).abs() < 1e-6, "the move never drags back to the top");
    assert!(nav.automation.record.take_words().is_some_and(|w| w.starts_with("writing")));
}

#[test]
fn the_knobs_own_step_holds_nothing_and_the_run_is_one_step() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    for k in 1..=5 {
        clock.set_position(k * 200);
        let before = nav.undo_checkpoint(UndoScope::SynthParams { track_idx: 0 });
        nav.tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] += 0.05;
        nav.commit_undo_coalesced(before, "cutoff", UndoGesture::SynthPanel { track_idx: 0 });
    }
    assert!(nav.undo_stack.done().is_empty(), "every turn went into the lane");
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(2));
    assert_eq!(nav.undo_stack.done().len(), 1);
    assert_eq!(nav.undo_stack.done()[0].label, "record automation");
    assert!(nav.automation.record.take_words().is_some_and(|w| w.starts_with("recorded cutoff on bass")));
}

#[test]
fn a_touch_let_go_ramps_back_to_the_setting() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let was = nav.tracks[0].volume;
    let flat = super::super::setting_position(&nav.tracks[0], volume()).unwrap();
    clock.set_position(HALF);
    nav.tracks[0].volume = 0.2;
    nav.record_frame(t0);
    let to = heard(&nav, volume(), HALF);
    assert!((nav.tracks[0].volume - was).abs() < 1e-6);
    // Held still: the value holds through the rest.
    clock.set_position(2 * HALF);
    nav.record_frame(t0 + Duration::from_millis(400));
    assert!((heard(&nav, volume(), 2 * HALF) - to).abs() < 1e-6, "held while it rests");
    // Let go: from there, back to the setting over the ramp.
    clock.set_position(3 * HALF);
    nav.record_frame(t0 + LET_GO + Duration::from_millis(10));
    assert!(!nav.automation.record.writes(7, volume()));
    let ramp = (super::RETURN * 2.0 * HALF as f64) as i64;
    assert!((heard(&nav, volume(), 3 * HALF) - to).abs() < 1e-6, "held to the let-go");
    assert!((heard(&nav, volume(), 3 * HALF + ramp) - flat).abs() < 1e-4, "back at the setting");
    assert!((heard(&nav, volume(), 3 * HALF + ramp / 2) - (to + flat) / 2.0).abs() < 0.01, "a ramp, not a jump");
}

#[test]
fn a_latch_holds_to_the_wrap_and_lets_go_there() {
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    clock.set_loop_range(0, 8 * HALF);
    clock.toggle_loop();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(2 * HALF);
    nav.tracks[0].pan = 0.5;
    nav.record_frame(t0);
    for (k, tick) in [3, 5, 7].into_iter().enumerate() {
        clock.set_position(tick * HALF);
        nav.record_frame(t0 + LET_GO * (k as u32 + 2));
        assert!(nav.automation.record.writes(7, Param::Control(Target::Pan)), "a latch never rests");
    }
    // Round the loop: what it held ends at the loop's end.
    clock.set_position(HALF / 2);
    nav.record_frame(t0 + LET_GO * 6);
    assert!(!nav.automation.record.writes(7, Param::Control(Target::Pan)));
    let pan = Param::Control(Target::Pan);
    let latched = heard(&nav, pan, 2 * HALF);
    assert!((heard(&nav, pan, 8 * HALF - 1) - latched).abs() < 1e-6, "held to the loop's end");
    assert!(heard(&nav, pan, 8 * HALF + 1) < latched, "the old value after it");
}

#[test]
fn presses_apart_are_steps_and_a_quick_run_is_a_ramp() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    let p = phosphor_dsp::synth::P_CUTOFF;
    let base = 0.3;
    nav.tracks[0].synth_params[p] = base;
    play_from(&mut nav, &clock, 0, t0);
    // Two presses 300 ms apart: the first value holds to the second.
    // A key's step: the setting moved on from where it is — which the
    // recording keeps where it was.
    clock.set_position(HALF);
    nav.tracks[0].synth_params[p] += 0.1;
    nav.record_frame(t0);
    clock.set_position(2 * HALF);
    nav.tracks[0].synth_params[p] += 0.1;
    nav.record_frame(t0 + Duration::from_millis(300));
    assert_eq!(nav.tracks[0].synth_params[p], base);
    let first = heard(&nav, cutoff(), HALF);
    assert!((first - 0.4).abs() < 1e-6);
    assert!((heard(&nav, cutoff(), 2 * HALF - 1) - first).abs() < 1e-6, "a step: held, then a jump");
    assert!((heard(&nav, cutoff(), 2 * HALF) - 0.5).abs() < 1e-6);
    // A quick run: no hold between, a slope.
    for k in 1..=4 {
        clock.set_position(2 * HALF + k * 50);
        nav.tracks[0].synth_params[p] += 0.02;
        nav.record_frame(t0 + Duration::from_millis(300 + 30 * k as u64));
    }
    let mid = heard(&nav, cutoff(), 2 * HALF + 125);
    let (a, b) = (heard(&nav, cutoff(), 2 * HALF + 100), heard(&nav, cutoff(), 2 * HALF + 150));
    assert!(mid > a && mid < b, "a slope between quick presses: {a} {mid} {b}");
}

#[test]
fn a_turn_on_a_playing_lane_moves_on_from_what_is_heard() {
    let (mut nav, clock) = rig();
    let mut lane = Lane::on(&nav.tracks[0], cutoff());
    lane.write(0, 0.8);
    nav.tracks[0].automation.add(lane);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let p = phosphor_dsp::synth::P_CUTOFF;
    let was = nav.tracks[0].synth_params[p];
    clock.set_position(HALF);
    nav.tracks[0].synth_params[p] = was + 0.02;
    nav.record_frame(t0);
    assert!((heard(&nav, cutoff(), HALF) - 0.82).abs() < 1e-5, "a step from the lane's 0.8");
    // An absolute input goes where it is put.
    assert!(nav.take_over_lane(0, cutoff()));
    clock.set_position(2 * HALF);
    nav.tracks[0].synth_params[p] = 0.3;
    nav.record_frame(t0 + Duration::from_millis(40));
    assert!((heard(&nav, cutoff(), 2 * HALF) - 0.3).abs() < 1e-5);
    assert!(!nav.tracks[0].automation.get(0).unwrap().overridden, "written over, the lane plays");
}

#[test]
fn an_overridden_lane_written_plays_again() {
    let (mut nav, clock) = rig();
    let mut lane = Lane::on(&nav.tracks[0], volume());
    lane.write(0, 0.9);
    lane.overridden = true;
    nav.tracks[0].automation.add(lane);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(HALF);
    nav.tracks[0].volume = 0.3;
    nav.record_frame(t0);
    let lane = nav.tracks[0].automation.get(0).unwrap();
    assert!(!lane.overridden);
    assert!(!nav.any_lane_overridden(), "the orange auto goes with it");
}

#[test]
fn a_frozen_tracks_knobs_refuse_and_its_strip_records() {
    let (mut nav, clock) = rig();
    nav.tracks[0].frozen = Some(crate::freeze::Frozen {
        path: "x.wav".into(),
        pcm: None,
        map: Arc::clone(&nav.tempo),
        chords: None,
        sounds_until: 0.0,
    });
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(HALF);
    nav.tracks[0].synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.1;
    nav.tracks[0].volume = 0.4;
    nav.record_frame(t0);
    assert_eq!(super::super::find_live(&nav.tracks[0], cutoff()), None, "no lane on a frozen knob");
    assert!(super::super::find_live(&nav.tracks[0], volume()).is_some(), "the fader records");
    assert_eq!(nav.automation.record.take_words().as_deref(), Some(super::nav::FROZEN));
}

#[test]
fn a_recalled_sound_and_a_stopped_song_write_nothing() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    // Stopped: a turn is a turn, as ever.
    nav.record_frame(t0);
    nav.tracks[0].volume = 0.3;
    nav.record_frame(t0);
    assert!(nav.tracks[0].automation.is_empty());
    play_from(&mut nav, &clock, 0, t0);
    // A preset: every road that recalls one tells the lanes to look afresh.
    nav.tracks[0].automation.forget_seen();
    nav.tracks[0].synth_params.fill(0.5);
    clock.set_position(HALF);
    nav.record_frame(t0);
    assert!(nav.tracks[0].automation.is_empty(), "a recall is not a turn");
    assert!(nav.undo_stack.done().is_empty());
}

#[test]
fn the_runs_step_undoes_to_the_lanes_it_found_and_another_step_splits_it() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(HALF);
    nav.tracks[0].volume = 0.3;
    nav.record_frame(t0);
    // A note drawn mid-run: the run so far is a step of its own first.
    let before = nav.undo_checkpoint(UndoScope::TrackName { track_idx: 0 });
    nav.tracks[0].name = "lead".into();
    nav.commit_undo(before, "rename");
    let labels: Vec<_> = nav.undo_stack.done().iter().map(|s| s.label).collect();
    assert_eq!(labels, ["record automation", "rename"]);
    assert!(nav.automation.record.writing(), "the run carries on");
    let crate::state::undo::StateSlice::Group(parts) = &nav.undo_stack.done()[0].before else { panic!("a group") };
    let crate::state::undo::StateSlice::TrackAutomation { lanes, .. } = &parts[0] else { panic!("lanes") };
    assert!(lanes.is_empty(), "before the run, no lanes");
}

#[test]
fn a_jump_ahead_ends_a_latch_where_it_got_and_skips_the_bars_between() {
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    let mut lane = Lane::on(&nav.tracks[0], volume());
    lane.write(0, 0.3);
    lane.write(40 * HALF, 0.9);
    nav.tracks[0].automation.add(lane);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let old = |tick: i64| 0.3 + 0.6 * tick as f32 / (40 * HALF) as f32;
    clock.set_position(2 * HALF);
    nav.tracks[0].volume = 0.1;
    nav.record_frame(t0);
    clock.set_position(3 * HALF);
    nav.record_frame(t0 + Duration::from_millis(500));
    // A section jump: twenty bars on.
    clock.set_position(30 * HALF);
    nav.record_frame(t0 + Duration::from_millis(520));
    assert!(!nav.automation.record.writes(7, volume()), "the jump ended the latch");
    for tick in [5 * HALF, 15 * HALF, 29 * HALF] {
        assert!((heard(&nav, volume(), tick) - old(tick)).abs() < 1e-3, "the bars skipped were written over at {tick}");
    }
}

#[test]
fn the_mouse_button_up_lets_a_touch_go_and_a_rest_under_it_does_not() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    nav.record_grab(true);
    clock.set_position(HALF);
    nav.tracks[0].pan = 0.4;
    nav.record_frame(t0);
    // Held still under the button, past the rest that lets a key go.
    clock.set_position(2 * HALF);
    nav.record_frame(t0 + LET_GO * 2);
    let pan = Param::Control(Target::Pan);
    assert!(nav.automation.record.writes(7, pan), "a held button keeps the touch");
    nav.record_grab(false);
    assert!(!nav.automation.record.writes(7, pan), "the button up lets it go");
}

#[test]
fn a_long_ride_stays_a_short_list_that_still_draws_it() {
    let (mut nav, clock) = rig();
    let mut lane = Lane::on(&nav.tracks[0], cutoff());
    lane.write(0, 0.5);
    nav.tracks[0].automation.add(lane);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let p = phosphor_dsp::synth::P_CUTOFF;
    let setting = nav.tracks[0].synth_params[p];
    // A knob swept up and down for three thousand messages, as a
    // controller sends them: each an absolute place.
    let wave = |k: i64| 0.5 + 0.4 * (k as f32 / 200.0).sin();
    for k in 1..=3000 {
        clock.set_position(k * 10);
        assert!(nav.take_over_lane(0, cutoff()), "writing, a playing lane takes the place");
        nav.tracks[0].synth_params[p] = wave(k);
        nav.record_frame(t0 + Duration::from_millis(k as u64 * 10));
    }
    assert_eq!(nav.tracks[0].synth_params[p], setting, "the setting stays the player's");
    let points = lane_points(&nav, cutoff());
    assert!(points.len() < 1200, "{} points kept", points.len());
    assert_eq!(points[0], (0, 0.5), "the curve before the ride is left alone");
    for k in (200..2900).step_by(37) {
        let at = heard(&nav, cutoff(), k * 10);
        assert!((at - wave(k)).abs() < 0.02, "at {k}: {at} for {}", wave(k));
    }
}

#[test]
fn a_mute_throw_holds_until_the_next_in_touch() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(HALF);
    nav.tracks[0].muted = true;
    nav.record_frame(t0);
    assert!(!nav.tracks[0].muted, "the switch is put back: the lane mutes");
    for k in 2..=4 {
        clock.set_position(k * HALF);
        nav.record_frame(t0 + LET_GO * k as u32);
    }
    assert!(nav.automation.record.writes(7, Param::Mute), "a switch never rests");
    clock.stop();
    nav.record_frame(t0 + LET_GO * 4);
    let points = lane_points(&nav, Param::Mute);
    assert!(points.iter().any(|&(t, v)| t == HALF && v == 1.0), "{points:?}");
    assert_eq!(heard(&nav, Param::Mute, 3 * HALF), 1.0);
}
