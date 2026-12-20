//! The velocity lane: the keys and the mouse set the same velocities on the
//! same notes, each ride or drag is one step of undo, a drag draws a line
//! through every column it crosses, and what is set is what plays.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton};

use phosphor_app::render::{self, Progress, Song, Span};
use phosphor_core::mixer::MixerCommand;
use phosphor_core::transport::Transport;

use crate::app::App;
use crate::test_mouse_edit::{drag, find, freeze, roll_app};
use crate::test_support::{press, press_shift};
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
/// One column of the roll at its default eighth-note grid.
const STEP: i64 = PPQ / 2;

fn velocities(app: &App) -> Vec<u8> {
    app.nav.active_clip().unwrap().notes.iter().map(|n| n.velocity).collect()
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

/// The lane open on velocity, as `A` opens it, and drawn.
fn lane_app(notes: &[(u8, i64, i64)]) -> App {
    let mut app = roll_app(notes);
    press_shift(&mut app, 'A');
    crate::test_mouse::frame(&mut app);
    app
}

/// Where the lane's cell in `col` that sets `value` is on the screen.
fn lane_cell(app: &App, col: u16, value: u8) -> (u16, u16) {
    find(app, |t| t == Target::LaneCell { col, value })
}

/// The value the lane's top row sets, and its bottom row's.
fn top_and_bottom(app: &App) -> (u8, u8) {
    let x = lane_cell(app, 0, 127).0;
    let mut values: Vec<u8> = (0..40u16)
        .filter_map(|y| match app.mouse.hits.at(x, y) {
            Some((_, Target::LaneCell { value, .. })) => Some(value),
            _ => None,
        })
        .collect();
    values.sort_unstable();
    (*values.last().unwrap(), values[0])
}

fn click(app: &mut App, at: (u16, u16)) {
    drag(app, MouseButton::Left, at, &[], KeyModifiers::NONE);
}

#[test]
fn a_opens_the_lane_on_velocity() {
    let app = lane_app(&[(60, 0, STEP)]);
    let roll = &app.nav.clip_view.piano_roll;
    assert!(roll.automation_open && roll.automation_focus, "A did not open the lane with the keys");
    assert!(roll.lane_is_velocity(), "the lane did not open on velocity");
    assert!(app.live_status().unwrap_or_default().starts_with("velocity lane"));
    assert_eq!(top_and_bottom(&app), (127, 1), "the rows do not run 127 down to 1");
}

/// A chord in column 0: K twice and a click on the top row both put both
/// of its notes at 127 and leave the next column alone; with one row
/// highlighted, both reach only that row's note.
#[test]
fn keys_and_a_click_set_the_same_notes_to_the_same_velocity() {
    let notes = [(60, 0, STEP), (64, 0, STEP), (62, STEP, STEP)];
    for highlight in [false, true] {
        let mut keyed = lane_app(&notes);
        let mut clicked = lane_app(&notes);
        for app in [&mut keyed, &mut clicked] {
            if highlight {
                let roll = &mut app.nav.clip_view.piano_roll;
                (roll.row_highlight_low, roll.row_highlight_high) = (Some(64), Some(64));
                crate::test_mouse::frame(app);
            }
        }
        press_shift(&mut keyed, 'K');
        press_shift(&mut keyed, 'K');
        let at = lane_cell(&clicked, 0, 127);
        click(&mut clicked, at);
        let want = if highlight { vec![100, 127, 100] } else { vec![127, 127, 100] };
        assert_eq!(velocities(&keyed), want, "the keys (highlight {highlight})");
        assert_eq!(velocities(&clicked), want, "the click (highlight {highlight})");
        // Each is one step, and one u puts it back.
        for app in [&mut keyed, &mut clicked] {
            assert_eq!(steps(app), 1, "not one undo step (highlight {highlight})");
            app.perform_undo();
            assert_eq!(velocities(app), vec![100, 100, 100]);
        }
    }
}

/// A flick from column 0's top row to column 6's bottom row, in one move,
/// sets every column between on a straight line, and is one undo step.
#[test]
fn a_drag_draws_a_line_through_every_column_it_crosses() {
    let notes: Vec<(u8, i64, i64)> = (0..8).map(|c| (60, c * STEP, STEP)).collect();
    let mut app = lane_app(&notes);
    let from = lane_cell(&app, 0, 127);
    let to = lane_cell(&app, 6, 1);
    drag(&mut app, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    let want: Vec<u8> = (0..7).map(|k| (127 - 126 * k / 6) as u8).chain([100]).collect();
    assert_eq!(velocities(&app), want);
    assert_eq!(app.nav.clip_view.piano_roll.column, 6, "the lane's cursor did not follow the pencil");
    assert_eq!(steps(&app), 1, "the drag was not one undo step");
    app.perform_undo();
    assert!(velocities(&app).iter().all(|&v| v == 100), "one u did not take the whole line back");
}

/// Dragging back and forth over one column, and off the bottom of the
/// lane, leaves the column at the lane's softest.
#[test]
fn a_drag_off_the_lane_reads_its_edge() {
    let mut app = lane_app(&[(60, 0, STEP)]);
    let from = lane_cell(&app, 0, 127);
    drag(&mut app, MouseButton::Left, from, &[(from.0, from.1 + 30)], KeyModifiers::NONE);
    assert_eq!(velocities(&app), vec![1]);
}

/// A held ride of k is one step; the floor is 1, never a note-off.
#[test]
fn a_ride_of_the_keys_is_one_step_and_keeps_the_note() {
    let mut app = lane_app(&[(60, 0, STEP)]);
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('k'));
    }
    assert_eq!(velocities(&app), vec![112]);
    assert_eq!(app.live_status().unwrap_or_default(), "vel 112");
    for _ in 0..40 {
        press_shift(&mut app, 'J');
    }
    assert_eq!(velocities(&app), vec![1], "the floor gave way");
    assert_eq!(steps(&app), 1);
}

/// On the grid, `.` and `,` ride the note under the cursor alone, and the
/// highlight when there is one.
#[test]
fn the_grid_rides_the_note_under_the_cursor_or_the_highlight() {
    let mut app = roll_app(&[(60, 0, 2 * STEP), (64, 0, STEP)]);
    let roll = &mut app.nav.clip_view.piano_roll;
    roll.column = 1;
    roll.cursor_to_note(60);
    press(&mut app, KeyCode::Char('.'));
    assert_eq!(velocities(&app), vec![108, 100], "the held note under the cursor did not ride alone");
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(velocities(&app), vec![84, 100]);
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(0), Some(1));
    press(&mut app, KeyCode::Char(','));
    assert_eq!(velocities(&app), vec![76, 92], "the highlight did not ride together");
    app.nav.clip_view.piano_roll.clear_all_highlights();
    app.nav.clip_view.piano_roll.cursor_to_note(70);
    press(&mut app, KeyCode::Char('.'));
    assert_eq!(app.live_status().unwrap_or_default(), "no note under the cursor");
}

/// `r` lays a straight line across the highlight; `d` puts it back to the
/// default velocity. Each is one step.
#[test]
fn r_ramps_the_highlight_and_d_resets_it() {
    let notes: Vec<(u8, i64, i64)> = (0..4).map(|c| (60, c * STEP, STEP)).collect();
    let mut app = lane_app(&notes);
    app.nav.tracks[app.nav.track_cursor].clips[0].notes[0].velocity = 10;
    app.nav.tracks[app.nav.track_cursor].clips[0].notes[3].velocity = 70;
    press(&mut app, KeyCode::Char('r'));
    assert!(app.live_status().unwrap_or_default().starts_with("ramp needs notes highlighted"));
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(0), Some(3));
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(velocities(&app), vec![10, 30, 50, 70]);
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(velocities(&app), vec![100; 4]);
    assert_eq!(steps(&app), 2);
}

/// A reset straight after a ride is a step of its own, and a ride straight
/// after a click is too: `u` takes back one thing at a time.
#[test]
fn a_reset_and_a_click_never_fold_into_a_ride() {
    let mut app = lane_app(&[(60, 0, STEP)]);
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('k'));
    }
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(steps(&app), 2, "the reset folded into the ride");
    app.perform_undo();
    assert_eq!(velocities(&app), vec![112], "u did not take back the reset alone");

    let at = lane_cell(&app, 0, 127);
    click(&mut app, at);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(velocities(&app), vec![123]);
    app.perform_undo();
    assert_eq!(velocities(&app), vec![127], "the key folded into the click's step");
}

/// The controller lane takes a click the same way: the point drawn where
/// the keys would draw it.
#[test]
fn a_click_on_a_controller_lane_draws_its_point() {
    let mut app = lane_app(&[(60, 0, STEP)]);
    press(&mut app, KeyCode::Char(']'));
    crate::test_mouse::frame(&mut app);
    let at = lane_cell(&app, 2, 127);
    click(&mut app, at);
    let clip = app.nav.active_clip().unwrap();
    let stream = clip.control_streams()[0];
    assert_eq!(clip.control_value_at_column(stream, 2, 8), Some(127));
    assert_eq!(velocities(&app), vec![100], "a controller click touched a velocity");
}

/// On a frozen track the lane asks, as the keys ask, and changes nothing.
#[test]
fn a_frozen_track_asks_before_the_lane_edits() {
    let mut clicked = lane_app(&[(60, 0, STEP)]);
    freeze(&mut clicked);
    let at = lane_cell(&clicked, 0, 127);
    click(&mut clicked, at);
    assert!(clicked.nav.confirm_modal.open, "a click on a frozen lane did not ask");
    assert_eq!(velocities(&clicked), vec![100]);

    let mut keyed = lane_app(&[(60, 0, STEP)]);
    freeze(&mut keyed);
    press(&mut keyed, KeyCode::Char('k'));
    assert!(keyed.nav.confirm_modal.open, "k on a frozen lane did not ask");
    assert_eq!(velocities(&keyed), vec![100]);
}

/// What the lane sets is what plays: the audio thread is sent the new
/// velocity, and the song renders quieter for it.
#[test]
fn a_velocity_set_in_the_lane_is_heard() {
    let mut app = lane_app(&[(60, 0, 4 * STEP), (64, 4 * STEP, 4 * STEP)]);
    let loud = rms(&app);
    let _ = app.drain_mixer_commands();
    for col in [0, 4] {
        let at = lane_cell(&app, col, 1);
        click(&mut app, at);
    }
    assert_eq!(velocities(&app), vec![1, 1]);
    let sent = app.drain_mixer_commands().iter().any(|c| {
        matches!(c, MixerCommand::UpdateClip { events, .. }
            if events.iter().any(|e| e.status & 0xF0 == 0x90 && e.data2 == 1))
    });
    assert!(sent, "the new velocity never reached the audio thread");
    let soft = rms(&app);
    assert!(soft > 0.0 && soft < loud * 0.5, "the render did not get quieter: {loud} then {soft}");
}

/// The song's first bar rendered as an export renders it, as its RMS.
fn rms(app: &App) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    let span = Span { start: 0, end: 4 * PPQ, tail: false };
    render::render(&Song::of(&app.nav), span, 44_100, 1, &Progress::default(), |block| {
        sum += block.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>();
        count += block.len();
        Ok(())
    })
    .unwrap();
    (sum / count.max(1) as f64).sqrt()
}
