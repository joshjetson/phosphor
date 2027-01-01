//! The mouse in the editors: every drag does what its keys do — the same
//! notes, steps, clips and brace afterwards — is one step of undo, and is
//! refused where the keys are refused, in the keys' own words.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::sequencer::ops::SeqOp;
use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane, TrackElement};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::{frame, mouse};
use crate::test_support::{press, press_ctrl, press_shift, type_line};
use crate::ui::hit::{BracePart, Edge, Target};

const W: u16 = 120;
const H: u16 = 40;
const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;
/// The roll's grid step at its default eighth-note grid: one column.
const STEP: i64 = PPQ / 2;

/// A synth track holding a one-bar clip with `notes`, open in the piano
/// roll with the roll focused.
pub(crate) fn roll_app(notes: &[(u8, i64, i64)]) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let track = app.nav.track_cursor;
    app.nav.tracks[track].clips.push(crate::state::Clip {
        number: 1,
        width: 4,
        has_content: true,
        start_tick: 0,
        length_ticks: BAR,
        notes: notes.iter().map(|&(p, start, len)| NoteSnapshot::new(p, 100, start, len)).collect(),
        hidden_notes: Vec::new(),
        controls: Vec::new(),
        audio: None,
        loop_ticks: None,
        link: None,
        groove: None,
        pattern: None,
    });
    app.nav.open_clip_view(track, 0);
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.piano_roll.cursor_to_note(60);
    frame(&mut app);
    app
}

/// Where the last frame put something `wanted` picks: the first cell, top
/// to bottom and left to right, that answers it.
pub(crate) fn find(app: &App, wanted: impl Fn(Target) -> bool) -> (u16, u16) {
    (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .find(|&(x, y)| app.mouse.hits.at(x, y).is_some_and(|(_, t)| wanted(t)))
        .expect("nothing like that is on the screen")
}

pub(crate) fn cell(app: &App, col: u16, pitch: u8) -> (u16, u16) {
    find(app, |t| t == Target::RollCell { col, pitch })
}

/// Press at `from`, drag through `path`, let go at the last of them.
pub(crate) fn drag(app: &mut App, button: MouseButton, from: (u16, u16), path: &[(u16, u16)], modifiers: KeyModifiers) {
    mouse(app, MouseEventKind::Down(button), from, modifiers);
    for &at in path {
        mouse(app, MouseEventKind::Drag(button), at, modifiers);
    }
    mouse(app, MouseEventKind::Up(button), *path.last().unwrap_or(&from), modifiers);
    frame(app);
}

fn click(app: &mut App, at: (u16, u16)) {
    drag(app, MouseButton::Left, at, &[], KeyModifiers::NONE);
}

pub(crate) fn notes(app: &App) -> Vec<(u8, i64, i64)> {
    let mut all: Vec<_> = app.nav.active_clip().unwrap().notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks)).collect();
    all.sort_unstable();
    all
}

pub(crate) fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

/// The roll's cursor where h/l and j/k walk it.
fn cursor_to(app: &mut App, col: usize, pitch: u8) {
    let roll = &mut app.nav.clip_view.piano_roll;
    roll.column = col;
    roll.cursor_to_note(pitch);
}

/// The highlight Shift with h/l and j/k makes around one cell.
fn highlight(app: &mut App, cols: (usize, usize), rows: (u8, u8)) {
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(cols.0), Some(cols.1));
    (roll.row_highlight_low, roll.row_highlight_high) = (Some(rows.0), Some(rows.1));
}

pub(crate) fn freeze(app: &mut App) {
    let track = app.nav.track_cursor;
    app.nav.tracks[track].frozen = Some(phosphor_app::freeze::Frozen {
        path: "frozen.wav".into(),
        pcm: None,
        map: std::sync::Arc::clone(&app.nav.tempo),
        chords: None,
        sounds_until: 0.0,
        keys: None,
        keys_changed: false,
    });
}

// ── The piano roll ──

#[test]
fn a_click_on_an_empty_cell_is_n_there() {
    let mut clicked = roll_app(&[]);
    let at = cell(&clicked, 2, 60);
    click(&mut clicked, at);

    let mut keyed = roll_app(&[]);
    cursor_to(&mut keyed, 2, 60);
    press(&mut keyed, KeyCode::Char('n'));
    assert_eq!(notes(&clicked), vec![(60, 2 * STEP, STEP)]);
    assert_eq!(notes(&clicked), notes(&keyed));
    assert_eq!(steps(&clicked), steps(&keyed));
}

#[test]
fn drawing_on_sets_the_length_and_is_one_undo_step() {
    let mut app = roll_app(&[]);
    let (from, to) = (cell(&app, 1, 64), cell(&app, 4, 64));
    drag(&mut app, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    assert_eq!(notes(&app), vec![(64, STEP, 4 * STEP)]);
    assert_eq!(steps(&app), 1, "the draw and its stretch were more than one step");
    press(&mut app, KeyCode::Char('u'));
    assert!(notes(&app).is_empty(), "one u did not take the drawn note away");
}

#[test]
fn dragging_a_note_carries_it_as_the_keys_carry_a_highlight() {
    let mut dragged = roll_app(&[(60, 0, STEP), (67, 4 * STEP, STEP)]);
    let from = find(&dragged, |t| t == Target::Note(0));
    let path = [cell(&dragged, 1, 61), cell(&dragged, 2, 62), cell(&dragged, 2, 63)];
    drag(&mut dragged, MouseButton::Left, from, &path, KeyModifiers::NONE);

    // The keys: the note highlighted, then l l and k k k — each press
    // carrying the highlight on with the note.
    let mut keyed = roll_app(&[(60, 0, STEP), (67, 4 * STEP, STEP)]);
    highlight(&mut keyed, (0, 0), (60, 60));
    for key in ['l', 'l', 'k', 'k', 'k'] {
        press(&mut keyed, KeyCode::Char(key));
    }
    assert_eq!(notes(&dragged), vec![(63, 2 * STEP, STEP), (67, 4 * STEP, STEP)]);
    assert_eq!(notes(&dragged), notes(&keyed));
    assert_eq!(steps(&dragged), 1, "the drag was more than one step");
    press(&mut dragged, KeyCode::Char('u'));
    assert_eq!(notes(&dragged), vec![(60, 0, STEP), (67, 4 * STEP, STEP)]);
}

#[test]
fn dragging_a_notes_end_stretches_it_as_a_held_highlights_l_does() {
    let mut dragged = roll_app(&[(60, 0, STEP)]);
    // The end moves as far as the pointer does: three columns on from
    // wherever on the end it was taken.
    let from = find(&dragged, |t| t == Target::NoteEnd(0));
    let to = (from.0 + cell(&dragged, 4, 60).0 - cell(&dragged, 1, 60).0, from.1);
    drag(&mut dragged, MouseButton::Left, from, &[to], KeyModifiers::NONE);

    let mut keyed = roll_app(&[(60, 0, STEP)]);
    highlight(&mut keyed, (0, 0), (60, 60));
    press(&mut keyed, KeyCode::Enter);
    for _ in 0..3 {
        press_shift(&mut keyed, 'L');
    }
    assert_eq!(notes(&dragged), vec![(60, 0, 4 * STEP)]);
    assert_eq!(notes(&dragged), notes(&keyed));
    assert_eq!(steps(&dragged), 1);
}

#[test]
fn a_right_click_deletes_a_note_as_d_does() {
    let mut clicked = roll_app(&[(60, 0, STEP), (62, 2 * STEP, STEP)]);
    let at = find(&clicked, |t| t == Target::Note(1));
    drag(&mut clicked, MouseButton::Right, at, &[], KeyModifiers::NONE);

    let mut keyed = roll_app(&[(60, 0, STEP), (62, 2 * STEP, STEP)]);
    highlight(&mut keyed, (2, 2), (62, 62));
    press(&mut keyed, KeyCode::Char('d'));
    assert_eq!(notes(&clicked), vec![(60, 0, STEP)]);
    assert_eq!(notes(&clicked), notes(&keyed));
    assert_eq!(steps(&clicked), steps(&keyed));
}

#[test]
fn shift_dragging_empty_space_highlights_the_box_and_a_drag_inside_carries_it() {
    let mut app = roll_app(&[(60, 0, STEP), (62, STEP, STEP), (72, 5 * STEP, STEP)]);
    let (from, to) = (cell(&app, 0, 59), cell(&app, 2, 63));
    drag(&mut app, MouseButton::Left, from, &[to], KeyModifiers::SHIFT);
    let roll = &app.nav.clip_view.piano_roll;
    assert_eq!((roll.highlight_range(), roll.row_highlight_range()), (Some((0, 2)), Some((59, 63))));
    assert!(notes(&app).len() == 3, "a shift-drag drew a note");

    // One of them dragged up takes the other with it, and leaves the one
    // outside alone.
    let from = find(&app, |t| t == Target::Note(1));
    let to = cell(&app, 1, 64);
    drag(&mut app, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    assert_eq!(notes(&app), vec![(62, 0, STEP), (64, STEP, STEP), (72, 5 * STEP, STEP)]);
}

/// The press that gives the roll the focus moves its rows down under the
/// column numbers: it selects, and the drag across pitches waits for the
/// next press rather than landing a row off.
#[test]
fn a_press_that_focuses_the_roll_selects_and_does_not_carry() {
    let mut app = roll_app(&[(60, 0, STEP)]);
    app.nav.focused_pane = Pane::Tracks;
    frame(&mut app);
    let from = find(&app, |t| t == Target::Note(0));
    let to = (from.0, from.1 - 2);
    drag(&mut app, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    assert_eq!(app.nav.focused_pane, Pane::ClipView);
    assert_eq!(app.nav.clip_view.piano_roll.row_highlight_range(), Some((60, 60)));
    assert_eq!(notes(&app), vec![(60, 0, STEP)], "a drag ran on a roll the press had just focused");
}

/// A stretch grows the highlight only as far as the stretched notes'
/// middles went: a note beside them is never swept in.
#[test]
fn a_stretch_never_sweeps_in_a_neighbour() {
    let mut app = roll_app(&[(60, 0, STEP), (64, 2 * STEP, STEP)]);
    app.nav.clip_view.piano_roll.highlight_start = Some(0);
    app.nav.clip_view.piano_roll.highlight_end = Some(0);
    press(&mut app, KeyCode::Enter);
    for _ in 0..3 {
        press_shift(&mut app, 'L');
    }
    assert_eq!(notes(&app), vec![(60, 0, 4 * STEP), (64, 2 * STEP, STEP)]);
}

/// The highlight goes as far as the notes went: a note the clip's end
/// held back keeps its highlight, and the next key still carries it.
#[test]
fn a_held_back_note_keeps_its_highlight() {
    // Three steps long from step 6 of 8: l has nowhere to take it.
    let mut app = roll_app(&[(60, 5 * STEP, 3 * STEP)]);
    highlight(&mut app, (6, 6), (60, 60));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(notes(&app), vec![(60, 5 * STEP, 3 * STEP)]);
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(notes(&app), vec![(60, 4 * STEP, 3 * STEP)], "the highlight left the note behind");
}

/// The roll's view is as tall as the rows it draws, so the keys scroll it
/// where the drawing ends.
#[test]
fn the_rolls_view_is_the_rows_it_draws() {
    for (w, h) in [(60, 16), (120, 48)] {
        let mut app = roll_app(&[]);
        crate::test_mouse::frame_at(&mut app, w, h);
        let drawn = (0..h).filter(|&y| (0..w).any(|x| matches!(app.mouse.hits.at(x, y), Some((_, Target::RollCell { .. }))))).count();
        assert_eq!(usize::from(app.nav.clip_view.piano_roll.view_height), drawn, "at {w}x{h}");
    }
}

#[test]
fn the_keys_carry_a_highlight_further_than_one_press() {
    let mut app = roll_app(&[(60, 0, STEP)]);
    highlight(&mut app, (0, 0), (60, 60));
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(notes(&app), vec![(60, 3 * STEP, STEP)], "the highlight stayed behind the note");
}

#[test]
fn on_a_frozen_track_the_roll_asks_as_the_keys_do() {
    let mut clicked = roll_app(&[(60, 0, STEP)]);
    freeze(&mut clicked);
    let at = cell(&clicked, 3, 60);
    click(&mut clicked, at);
    let mut keyed = roll_app(&[(60, 0, STEP)]);
    freeze(&mut keyed);
    cursor_to(&mut keyed, 3, 60);
    press(&mut keyed, KeyCode::Char('n'));
    assert!(clicked.nav.confirm_modal.open, "a click on a frozen roll did not ask");
    assert_eq!(clicked.nav.confirm_modal.message, keyed.nav.confirm_modal.message);
    assert_eq!(notes(&clicked), vec![(60, 0, STEP)]);

    // A drag is asked about at its first step, and moves nothing.
    let mut dragged = roll_app(&[(60, 0, STEP)]);
    freeze(&mut dragged);
    let from = find(&dragged, |t| t == Target::Note(0));
    let to = cell(&dragged, 2, 60);
    drag(&mut dragged, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    assert!(dragged.nav.confirm_modal.open, "a drag on a frozen roll did not ask");
    assert_eq!(notes(&dragged), vec![(60, 0, STEP)]);

    // And the keys ask about a highlight carried by j, as they now do.
    let mut keyed = roll_app(&[(60, 0, STEP)]);
    freeze(&mut keyed);
    highlight(&mut keyed, (0, 0), (60, 60));
    press(&mut keyed, KeyCode::Char('j'));
    assert!(keyed.nav.confirm_modal.open, "j carried a frozen track's notes without asking");
    assert_eq!(notes(&keyed), vec![(60, 0, STEP)]);
}

// ── Edit mode ──

/// [`roll_app`] with edit mode on, as Space e turns it on.
fn edit_app(notes: &[(u8, i64, i64)]) -> App {
    let mut app = roll_app(notes);
    app.enter_edit_mode();
    frame(&mut app);
    assert!(app.nav.clip_view.piano_roll.edit_mode);
    app
}

fn note_at(app: &App, i: usize) -> (u16, u16) {
    find(app, |t| t == Target::Note(i))
}

#[test]
fn in_edit_mode_a_click_on_a_note_puts_the_note_cursor_there() {
    let two = [(60, 0, STEP), (64, 4 * STEP, STEP)];
    let mut app = edit_app(&two);
    let at = note_at(&app, 0);
    click(&mut app, at);
    let roll = &app.nav.clip_view.piano_roll;
    assert!(roll.edit_mode, "the click left edit mode");
    assert_eq!((roll.edit_cursor, roll.cursor_note), (0, 60));
    assert_eq!(notes(&app), two.to_vec(), "the click changed a note");
    // The keys carry on from the clicked note: l is the next column's.
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.nav.clip_view.piano_roll.edit_cursor, 1);
}

#[test]
fn in_edit_mode_a_click_on_empty_space_only_leaves_it() {
    let mut app = edit_app(&[(60, 0, STEP)]);
    let at = cell(&app, 3, 67);
    click(&mut app, at);
    assert!(!app.nav.clip_view.piano_roll.edit_mode);
    assert_eq!(notes(&app), vec![(60, 0, STEP)], "the click that left drew a note");
}

#[test]
fn in_edit_mode_a_right_click_deletes_the_note_as_d() {
    let mut app = edit_app(&[(60, 0, STEP), (64, 4 * STEP, STEP)]);
    let at = note_at(&app, 1);
    drag(&mut app, MouseButton::Right, at, &[], KeyModifiers::NONE);
    assert!(app.nav.clip_view.piano_roll.edit_mode);
    assert_eq!(notes(&app), vec![(60, 0, STEP)]);
}

/// A selection being moved is put down first, as Esc puts it down — so a
/// right click deletes the one note clicked, never the whole selection.
#[test]
fn in_edit_mode_a_click_puts_a_moving_selection_down_first() {
    let mut app = edit_app(&[(60, 0, STEP), (64, 4 * STEP, STEP)]);
    let roll = &mut app.nav.clip_view.piano_roll;
    roll.edit_selected = vec![0, 1];
    roll.edit_sub = crate::state::EditSubMode::Moving;
    let at = note_at(&app, 1);
    drag(&mut app, MouseButton::Right, at, &[], KeyModifiers::NONE);
    let roll = &app.nav.clip_view.piano_roll;
    assert_eq!(roll.edit_sub, crate::state::EditSubMode::Navigate);
    assert!(roll.edit_selected.is_empty());
    assert_eq!(notes(&app), vec![(60, 0, STEP)], "the right click deleted the selection");
}

#[test]
fn in_edit_mode_a_click_outside_the_roll_leaves_it_and_acts() {
    let mut app = edit_app(&[(60, 0, STEP)]);
    let track = app.nav.track_cursor;
    let at = find(&app, |t| t == Target::Track(track, TrackElement::Mute));
    click(&mut app, at);
    assert!(!app.nav.clip_view.piano_roll.edit_mode);
    assert!(app.nav.tracks[track].muted, "the click did not mute as m does");
    assert_eq!(notes(&app), vec![(60, 0, STEP)]);
}

// ── The step grid ──

pub(crate) fn grid_app() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Sequencer);
    app.nav.clip_view_visible = true;
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::Sequencer;
    frame(&mut app);
    app
}

fn lane_steps(app: &App, lane: usize) -> Vec<bool> {
    let state = app.nav.current_track().unwrap().sequencer.as_deref().unwrap();
    state.pattern().lanes[lane].steps[..16].iter().map(|s| s.on).collect()
}

#[test]
fn a_click_on_a_step_is_n_on_it_and_a_drag_paints_the_row() {
    let mut clicked = grid_app();
    let at = find(&clicked, |t| t == Target::Step(2, 3));
    click(&mut clicked, at);

    let mut keyed = grid_app();
    keyed.sequencer_op(SeqOp::SelectLane(2));
    keyed.sequencer_op(SeqOp::SelectStep(3));
    press(&mut keyed, KeyCode::Char('n'));
    assert_eq!(lane_steps(&clicked, 2), lane_steps(&keyed, 2));
    assert!(lane_steps(&clicked, 2)[3]);
    assert_eq!(steps(&clicked), steps(&keyed));

    // From step 5 to step 8: four steps written, one undo step.
    let before = steps(&clicked);
    let (from, to) = (find(&clicked, |t| t == Target::Step(2, 4)), find(&clicked, |t| t == Target::Step(2, 7)));
    drag(&mut clicked, MouseButton::Left, from, &[to], KeyModifiers::NONE);
    assert_eq!(&lane_steps(&clicked, 2)[3..9], &[true, true, true, true, true, false]);
    assert_eq!(steps(&clicked), before + 1, "the paint was more than one step");

    // The right button clears them the way it went, as x does.
    let (from, to) = (find(&clicked, |t| t == Target::Step(2, 3)), find(&clicked, |t| t == Target::Step(2, 5)));
    drag(&mut clicked, MouseButton::Right, from, &[to], KeyModifiers::NONE);
    assert_eq!(&lane_steps(&clicked, 2)[3..8], &[false, false, false, true, true]);
}

#[test]
fn a_click_on_a_lane_name_picks_the_lane() {
    let mut app = grid_app();
    let at = find(&app, |t| t == Target::SeqLane(4));
    click(&mut app, at);
    let state = app.nav.current_track().unwrap().sequencer.as_deref().unwrap();
    assert_eq!(state.lane_cursor(), 4);
}

// ── Clips on the lanes ──

/// A synth track with a one-bar clip at bar 3, in the tracks pane.
pub(crate) fn lanes_app() -> App {
    let mut app = roll_app(&[(60, 0, STEP)]);
    let track = app.nav.track_cursor;
    app.nav.tracks[track].clips[0].start_tick = 2 * BAR;
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_selected = false;
    frame(&mut app);
    app
}

/// `x` moved along the lanes by `beats` beats' worth of columns.
pub(crate) fn beats_along(app: &App, x: u16, beats: i64) -> u16 {
    let ruler = app.mouse.hits.find(Target::Ruler).unwrap();
    let view = app.nav.timeline.window(&app.nav.tempo);
    let at = view.tick_at(usize::from(x - ruler.x), usize::from(ruler.width));
    ruler.x + view.column(at + beats * PPQ, usize::from(ruler.width)) as u16
}

pub(crate) fn clip(app: &App) -> (i64, i64) {
    let c = &app.nav.current_track().unwrap().clips[0];
    (c.start_tick, c.length_ticks)
}

/// Enter on the clip and the keys, a beat a press, then Esc.
fn keyed_clip(keys: &[(char, KeyModifiers)]) -> App {
    let mut app = lanes_app();
    press(&mut app, KeyCode::Enter);
    while app.nav.track_element != TrackElement::Clip(0) {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Enter);
    for &(key, modifiers) in keys {
        match modifiers {
            KeyModifiers::CONTROL => press_ctrl(&mut app, key),
            KeyModifiers::SHIFT => press_shift(&mut app, key),
            _ => press(&mut app, KeyCode::Char(key)),
        }
    }
    press(&mut app, KeyCode::Esc);
    app
}

#[test]
fn dragging_a_clip_moves_it_as_h_and_l_do_and_is_one_step() {
    let mut dragged = lanes_app();
    let track = dragged.nav.track_cursor;
    let from = find(&dragged, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&dragged, from.0, 8);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    let keyed = keyed_clip(&[('l', KeyModifiers::NONE); 8]);
    assert_eq!(clip(&dragged), (4 * BAR, BAR));
    assert_eq!(clip(&dragged), clip(&keyed));
    assert_eq!(steps(&dragged), 1);
    assert!(!dragged.nav.element_locked, "the drag left the clip held");
}

/// A flick across more beats than the undo history holds is still one
/// step, and one u puts the clip back.
#[test]
fn a_long_clip_flick_is_one_step() {
    let mut app = lanes_app();
    app.nav.timeline.bars = 64;
    frame(&mut app);
    let track = app.nav.track_cursor;
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 160);
    drag(&mut app, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    assert!(clip(&app).0 >= 2 * BAR + 100 * PPQ, "the clip went only to {}", clip(&app).0);
    assert_eq!(steps(&app), 1);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(clip(&app), (2 * BAR, BAR));
}

#[test]
fn dragging_a_clips_edges_stretches_and_trims_as_the_keys_do() {
    let mut dragged = lanes_app();
    let track = dragged.nav.track_cursor;
    let from = find(&dragged, |t| t == Target::ClipEdge(track, 0, Edge::Right));
    let to = beats_along(&dragged, from.0, 4);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    let keyed = keyed_clip(&[('L', KeyModifiers::SHIFT); 4]);
    assert_eq!(clip(&dragged), (2 * BAR, 2 * BAR));
    assert_eq!(clip(&dragged), clip(&keyed));

    let mut dragged = lanes_app();
    let from = find(&dragged, |t| t == Target::ClipEdge(track, 0, Edge::Left));
    let to = beats_along(&dragged, from.0, 2);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    let keyed = keyed_clip(&[('l', KeyModifiers::CONTROL); 2]);
    assert_eq!(clip(&dragged), (2 * BAR + 2 * PPQ, BAR - 2 * PPQ));
    assert_eq!(clip(&dragged), clip(&keyed));
}

#[test]
fn a_clip_drag_is_refused_where_the_keys_are() {
    // Frozen: the question Enter on the clip asks.
    let mut dragged = lanes_app();
    freeze(&mut dragged);
    let track = dragged.nav.track_cursor;
    let from = find(&dragged, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&dragged, from.0, 4);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    let mut keyed = lanes_app();
    freeze(&mut keyed);
    press(&mut keyed, KeyCode::Enter);
    keyed.nav.track_element = TrackElement::Clip(0);
    press(&mut keyed, KeyCode::Enter);
    assert!(dragged.nav.confirm_modal.open, "a frozen clip moved without asking");
    assert_eq!(dragged.nav.confirm_modal.message, keyed.nav.confirm_modal.message);
    assert_eq!(clip(&dragged), (2 * BAR, BAR));

    // A looped clip's front: the words ctrl+l says.
    let mut dragged = lanes_app();
    dragged.nav.tracks[track].clips[0].loop_ticks = Some(BAR);
    frame(&mut dragged);
    let from = find(&dragged, |t| t == Target::ClipEdge(track, 0, Edge::Left));
    let to = beats_along(&dragged, from.0, 1);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    assert_eq!(clip(&dragged), (2 * BAR, BAR));
    let said = dragged.live_status().unwrap_or_default().to_string();
    assert_eq!(said, "clip 1 loops \u{b7} o turns it off, then trim");

    // A neighbour is no wall: the clip passes it and lands beyond, the
    // neighbour untouched, as in any arranger.
    let mut dragged = lanes_app();
    let mut next = dragged.nav.tracks[track].clips[0].clone();
    next.start_tick = 4 * BAR;
    next.number = 2;
    dragged.nav.tracks[track].clips.push(next);
    frame(&mut dragged);
    let from = find(&dragged, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&dragged, from.0, 16);
    drag(&mut dragged, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    let spans: Vec<(i64, i64)> = dragged.nav.tracks[track].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect();
    assert_eq!(spans, vec![(4 * BAR, BAR), (6 * BAR, BAR)], "the clip did not pass its neighbour");
}

// ── The loop brace and the sections ──

#[test]
fn the_brace_drags_by_its_ends_and_its_middle() {
    let mut app = lanes_app();
    app.nav.loop_editor.set_region(0, 4 * BAR);
    app.nav.loop_editor.enabled = true;
    frame(&mut app);
    let from = find(&app, |t| t == Target::Brace(BracePart::End));
    let to = beats_along(&app, from.0, 8);
    drag(&mut app, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    assert_eq!((app.nav.loop_editor.start, app.nav.loop_editor.end), (0, 6 * BAR));
    assert_eq!(steps(&app), 1, "the brace's drag was more than one step");

    let from = find(&app, |t| t == Target::Brace(BracePart::Body));
    let to = beats_along(&app, from.0, 4);
    drag(&mut app, MouseButton::Left, from, &[(to, from.1)], KeyModifiers::NONE);
    assert_eq!((app.nav.loop_editor.start, app.nav.loop_editor.end), (BAR, 7 * BAR));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!((app.nav.loop_editor.start, app.nav.loop_editor.end), (0, 6 * BAR));
}

#[test]
fn a_click_on_a_section_is_its_jump() {
    let mut app = lanes_app();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('k'));
    for (bar, name) in [(0, "intro"), (2, "verse")] {
        app.nav.ruler.cursor = bar * BAR;
        press(&mut app, KeyCode::Char('a'));
        type_line(&mut app, name);
        press(&mut app, KeyCode::Enter);
    }
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('t'));
    frame(&mut app);
    let at = find(&app, |t| t == Target::Section(1));
    click(&mut app, at);
    assert_eq!(app.engine.transport.position_ticks(), 2 * BAR);
    assert!(app.live_status().unwrap_or_default().starts_with("at verse"), "{:?}", app.live_status());
}

// ── Keyboards ──

#[test]
fn a_click_on_a_pad_picks_it_as_a_played_key_does() {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Sampler);
    app.nav.clip_view_visible = true;
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::Pads;
    frame(&mut app);
    let (at, note) = {
        let at = find(&app, |t| matches!(t, Target::PianoKey(_, n) if n % 12 == 4));
        let Some((_, Target::PianoKey(_, note))) = app.mouse.hits.at(at.0, at.1) else { unreachable!() };
        (at, note)
    };
    click(&mut app, at);
    let sampler = app.nav.current_track().unwrap().sampler.as_deref().unwrap();
    assert_eq!(phosphor_app::sampler::SamplerState::pad_of_note(note), Some(sampler.cursor));
}
