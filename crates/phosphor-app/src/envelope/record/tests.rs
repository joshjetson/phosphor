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

const CUTOFF: usize = phosphor_dsp::synth::P_CUTOFF;

fn cutoff() -> Param {
    Param::Control(Target::Instrument(CUTOFF))
}

fn volume() -> Param {
    Param::Control(Target::Volume)
}

fn pan() -> Param {
    Param::Control(Target::Pan)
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

/// A player's hand on the controls, played at `tick` and arriving `now`:
/// what `turn` changes is written there, as an input the app handles.
fn hand(nav: &mut NavState, clock: &Transport, (tick, now): (i64, Instant), turn: impl FnOnce(&mut NavState)) {
    clock.set_position(tick);
    nav.open_record_input(Some(tick));
    turn(nav);
    nav.close_record_input(now);
}

/// A frame with the playhead at `tick`.
fn frame(nav: &mut NavState, clock: &Transport, tick: i64, now: Instant) {
    clock.set_position(tick);
    nav.record_frame(now);
}

/// A built-in effect at its defaults.
fn effect(kind: crate::state::FxType) -> crate::state::FxInstance {
    crate::state::FxInstance::new(kind, crate::fx::default_params(kind))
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
    let was = nav.tracks[0].synth_params[CUTOFF];
    hand(&mut nav, &clock, (5 * HALF, t0 + Duration::from_millis(500)), |n| n.tracks[0].synth_params[CUTOFF] = 0.9);
    assert_eq!(nav.tracks[0].synth_params[CUTOFF], was, "the setting is put back");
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
        hand(&mut nav, &clock, (k * 200, t0), |n| {
            let before = n.undo_checkpoint(UndoScope::SynthParams { track_idx: 0 });
            n.tracks[0].synth_params[CUTOFF] += 0.05;
            n.commit_undo_coalesced(before, "cutoff", UndoGesture::SynthPanel { track_idx: 0 });
        });
    }
    assert!(nav.undo_stack.done().is_empty(), "every turn went into the lane");
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(2));
    assert_eq!(nav.undo_stack.done().len(), 1);
    assert_eq!(nav.undo_stack.done()[0].label, "record automation");
    assert!(nav.automation.record.take_words().is_some_and(|w| w.starts_with("recorded cutoff on bass")));
}

/// An effect's knob turns under the effect chain's own slice, which holds
/// the lanes: its step must neither close the recording nor carry the
/// recording's writes.
#[test]
fn an_effect_knob_recorded_takes_no_step_of_its_own_and_keeps_one_write() {
    let (mut nav, clock) = rig();
    nav.tracks[0].fx_chain.push(effect(crate::state::FxType::Delay));
    let knob = (0..nav.tracks[0].fx_chain[0].params.len())
        .find(|&param| super::super::taper(&nav.tracks[0], Param::Control(Target::Effect { slot: 0, param })).is_ok())
        .expect("a knob on the delay");
    let control = Param::Control(Target::Effect { slot: 0, param: knob });
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    for k in 1..=4 {
        hand(&mut nav, &clock, (k * 100, t0 + Duration::from_millis(k as u64 * 40)), |n| {
            let before = n.undo_checkpoint_turn(UndoScope::TrackFx { track_idx: 0 });
            let value = n.tracks[0].fx_chain[0].params[knob];
            n.tracks[0].fx_chain[0].params[knob] = value + 0.01;
            n.commit_undo_coalesced(before, "adjust effect", UndoGesture::FxSlot { track_idx: 0, slot: 0 });
        });
    }
    assert!(nav.undo_stack.done().is_empty(), "no step for each press: {:?}", nav.undo_stack.done().iter().map(|s| s.label).collect::<Vec<_>>());
    assert!(nav.automation.record.writes(7, control), "one write carries on through the presses");
}

#[test]
fn a_touch_let_go_ramps_back_to_the_setting() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let was = nav.tracks[0].volume;
    let flat = super::super::setting_position(&nav.tracks[0], volume()).unwrap();
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].volume = 0.2);
    let to = heard(&nav, volume(), HALF);
    assert!((nav.tracks[0].volume - was).abs() < 1e-6);
    // Held still: the value holds through the rest.
    frame(&mut nav, &clock, 2 * HALF, t0 + Duration::from_millis(400));
    assert!((heard(&nav, volume(), 2 * HALF) - to).abs() < 1e-6, "held while it rests");
    // Let go: from there, back to the setting over the ramp.
    frame(&mut nav, &clock, 3 * HALF, t0 + LET_GO + Duration::from_millis(10));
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
    hand(&mut nav, &clock, (2 * HALF, t0), |n| n.tracks[0].pan = 0.5);
    for (k, tick) in [3, 5, 7].into_iter().enumerate() {
        frame(&mut nav, &clock, tick * HALF, t0 + LET_GO * (k as u32 + 2));
        assert!(nav.automation.record.writes(7, pan()), "a latch never rests");
    }
    // Round the loop: what it held ends at the loop's end.
    frame(&mut nav, &clock, HALF / 2, t0 + LET_GO * 6);
    assert!(!nav.automation.record.writes(7, pan()));
    let latched = heard(&nav, pan(), 2 * HALF);
    assert!((heard(&nav, pan(), 8 * HALF - 1) - latched).abs() < 1e-6, "held to the loop's end");
    assert!(heard(&nav, pan(), 8 * HALF + 1) < latched, "the old value after it");
}

#[test]
fn presses_apart_are_steps_and_a_quick_run_is_a_ramp() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    let base = 0.3;
    nav.tracks[0].synth_params[CUTOFF] = base;
    play_from(&mut nav, &clock, 0, t0);
    // Two presses 300 ms apart — a key's step moves the setting on from
    // where it is, which the recording keeps where it was.
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].synth_params[CUTOFF] += 0.1);
    hand(&mut nav, &clock, (2 * HALF, t0 + Duration::from_millis(300)), |n| n.tracks[0].synth_params[CUTOFF] += 0.1);
    assert_eq!(nav.tracks[0].synth_params[CUTOFF], base);
    let first = heard(&nav, cutoff(), HALF);
    assert!((first - 0.4).abs() < 1e-6);
    assert!((heard(&nav, cutoff(), 2 * HALF - 1) - first).abs() < 1e-6, "a step: held, then a jump");
    assert!((heard(&nav, cutoff(), 2 * HALF) - 0.5).abs() < 1e-6);
    // A quick run: no hold between, a slope.
    for k in 1..=4 {
        let at = (2 * HALF + k * 50, t0 + Duration::from_millis(300 + 30 * k as u64));
        hand(&mut nav, &clock, at, |n| n.tracks[0].synth_params[CUTOFF] += 0.02);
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
    let was = nav.tracks[0].synth_params[CUTOFF];
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].synth_params[CUTOFF] = was + 0.02);
    assert!((heard(&nav, cutoff(), HALF) - 0.82).abs() < 1e-5, "a step from the lane's 0.8");
    // An absolute input goes where it is put.
    hand(&mut nav, &clock, (2 * HALF, t0 + Duration::from_millis(40)), |n| {
        assert!(n.take_over_lane(0, cutoff()));
        n.tracks[0].synth_params[CUTOFF] = 0.3;
    });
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
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].volume = 0.3);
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
        keys: None,
        keys_changed: false,
    });
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    hand(&mut nav, &clock, (HALF, t0), |n| {
        n.tracks[0].synth_params[CUTOFF] = 0.1;
        n.tracks[0].volume = 0.4;
    });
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
    nav.open_record_input(None);
    nav.tracks[0].volume = 0.3;
    nav.close_record_input(t0);
    assert!(nav.tracks[0].automation.is_empty());
    play_from(&mut nav, &clock, 0, t0);
    // A preset: every road that recalls one tells the lanes to look afresh.
    hand(&mut nav, &clock, (HALF, t0), |n| {
        n.tracks[0].automation.forget_seen();
        n.tracks[0].synth_params.fill(0.5);
    });
    assert!(nav.tracks[0].automation.is_empty(), "a recall is not a turn");
    assert!(nav.undo_stack.done().is_empty());
}

/// A hosted plugin reads back a rounded value, or its panel arrives, with
/// no hand on any knob: between inputs, a setting that moves is taken as
/// it is, never written.
#[test]
fn a_setting_moved_between_inputs_is_never_written() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    clock.set_position(HALF);
    nav.tracks[0].synth_params[CUTOFF] = 0.6015;
    nav.record_frame(t0);
    // A later input on another control: the read-back is not its turn.
    hand(&mut nav, &clock, (2 * HALF, t0), |n| n.tracks[0].pan = 0.3);
    assert_eq!(super::super::find_live(&nav.tracks[0], cutoff()), None, "the read-back was written");
    assert!(super::super::find_live(&nav.tracks[0], pan()).is_some());
}

/// A frame's follow run in the middle of an input — an undo, a rebuild —
/// does not take the input's turn as seen before it is written.
#[test]
fn a_frame_inside_an_input_keeps_its_turn() {
    let (mut nav, clock) = rig();
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    hand(&mut nav, &clock, (HALF, t0), |n| {
        n.tracks[0].pan = 0.6;
        n.record_frame(t0);
    });
    assert!(super::super::find_live(&nav.tracks[0], pan()).is_some(), "the frame swallowed the turn");
}

/// An edit that touches no lanes — a rename — leaves the recording alone:
/// its writes go on, and the run is one step at the stop.
#[test]
fn the_runs_step_undoes_to_the_lanes_it_found_and_a_rename_leaves_it_going() {
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].volume = 0.3);
    let before = nav.undo_checkpoint(UndoScope::TrackName { track_idx: 0 });
    nav.tracks[0].name = "lead".into();
    nav.commit_undo(before, "rename");
    assert!(nav.automation.record.writes(7, volume()), "the latch was let go by a rename");
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(1));
    let labels: Vec<_> = nav.undo_stack.done().iter().map(|s| s.label).collect();
    assert_eq!(labels, ["rename", "record automation"]);
    let crate::state::undo::StateSlice::Group(parts) = &nav.undo_stack.done()[1].before else { panic!("a group") };
    let crate::state::undo::StateSlice::TrackAutomation { lanes, .. } = &parts[0] else { panic!("lanes") };
    assert!(lanes.is_empty(), "before the run, no lanes");
}

/// The lane cleared while a latch writes it: the clear lands on the lanes
/// as the recording left them, and nothing the recording lays down after
/// puts the old points back over it.
#[test]
fn a_lane_cleared_mid_run_stays_cleared() {
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    for k in 1..=6 {
        hand(&mut nav, &clock, (k * 100, t0 + Duration::from_millis(k as u64 * 40)), |n| {
            n.tracks[0].synth_params[CUTOFF] -= 0.02;
        });
    }
    let at = super::super::find_live(&nav.tracks[0], cutoff()).unwrap();
    let before = nav.undo_checkpoint(UndoScope::TrackAutomation { track_idx: 0 });
    nav.tracks[0].automation.get_mut(at).unwrap().clear_range(i64::MIN, i64::MAX);
    nav.commit_undo(before, "clear automation");
    frame(&mut nav, &clock, 800, t0 + Duration::from_millis(300));
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(1));
    assert!(lane_points(&nav, cutoff()).is_empty(), "the clear was laid over: {:?}", lane_points(&nav, cutoff()));
    assert!(nav.newest_step_stands(), "the clear's after-state is what the song holds");
    let labels: Vec<_> = nav.undo_stack.done().iter().map(|s| s.label).collect();
    assert_eq!(labels, ["record automation", "clear automation"]);
}

/// A section moved under a write — any edit of the song's lanes — closes
/// the write first; the moved curve is what the song keeps.
#[test]
fn a_section_moved_mid_run_keeps_the_move() {
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].volume = 0.2);
    frame(&mut nav, &clock, 2 * HALF, t0 + Duration::from_millis(100));
    let before = nav.undo_checkpoint(UndoScope::Song);
    let at = super::super::find_live(&nav.tracks[0], volume()).unwrap();
    let moved: Vec<_> = nav.tracks[0].automation.get(at).unwrap().points.iter().map(|p| (p.tick + 16 * HALF, p.position)).collect();
    let lane = nav.tracks[0].automation.get_mut(at).unwrap();
    lane.points.clear();
    for (tick, position) in &moved {
        lane.write(*tick, *position);
    }
    nav.commit_undo(before, "move section");
    let kept = lane_points(&nav, volume());
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(1));
    assert_eq!(lane_points(&nav, volume()), kept, "the write was finished over the moved section");
    assert!(kept.iter().all(|&(tick, _)| tick >= 16 * HALF), "{kept:?}");
    assert!(nav.newest_step_stands());
}

/// An effect moved in the chain under a write on its knob: the write is
/// closed while its lane is still at the old address, so nothing is
/// finished onto the lane of the effect that takes that place.
#[test]
fn an_effect_moved_mid_run_takes_its_lane_whole() {
    use phosphor_core::modulation::ChainEdit;
    let (mut nav, clock) = rig();
    nav.automation.record.mode = Mode::Latch;
    for _ in 0..2 {
        nav.tracks[0].fx_chain.push(effect(crate::state::FxType::Delay));
    }
    let knob = (0..nav.tracks[0].fx_chain[0].params.len())
        .find(|&param| super::super::taper(&nav.tracks[0], Param::Control(Target::Effect { slot: 0, param })).is_ok())
        .unwrap();
    // The second delay's knob already has a lane of its own.
    let mut other = Lane::on(&nav.tracks[0], Param::Control(Target::Effect { slot: 1, param: knob }));
    other.write(0, 0.25);
    other.write(20 * HALF, 0.75);
    nav.tracks[0].automation.add(other);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].fx_chain[0].params[knob] += 0.05);
    // The delay moved after the reverb, its lane with it.
    let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
    nav.tracks[0].fx_chain.swap(0, 1);
    nav.tracks[0].automation.follow(ChainEdit::Move { from: 0, to: 1 });
    nav.commit_undo(before, "move effect");
    let moved = Param::Control(Target::Effect { slot: 1, param: knob });
    let landed = Param::Control(Target::Effect { slot: 0, param: knob });
    let (kept, theirs) = (lane_points(&nav, moved), lane_points(&nav, landed));
    frame(&mut nav, &clock, 3 * HALF, t0 + Duration::from_millis(200));
    clock.stop();
    nav.record_frame(t0 + Duration::from_secs(1));
    assert_eq!(lane_points(&nav, moved), kept, "the write was finished after the move");
    assert_eq!(lane_points(&nav, landed), theirs, "the write was finished onto the other delay's lane");
    assert_eq!(theirs, [(0, 0.25), (20 * HALF, 0.75)]);
    assert!(nav.newest_step_stands());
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
    hand(&mut nav, &clock, (2 * HALF, t0), |n| n.tracks[0].volume = 0.1);
    frame(&mut nav, &clock, 3 * HALF, t0 + Duration::from_millis(500));
    // A section jump: twenty bars on.
    frame(&mut nav, &clock, 30 * HALF, t0 + Duration::from_millis(520));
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
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].pan = 0.4);
    // Held still under the button, past the rest that lets a key go.
    frame(&mut nav, &clock, 2 * HALF, t0 + LET_GO * 2);
    assert!(nav.automation.record.writes(7, pan()), "a held button keeps the touch");
    nav.record_grab(false);
    assert!(!nav.automation.record.writes(7, pan()), "the button up lets it go");
}

#[test]
fn a_long_ride_stays_a_short_list_that_still_draws_it() {
    let (mut nav, clock) = rig();
    let mut lane = Lane::on(&nav.tracks[0], cutoff());
    lane.write(0, 0.5);
    nav.tracks[0].automation.add(lane);
    let t0 = Instant::now();
    play_from(&mut nav, &clock, 0, t0);
    let setting = nav.tracks[0].synth_params[CUTOFF];
    // A knob swept up and down for three thousand messages, as a
    // controller sends them: each an absolute place.
    let wave = |k: i64| 0.5 + 0.4 * (k as f32 / 200.0).sin();
    for k in 1..=3000 {
        hand(&mut nav, &clock, (k * 10, t0 + Duration::from_millis(k as u64 * 10)), |n| {
            assert!(n.take_over_lane(0, cutoff()), "writing, a playing lane takes the place");
            n.tracks[0].synth_params[CUTOFF] = wave(k);
        });
    }
    assert_eq!(nav.tracks[0].synth_params[CUTOFF], setting, "the setting stays the player's");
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
    hand(&mut nav, &clock, (HALF, t0), |n| n.tracks[0].muted = true);
    assert!(!nav.tracks[0].muted, "the switch is put back: the lane mutes");
    for k in 2..=4 {
        frame(&mut nav, &clock, k * HALF, t0 + LET_GO * k as u32);
    }
    assert!(nav.automation.record.writes(7, Param::Mute), "a switch never rests");
    clock.stop();
    nav.record_frame(t0 + LET_GO * 4);
    let points = lane_points(&nav, Param::Mute);
    assert!(points.iter().any(|&(t, v)| t == HALF && v == 1.0), "{points:?}");
    assert_eq!(heard(&nav, Param::Mute, 3 * HALF), 1.0);
}
