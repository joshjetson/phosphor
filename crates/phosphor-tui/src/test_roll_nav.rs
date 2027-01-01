//! Getting about a long clip in the piano roll: zoom, the overview strip,
//! the wheel, following the playhead, going to a bar and stepping between
//! a track's clips without leaving the roll.

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane, PianoRollFocus, RollZoom, TrackElement};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::{frame, frame_at, mouse, H, W};
use crate::test_support::{press, press_shift, type_line};
use crate::ui::hit::Target;

const BAR: i64 = 4 * Transport::PPQ;

/// A synth track holding a 64-bar clip, a 4-bar one and a 16-bar one, a
/// note at the top of each bar, the first open in the roll with the roll
/// focused, browsing.
fn app() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let track = app.nav.track_cursor;
    for (start, bars) in [(0, 64), (64 * BAR, 4), (72 * BAR, 16)] {
        let number = app.nav.tracks[track].clips.len() + 1;
        let notes = (0..bars)
            .map(|b| phosphor_core::clip::NoteSnapshot::new(60 + (b % 12) as u8, 100, b * BAR, Transport::PPQ))
            .collect();
        app.nav.tracks[track].clips.push(crate::state::Clip {
            number,
            width: (bars * 4) as u16,
            has_content: true,
            start_tick: start,
            length_ticks: bars * BAR,
            notes,
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        });
    }
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_selected = true;
    app.nav.track_element = TrackElement::Clip(0);
    app.nav.open_clip_view(track, 0);
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
    frame(&mut app);
    app
}

/// The first place on the last frame that `wanted` picks, read at its cell.
fn find(app: &App, (w, h): (u16, u16), wanted: impl Fn(Target) -> bool) -> Option<(u16, u16)> {
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).find(|&(x, y)| app.mouse.hits.at(x, y).is_some_and(|(_, t)| wanted(t)))
}

/// A cell of the note grid, a little way in.
fn grid_cell(app: &App) -> (u16, u16) {
    let (x, y) = find(app, (W, H), |t| matches!(t, Target::RollCell { .. })).expect("no grid on the screen");
    (x + 6, y + 2)
}

/// The window the roll shows: its first column and how many.
fn window(app: &App) -> (usize, usize) {
    let pr = &app.nav.clip_view.piano_roll;
    (pr.scroll_x, pr.visible_columns)
}

fn cursor_in_view(app: &App) -> bool {
    let pr = &app.nav.clip_view.piano_roll;
    (pr.scroll_x..pr.scroll_x + pr.visible_columns).contains(&pr.column)
}

/// The mouse event a terminal's SGR report `ESC [ < cb ; x ; y M` reads as
/// — what crossterm makes of the bytes iTerm2 sends: 64/65 the wheel, 66/67
/// sideways, plus 4 for Shift, 8 for Alt, 16 for Ctrl.
fn sgr_wheel(cb: u8, (x, y): (u16, u16)) -> Event {
    let kind = match (cb & 0b11) | ((cb & 0b1100_0000) >> 4) {
        4 => MouseEventKind::ScrollUp,
        5 => MouseEventKind::ScrollDown,
        6 => MouseEventKind::ScrollLeft,
        7 => MouseEventKind::ScrollRight,
        other => panic!("not a wheel: {other}"),
    };
    let mut modifiers = KeyModifiers::NONE;
    for (bit, m) in [(4, KeyModifiers::SHIFT), (8, KeyModifiers::ALT), (16, KeyModifiers::CONTROL)] {
        if cb & bit != 0 {
            modifiers |= m;
        }
    }
    Event::Mouse(MouseEvent { kind, column: x, row: y, modifiers })
}

/// Events through the real loop's door, a frame after each as the loop
/// draws one.
fn drain(app: &mut App, events: Vec<Event>) {
    for event in events {
        let mut one = Some(event);
        app.drain_input((W, H), || one.take());
        frame(app);
    }
}

/// `z` and `Z` walk the ladder about the cursor, which stays on screen at
/// every rung; zooming is never an undo step.
#[test]
fn zoom_keeps_the_cursor_in_view_and_is_never_undone() {
    let mut app = app();
    for _ in 0..40 {
        press(&mut app, KeyCode::Char('l'));
    }
    frame(&mut app);
    let edit = app.nav.undo_stack.edit_id();
    let opening = window(&app).1;
    press_shift(&mut app, 'Z');
    frame(&mut app);
    assert!(window(&app).1 > opening, "Z showed no more");
    assert!(cursor_in_view(&app));
    for _ in 0..12 {
        press_shift(&mut app, 'Z');
        frame(&mut app);
        assert!(cursor_in_view(&app), "Z lost the cursor at {:?}", window(&app));
    }
    assert_eq!(app.nav.clip_view.piano_roll.zoom, RollZoom::Fit);
    for _ in 0..14 {
        press(&mut app, KeyCode::Char('z'));
        frame(&mut app);
        assert!(cursor_in_view(&app), "z lost the cursor at {:?}", window(&app));
    }
    assert_eq!(window(&app).1, 2, "one beat of eighths");
    assert_eq!(app.nav.undo_stack.edit_id(), edit, "a zoom went on the undo stack");
    assert!(!app.nav.undo_stack.can_undo());
}

/// `w` shows the whole 64 bars, the header numbers bars, and `w` again
/// goes back to the view it left.
#[test]
fn whole_clip_shows_every_bar_and_goes_back() {
    let mut app = app();
    let before = window(&app);
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app);
    let pr = &app.nav.clip_view.piano_roll;
    assert_eq!((pr.scroll_x, pr.visible_columns), (0, pr.column_count));
    assert!(pr.digits_go_to_bars());
    // Every bar's note is drawn somewhere on the grid.
    let drawn = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| matches!(app.mouse.hits.at(x, y), Some((_, Target::Note(_))))).count();
    assert!(drawn >= 64, "only {drawn} note cells drawn");
    let screen = crate::test_support::screen(&app, W, H);
    assert!(screen.contains("bars 1-64 of 64"), "{screen}");
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app);
    assert_eq!(window(&app), before);
}

/// The overview strip: a click away from the box centres the window
/// there, a drag carries the box, a drag on its end zooms.
#[test]
fn the_overview_moves_and_zooms_the_window() {
    let mut app = app();
    let strip = app.mouse.hits.find(Target::Overview).expect("no overview strip");
    let count = app.nav.clip_view.piano_roll.column_count;
    // A click three quarters along: the window centred there.
    let at = (strip.x + strip.width * 3 / 4, strip.y);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
    frame(&mut app);
    let (first, cols) = window(&app);
    let middle = first + cols / 2;
    assert!(middle.abs_diff(count * 3 / 4) <= cols, "the window is at {first}, not near {}", count * 3 / 4);
    assert!(cursor_in_view(&app));
    // Carried back towards the start.
    let (b0, _) = crate::ui::roll_overview::box_cells(
        &phosphor_app::state::RollWindow { first, cols, cells: 1 },
        count,
        usize::from(strip.width),
    );
    let grab = (strip.x + b0 as u16 + 1, strip.y);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), grab, KeyModifiers::NONE);
    let to = (strip.x + 5, strip.y);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
    frame(&mut app);
    assert!(window(&app).0 < first / 2, "the drag left the window at {:?}", window(&app));
    // Its right end dragged right: more of the clip shows, from the same start.
    let (first, cols) = window(&app);
    let (_, b1) = crate::ui::roll_overview::box_cells(
        &phosphor_app::state::RollWindow { first, cols, cells: 1 },
        count,
        usize::from(strip.width),
    );
    let end = (strip.x + b1 as u16 - 1, strip.y);
    let wider = (strip.x + strip.width / 2, strip.y);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), end, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), wider, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), wider, KeyModifiers::NONE);
    frame(&mut app);
    assert_eq!(window(&app).0, first, "the left end moved");
    assert!(window(&app).1 > cols * 3, "the right end did not zoom out: {:?}", window(&app));
    assert!(!app.nav.undo_stack.can_undo(), "the strip made an undo step");
}

/// The horizontal wheel and Shift with the wheel, as the terminal's bytes
/// arrive through the real loop, scroll the window; the plain wheel still
/// walks the pitches.
#[test]
fn the_sideways_wheel_and_shift_wheel_scroll_the_window() {
    let mut app = app();
    let at = grid_cell(&app);
    let (first, _) = window(&app);
    drain(&mut app, (0..6).map(|_| sgr_wheel(67, at)).collect());
    let (after, cols) = window(&app);
    assert!(after >= first + 6 * (cols / 8).max(1), "six notches right moved {first} to {after}");
    assert!(cursor_in_view(&app), "the cursor was left behind");
    drain(&mut app, (0..2).map(|_| sgr_wheel(66, at)).collect());
    assert!(window(&app).0 < after, "the wheel left did nothing");
    // Shift and the wheel down: right; Shift and up: left.
    let before = window(&app).0;
    drain(&mut app, vec![sgr_wheel(65 + 4, at), sgr_wheel(65 + 4, at)]);
    assert!(window(&app).0 > before, "Shift+wheel did not scroll");
    // The plain wheel moves the pitch cursor and leaves the window be.
    let (pitch, scroll) = (app.nav.clip_view.piano_roll.cursor_note, window(&app).0);
    drain(&mut app, vec![sgr_wheel(64, at)]);
    assert_eq!(window(&app).0, scroll);
    assert_ne!(app.nav.clip_view.piano_roll.cursor_note, pitch);
    // Ctrl with the wheel up zooms in about the pointer.
    let cols = window(&app).1;
    drain(&mut app, vec![sgr_wheel(64 + 16, at)]);
    assert!(window(&app).1 < cols, "Ctrl+wheel did not zoom");
}

/// While the song plays the window turns its page with the playhead; a
/// hand scroll pauses that until `g`.
#[test]
fn the_window_follows_the_playhead_until_a_hand_scroll() {
    let mut app = app();
    let mut snap = app.engine.transport.snapshot();
    snap.playing = true;
    snap.position_ticks = 20 * BAR;
    app.follow_roll(&snap);
    let (first, cols) = window(&app);
    let playhead = (20 * 8) as usize;
    assert!((first..first + cols).contains(&playhead), "the page {first}+{cols} misses column {playhead}");
    // Scrolled back by hand: the page stays where the player put it.
    app.wheel_roll_along(false);
    let put = window(&app).0;
    snap.position_ticks = 40 * BAR;
    app.follow_roll(&snap);
    assert_eq!(window(&app).0, put);
    frame(&mut app);
    assert!(crate::test_support::screen(&app, W, H).contains("follow paused"));
    // `g` goes to the playhead and follows again.
    press(&mut app, KeyCode::Char('g'));
    snap.position_ticks = 50 * BAR;
    app.follow_roll(&snap);
    let (first, cols) = window(&app);
    assert!((first..first + cols).contains(&(50 * 8)), "g did not bring following back");
}

/// A note held by the mouse while the song plays on past the window: the
/// page stays put under the pointer, and the note lands where it is let
/// go rather than a page away.
#[test]
fn a_mouse_drag_keeps_its_page_while_the_song_plays() {
    let mut app = app();
    // The note of bar 2, on screen at the opening width.
    let pitch = 61;
    let at = find(&app, (W, H), |t| matches!(t, Target::Note(1))).expect("bar 2's note is not drawn");
    let first = window(&app).0;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    let mut snap = app.engine.transport.snapshot();
    snap.playing = true;
    snap.position_ticks = 30 * BAR;
    app.follow_roll(&snap);
    frame(&mut app);
    assert_eq!(window(&app).0, first, "the page turned under a held note");
    let to = (at.0 + 9, at.1);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
    app.follow_roll(&snap);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
    frame(&mut app);
    let note = &app.nav.active_clip().unwrap().notes[1];
    assert_eq!(note.note, pitch);
    assert!(note.start_tick > BAR && note.start_tick < 2 * BAR, "the note went to tick {}", note.start_tick);
    // Let go, the page follows the playhead again.
    app.follow_roll(&snap);
    assert_ne!(window(&app).0, first);
}

/// At the opening width the digits jump to columns, past column 99 too,
/// and the column numbers there never run together; only zoomed far out
/// do they ask for a bar.
#[test]
fn digits_keep_their_meaning_until_zoomed_far_out() {
    let mut app = app();
    for _ in 0..120 {
        press(&mut app, KeyCode::Char('l'));
    }
    frame(&mut app);
    assert!(!app.nav.clip_view.piano_roll.digits_go_to_bars());
    press(&mut app, KeyCode::Char('5'));
    assert!(!app.nav.input_modal.open, "a digit at the opening width asked for a bar");
    let screen = crate::test_support::screen(&app, W, H);
    assert!(!screen.contains("100101"), "column numbers ran together:\n{screen}");
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app);
    press(&mut app, KeyCode::Char('5'));
    assert!(app.nav.input_modal.open, "zoomed out, a digit did not ask for a bar");
}

/// `G` asks for a bar; the cursor lands on its first column, the window
/// starting there. A bar outside the clip is refused in words.
#[test]
fn go_to_bar_lands_on_the_bar() {
    let mut app = app();
    press_shift(&mut app, 'G');
    assert!(app.nav.input_modal.open);
    type_line(&mut app, "17");
    press(&mut app, KeyCode::Enter);
    frame(&mut app);
    let pr = &app.nav.clip_view.piano_roll;
    assert_eq!(pr.column, 16 * 8);
    assert_eq!(pr.scroll_x, 16 * 8);
    press_shift(&mut app, 'G');
    type_line(&mut app, "99");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.clip_view.piano_roll.column, 16 * 8);
    assert!(app.live_status().is_some_and(|s| s.contains("outside")));
}

/// `)` and `(` step to the track's next and previous clips without
/// leaving the roll; the zoom stays and the lanes' cursor comes along.
#[test]
fn next_and_previous_clip_keep_the_zoom() {
    let mut app = app();
    press_shift(&mut app, 'Z');
    press_shift(&mut app, 'Z');
    frame(&mut app);
    let zoom = app.nav.clip_view.piano_roll.zoom;
    press(&mut app, KeyCode::Char(')'));
    frame(&mut app);
    let track = app.nav.track_cursor;
    assert_eq!(app.nav.clip_view_target, Some((track, 1)));
    assert_eq!(app.nav.track_element, TrackElement::Clip(1));
    assert_eq!(app.nav.focused_pane, Pane::ClipView);
    assert_eq!(app.nav.clip_view.piano_roll.zoom, zoom);
    assert_eq!(app.nav.clip_view.piano_roll.total_beats, 16);
    press(&mut app, KeyCode::Char(')'));
    press(&mut app, KeyCode::Char(')'));
    frame(&mut app);
    assert_eq!(app.nav.clip_view_target, Some((track, 2)), "past the last clip");
    // The ◀ over the roll is `(`.
    let back = find(&app, (W, H), |t| t == Target::RollClip(false)).expect("no ◀ on the screen");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), back, KeyModifiers::NONE);
    frame(&mut app);
    assert_eq!(app.nav.clip_view_target, Some((track, 1)));
    press(&mut app, KeyCode::Char('('));
    frame(&mut app);
    assert_eq!(app.nav.clip_view_target, Some((track, 0)));
    assert_eq!(app.nav.clip_view.piano_roll.zoom, zoom);
}

/// The strip's right-click menu runs the roll's own keys.
#[test]
fn the_strip_menu_zooms_as_z_does() {
    let mut app = app();
    let strip = app.mouse.hits.find(Target::Overview).unwrap();
    let cols = window(&app).1;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Right), (strip.x + 2, strip.y), KeyModifiers::NONE);
    frame(&mut app);
    assert!(app.nav.context_menu.is_some(), "no menu on the strip");
    press(&mut app, KeyCode::Char('z'));
    frame(&mut app);
    assert!(app.nav.context_menu.is_none());
    assert!(window(&app).1 < cols, "zoom in from the menu did nothing");
}

/// A 64-bar clip on the smallest screen: zoomed out whole, every key and
/// the wheel work, nothing panics, and every grid cell clicks to a column
/// on screen.
#[test]
fn a_64_bar_clip_at_60_by_16() {
    let mut app = app();
    frame_at(&mut app, 60, 16);
    assert!(app.mouse.hits.find(Target::Overview).is_none(), "the strip takes a row the grid needs");
    for key in ['w', 'l', 'l', 'z', 'Z', 'Z', 'w', 'w'] {
        if key.is_ascii_uppercase() { press_shift(&mut app, key) } else { press(&mut app, KeyCode::Char(key)) }
        frame_at(&mut app, 60, 16);
        assert!(cursor_in_view(&app), "{key} lost the cursor");
    }
    press(&mut app, KeyCode::Char('w'));
    frame_at(&mut app, 60, 16);
    let pr = &app.nav.clip_view.piano_roll;
    assert_eq!(pr.visible_columns, pr.column_count);
    let (first, last) = (pr.scroll_x, pr.scroll_x + pr.visible_columns);
    let mut seen = 0;
    for y in 0..16 {
        for x in 0..60 {
            if let Some((_, Target::RollCell { col, .. })) = app.mouse.hits.at(x, y) {
                assert!((first..last).contains(&usize::from(col)), "cell {x},{y} reads column {col}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "no grid at 60x16");
}
