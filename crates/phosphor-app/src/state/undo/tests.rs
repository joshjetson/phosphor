use super::*;
use crate::state::{initial_tracks, Clip, FxInstance, TrackState};

pub(crate) fn nav_with_clip() -> NavState {
    let mut nav = NavState::new(initial_tracks());
    let mut track = TrackState::new(
        "synth", 0, true, phosphor_core::project::TrackKind::Instrument, vec![],
    );
    track.clips.push(Clip {
        number: 1,
        width: 4,
        has_content: true,
        start_tick: 0,
        length_ticks: 3840,
        notes: vec![phosphor_core::clip::NoteSnapshot::new(60, 100, 0, 960)],
        hidden_notes: Vec::new(),
        controls: Vec::new(),
        audio: None,
        loop_ticks: None,
        link: None,
        groove: None,
        pattern: None,
    });
    nav.tracks.insert(0, track);
    nav
}

/// "Changed since saved" follows the song, not the count of steps: an
/// undo back to the saved state is unchanged, a different edit in its
/// place is not, and a load starts unchanged.
#[test]
fn the_saved_state_is_known_through_undo_and_redo() {
    let mut nav = nav_with_clip();
    let edit = |nav: &mut NavState, note: u8| {
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes[0].note = note;
        nav.commit_undo(before, "edit");
    };
    assert!(!nav.undo_stack.is_changed());
    edit(&mut nav, 61);
    assert!(nav.undo_stack.is_changed());
    nav.undo_stack.mark_saved();
    assert!(!nav.undo_stack.is_changed());
    edit(&mut nav, 62);
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    assert!(!nav.undo_stack.is_changed(), "undone back to what was saved");
    edit(&mut nav, 63);
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    assert!(nav.undo_stack.is_changed(), "undone past the save");
    edit(&mut nav, 64);
    assert!(nav.undo_stack.is_changed(), "a new edit in the saved one's place");
    nav.undo_stack.clear();
    assert!(!nav.undo_stack.is_changed(), "a load starts unchanged");
}

/// A step is held while it is on the stack — undone it is not, redone
/// it is again, and one that fell off the far end still is.
#[test]
fn a_step_is_held_until_it_is_undone() {
    let mut nav = nav_with_clip();
    let edit = |nav: &mut NavState, note: u8| {
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes[0].note = note;
        nav.commit_undo(before, "nudge");
        nav.undo_stack.newest_id()
    };
    let first = edit(&mut nav, 61);
    let second = edit(&mut nav, 62);
    assert!(nav.undo_stack.holds(first) && nav.undo_stack.holds(second));
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    assert!(nav.undo_stack.holds(first) && !nav.undo_stack.holds(second), "the undone step is not held, the one under it is");
    let step = nav.undo_stack.pop_redo().unwrap();
    nav.undo_stack.push_undo_only(step);
    assert!(nav.undo_stack.holds(second), "redone, it is held again");
    for note in 0..UndoStack::MAX as u8 + 5 {
        edit(&mut nav, note % 100);
    }
    assert!(nav.undo_stack.holds(first), "fallen off the end is not undone");
}

/// The capture/commit pair records exactly the states either side of
/// the mutation, and both survive on the step.
#[test]
fn a_step_holds_both_sides_of_the_change() {
    let mut nav = nav_with_clip();
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.clear();
    nav.commit_undo(before, "delete notes");

    let step = nav.undo_stack.pop_undo().expect("a step was pushed");
    let StateSlice::TrackClips { clips: before_clips, .. } = &step.before else {
        panic!("wrong slice kind");
    };
    let StateSlice::TrackClips { clips: after_clips, .. } = &step.after else {
        panic!("wrong slice kind");
    };
    assert_eq!(before_clips[0].notes.len(), 1);
    assert_eq!(after_clips[0].notes.len(), 0);
    assert_eq!(step.label, "delete notes");
    assert!(!step.is_take);
}

/// A mutation that changed nothing pushes nothing — a gesture that hit
/// a wall must not eat a press of `u`, and must not clear redo.
#[test]
fn an_unchanged_scope_pushes_no_step() {
    let mut nav = nav_with_clip();

    // Seed one real step, undo it, so the redo stack holds something.
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.clear();
    nav.commit_undo(before, "delete notes");
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    assert!(nav.undo_stack.can_redo());

    // A checkpoint committed with no mutation between.
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.commit_undo(before, "nothing");

    assert!(!nav.undo_stack.can_undo(), "a no-op change was pushed");
    assert!(nav.undo_stack.can_redo(), "a no-op change cleared redo");
}

/// A real push is a new timeline branch: redo dies.
#[test]
fn a_real_change_clears_redo() {
    let mut nav = nav_with_clip();
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.clear();
    nav.commit_undo(before, "delete notes");
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);

    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].start_tick = 960;
    nav.commit_undo(before, "move clip");

    assert!(!nav.undo_stack.can_redo(), "new work left a stale redo branch");
}

/// Takes are marked, and the mark is visible from the top of the stack
/// — that is what lets `u` refuse to reach past the recording.
#[test]
fn takes_are_marked_and_visible() {
    let mut nav = nav_with_clip();
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.push(phosphor_core::clip::NoteSnapshot::new(62, 100, 1920, 960));
    nav.commit_undo_take(before);
    assert!(nav.undo_stack.top_is_take());

    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.clear();
    nav.commit_undo(before, "delete notes");
    assert!(!nav.undo_stack.top_is_take());
}

/// A sampler slice notices a pad edit, and does not notice a buffer
/// being handed round: the audio is compared by identity, because a
/// slice that walked the samples to answer would walk megabytes on
/// every keypress — and because two layers pointing at one buffer is
/// the whole point of the `Arc`.
#[test]
fn a_sampler_slice_compares_pads_and_not_audio() {
    use crate::sampler::SamplerState;
    use std::sync::Arc;

    let mut nav = nav_with_clip();
    let pcm = Arc::new(phosphor_plugin::sample::SamplePcm {
        data: vec![0.25; 1_000],
        channels: 1,
        sample_rate: 44_100.0,
    });
    let mut state = SamplerState::new();
    state.add_wav_layer(0, "kick.wav".into(), Arc::clone(&pcm)).unwrap();
    nav.tracks[0].sampler = Some(Box::new(state));

    // Nothing touched: no step.
    let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
    nav.commit_undo(before, "adjust pad");
    assert!(!nav.undo_stack.can_undo(), "an untouched kit pushed a step");

    // One knob: one step, holding both sides.
    let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
    nav.tracks[0].sampler.as_mut().unwrap().pads[0].config.poly = 4;
    nav.commit_undo(before, "adjust pad");
    let step = nav.undo_stack.pop_undo().expect("the edit left no step");
    let StateSlice::Sampler { sampler: Some(was), .. } = &step.before else { panic!() };
    let StateSlice::Sampler { sampler: Some(now), .. } = &step.after else { panic!() };
    assert_eq!(was.pads[0].config.poly, 1);
    assert_eq!(now.pads[0].config.poly, 4);

    // And the captured side still holds the audio — which is what keeps
    // the buffer alive when the pad lets go of it.
    assert!(Arc::ptr_eq(was.pads[0].layers[0].pcm.as_ref().unwrap(), &pcm));

    // A layer rebuilt around the same buffer is the same layer.
    let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
    let copy = nav.tracks[0].sampler.as_ref().unwrap().pads[0].layers[0].clone();
    nav.tracks[0].sampler.as_mut().unwrap().pads[0].layers[0] = copy;
    nav.commit_undo(before, "adjust pad");
    assert!(!nav.undo_stack.can_undo(), "re-cloning a layer looked like an edit");
}

// ── Gestures ──

fn nav_with_fx() -> NavState {
    let mut nav = nav_with_clip();
    nav.tracks[0].fx_chain.push(FxInstance::new(crate::state::FxType::Eq, vec![0.0, 1.0, 2.0]));
    nav
}

fn turn_knob(nav: &mut NavState, value: f32) {
    let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
    nav.tracks[0].fx_chain[0].params[0] = value;
    nav.commit_undo_coalesced(
        before,
        "adjust effect",
        UndoGesture::FxSlot { track_idx: 0, slot: 0 },
    );
}

/// A sweep is one step: the first commit's `before`, the last one's
/// `after`, and one press of `u` between the player and where they
/// started.
#[test]
fn a_sweep_folds_into_one_step() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    turn_knob(&mut nav, 2.0);
    turn_knob(&mut nav, 3.0);

    let step = nav.undo_stack.pop_undo().expect("the sweep left a step");
    assert!(nav.undo_stack.pop_undo().is_none(), "the sweep left more than one step");
    let StateSlice::TrackFx { chain: before, .. } = &step.before else { panic!() };
    let StateSlice::TrackFx { chain: after, .. } = &step.after else { panic!() };
    assert_eq!(before[0].params[0], 0.0, "the fold lost the sweep's starting point");
    assert_eq!(after[0].params[0], 3.0, "the fold lost the sweep's end");
}

/// A sweep that returns to its own starting point never happened.
#[test]
fn a_sweep_back_to_the_start_dissolves() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 5.0);
    turn_knob(&mut nav, 0.0);
    assert!(
        !nav.undo_stack.can_undo(),
        "a round trip left a step that changes nothing"
    );
}

/// Two different controls are two different steps, however fast the
/// player moves between them.
#[test]
fn different_gestures_do_not_fold() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
    nav.tracks[0].fx_chain[0].params[1] = 9.0;
    nav.commit_undo_coalesced(
        before,
        "adjust effect",
        UndoGesture::FxSlot { track_idx: 0, slot: 1 },
    );
    assert!(nav.undo_stack.pop_undo().is_some());
    assert!(nav.undo_stack.pop_undo().is_some(), "two gestures folded into one step");
}

/// A gesture goes stale: the same knob touched again after the window
/// is a new thought and a new step.
#[test]
fn a_stale_gesture_starts_a_new_step() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    std::thread::sleep(GESTURE_WINDOW + std::time::Duration::from_millis(100));
    turn_knob(&mut nav, 2.0);
    assert!(nav.undo_stack.pop_undo().is_some());
    assert!(
        nav.undo_stack.pop_undo().is_some(),
        "a touch after the window folded into the old sweep"
    );
}

/// A discrete edit landing mid-sweep breaks the fold — the sweep's two
/// halves must not merge across it, or undoing would reorder history.
#[test]
fn a_discrete_step_between_breaks_the_fold() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);

    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].notes.clear();
    nav.commit_undo(before, "delete notes");

    turn_knob(&mut nav, 2.0);
    let mut depth = 0;
    while nav.undo_stack.pop_undo().is_some() {
        depth += 1;
    }
    assert_eq!(depth, 3, "the sweep folded across a discrete edit");
}

/// A knob turned right after an undo starts a new step. The step the
/// undo uncovered may be a sweep of that same knob still inside its
/// window, but folding into it would leave the redo standing — a redo
/// that puts back the other knob's whole chain over this change.
#[test]
fn a_sweep_after_an_undo_does_not_fold_under_the_redo() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
    nav.tracks[0].fx_chain[0].params[1] = 9.0;
    nav.commit_undo_coalesced(before, "adjust effect", UndoGesture::FxSlot { track_idx: 0, slot: 1 });

    let undone = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(undone);
    nav.tracks[0].fx_chain[0].params[1] = 0.0;
    turn_knob(&mut nav, 2.0);

    assert!(!nav.undo_stack.can_redo(), "a change after an undo left the redo standing");
    assert_eq!(nav.undo_stack.done().len(), 2, "the knob folded into the step the undo uncovered");
}

/// A redone sweep is over too: the same knob touched straight after is
/// a step of its own.
#[test]
fn a_redone_sweep_is_closed() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    let step = nav.undo_stack.pop_undo().unwrap();
    nav.undo_stack.push_redo(step);
    let step = nav.undo_stack.pop_redo().unwrap();
    nav.undo_stack.push_undo_only(step);
    turn_knob(&mut nav, 2.0);
    assert_eq!(nav.undo_stack.done().len(), 2, "a touch after a redo folded into the redone step");
}

/// History is bounded; the far end falls off first.
#[test]
fn the_stack_is_bounded() {
    let mut nav = nav_with_clip();
    for i in 0..(UndoStack::MAX + 10) {
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].start_tick = i as i64 + 1;
        nav.commit_undo(before, "move clip");
    }
    let mut count = 0;
    while nav.undo_stack.pop_undo().is_some() {
        count += 1;
    }
    assert_eq!(count, UndoStack::MAX);
}

// ── A drag ──

fn move_clip_to(nav: &mut NavState, start: i64) {
    let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
    nav.tracks[0].clips[0].start_tick = start;
    nav.commit_undo(before, "move clip");
}

/// Everything a drag did since its press is one step: the press's
/// `before`, the last move's `after`; the step before the press stays its
/// own, and a sweep under way when the press came is not joined.
#[test]
fn a_drag_folds_into_one_step() {
    let mut nav = nav_with_fx();
    turn_knob(&mut nav, 1.0);
    let mark = nav.begin_undo_gesture();
    turn_knob(&mut nav, 2.0);
    let _ = nav.fold_undo_since(mark);
    assert_eq!(nav.undo_stack.done().len(), 2, "a press joined the sweep before it");

    move_clip_to(&mut nav, 10);
    let mut mark = nav.begin_undo_gesture();
    for start in [20, 30, 40] {
        move_clip_to(&mut nav, start);
        mark = nav.fold_undo_since(mark);
    }
    assert_eq!(nav.undo_stack.done().len(), 4, "the drag left more than one step");
    let step = nav.undo_stack.pop_undo().unwrap();
    let starts = |slice: &StateSlice| match slice {
        StateSlice::TrackClips { clips, .. } => clips[0].start_tick,
        _ => panic!("not the clips"),
    };
    assert_eq!((starts(&step.before), starts(&step.after)), (10, 40));

    // Dragged back to where it began, it leaves nothing.
    nav.tracks[0].clips[0].start_tick = 10;
    let mark = nav.begin_undo_gesture();
    move_clip_to(&mut nav, 50);
    move_clip_to(&mut nav, 10);
    let _ = nav.fold_undo_since(mark);
    assert_eq!(nav.undo_stack.done().len(), 3, "a drag that came home left a step");
}

/// A step of another slice in the middle of a drag breaks the run there,
/// and the rest of the drag still folds into one step after it — not a
/// step per move.
#[test]
fn a_broken_drag_folds_on_after_the_break() {
    let mut nav = nav_with_fx();
    let mut mark = nav.begin_undo_gesture();
    move_clip_to(&mut nav, 10);
    mark = nav.fold_undo_since(mark);
    turn_knob(&mut nav, 1.0);
    mark = nav.fold_undo_since(mark);
    for start in [20, 30, 40] {
        move_clip_to(&mut nav, start);
        mark = nav.fold_undo_since(mark);
    }
    // The move before the break, the knob, and every move after it as one.
    assert_eq!(nav.undo_stack.done().len(), 3);
}
