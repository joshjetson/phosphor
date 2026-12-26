//! Snap and the magnet: a clip's edge within a column of another clip's
//! edge, the playhead or the brace is pulled onto it — by the mouse and by
//! the keys, at every zoom — and no further; `#` turns the grid and the
//! magnet off, the song keeps the switch, and an old song opens snapping.

use crossterm::event::{KeyCode, KeyModifiers};

use phosphor_app::state::magnet::Pull;
use phosphor_core::transport::Transport;

use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::press;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;

/// Off every grid line there is: no grid could land a clip here, so a
/// clip that does was pulled.
const ODD: i64 = 37;

fn zoomed(size: (u16, u16), zoom: &str) -> Lanes {
    let mut lanes = Lanes::new(size);
    for key in zoom.chars() {
        press(&mut lanes.app, KeyCode::Char(key));
    }
    lanes.app.nav.timeline.first_bar = 0;
    lanes.frame();
    lanes
}

fn snap(lanes: &Lanes, tick: i64) -> i64 {
    phosphor_app::state::razor::snap(lanes.app.clip_grid(), &lanes.app.nav.tempo, tick)
}

#[test]
fn the_magnet_pulls_within_a_column_and_not_beyond_at_every_zoom() {
    for size in [BIG, SMALL] {
        for zoom in ["", "z", "zz", "Z"] {
            let mut lanes = zoomed(size, zoom);
            // On the clip's own lane: the smallest screen shows one row.
            let a = lanes.a;
            // Long clips, so only the one edge asked about is near: zoomed
            // out, a bar is under two columns.
            let (edge, long) = (10 * BAR + ODD, 8 * BAR);
            lanes.lay(a, beats(0, 8, 60));
            lanes.lay(a, beats(edge, 8, 64));
            // The edge on screen: only what the player sees pulls.
            lanes.app.nav.timeline.first_bar = 10;
            lanes.frame();
            let cell = lanes.app.lane_cell();
            let at = format!("{size:?} zoom {zoom:?}, a column is {cell} ticks");
            let number = lanes.app.nav.tracks[a].clips[1].number;
            let met = Some(Pull::Clip { number, same_lane: true });
            let place = |raw: i64| lanes.app.snap_place(raw, &[0, long], a, &[(a, 0)]);
            // Its start a column either side of the other clip's start.
            assert_eq!(place(edge - cell), (edge, met), "{at}: a column before is pulled");
            assert_eq!(place(edge + cell), (edge, met), "{at}: a column after is pulled");
            // Its end a column short of it: the start goes a clip before.
            assert_eq!(place(edge - long - cell), (edge - long, met), "{at}: the end is pulled too");
            // A tick further and the grid has it.
            for raw in [edge - cell - 1, edge + cell + 1] {
                let (to, pull) = place(raw);
                assert_eq!((to, pull), (snap(&lanes, raw), None), "{at}: {raw} is past the pull");
                assert_ne!(to, edge, "{at}");
            }
        }
    }
}

/// The owner's case by the mouse: a clip dragged to the column another
/// track's clip starts in lands exactly on it, the bar saying so; half a
/// bar on — well past a column at these zooms — it lands on the grid.
#[test]
fn a_clip_dragged_near_another_tracks_clip_meets_it() {
    for size in [BIG, SMALL] {
        for zoom in ["", "z"] {
            let mut lanes = zoomed(size, zoom);
            let (a, b) = (lanes.a, lanes.b);
            let edge = 4 * BAR + ODD;
            lanes.lay(a, beats(0, 1, 60));
            // Another track where its row is on screen; the smallest screen
            // shows one row, and the clip's own lane stands in.
            let other = if size == BIG { b } else { a };
            lanes.lay(other, beats(edge, 1, 64));
            let at = format!("{size:?} zoom {zoom:?}");
            lanes.drag_clip(a, 0, (a, edge), KeyModifiers::NONE);
            assert_eq!(lanes.spans(a), vec![(edge, BAR)], "{at}: the clip did not meet the edge");
            assert!(lanes.status().contains("meets clip"), "{at}: {}", lanes.status());
            assert_eq!(lanes.steps(), 1, "{at}: the drag is one undo step");
            press(&mut lanes.app, KeyCode::Char('u'));
            assert_eq!(lanes.spans(a)[0], (0, BAR), "{at}");
            // Its end half a bar short of the other clip: the grid, and
            // nothing met.
            assert!(lanes.app.lane_cell() < BAR / 2, "{at}: the test wants a column under half a bar");
            lanes.drag_clip(a, 0, (a, edge - BAR - BAR / 2), KeyModifiers::NONE);
            let start = lanes.spans(a)[0].0;
            assert_ne!(start, edge - BAR, "{at}: pulled from half a bar away");
            assert_eq!(start, snap(&lanes, start), "{at}: not on the grid");
            assert!(!lanes.status().contains("meets"), "{at}: {}", lanes.status());
        }
    }
}

/// A clip's end dragged by its handle near a neighbour's start meets it.
#[test]
fn an_edge_dragged_near_a_neighbour_meets_it() {
    let mut lanes = zoomed(BIG, "");
    let a = lanes.a;
    let edge = 2 * BAR + ODD;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(edge, 1, 64));
    lanes.select(a, 0);
    lanes.frame();
    let rect = lanes.app.mouse.hits.find(crate::ui::hit::Target::ClipEdge(a, 0, crate::ui::hit::Edge::Right)).unwrap();
    let to = lanes.column(edge);
    crate::test_clip_drag::drag_on(&mut lanes.app, BIG, (rect.x, rect.y), (to, rect.y), KeyModifiers::NONE);
    assert_eq!(lanes.spans(a), vec![(0, edge), (edge, BAR)], "the end did not meet the neighbour");
    assert!(lanes.status().contains("meets clip 2"), "{}", lanes.status());
}

/// The keys: h and l stop once with an edge on the playhead, the next
/// press going on; with snap off they move a column and nothing stops
/// them.
#[test]
fn the_keys_stop_once_on_the_playhead_and_snap_off_moves_a_column() {
    for size in [BIG, SMALL] {
        let mut lanes = zoomed(size, "z");
        let a = lanes.a;
        lanes.lay(a, beats(0, 1, 60));
        let playhead = 2 * BAR + ODD;
        lanes.app.engine.transport.set_position(playhead);
        lanes.hold(a, 0);
        let mut starts = Vec::new();
        let mut said = Vec::new();
        for _ in 0..64 {
            press(&mut lanes.app, KeyCode::Char('l'));
            starts.push(lanes.spans(a)[0].0);
            said.push(lanes.status());
            if starts.last() > Some(&playhead) {
                break;
            }
        }
        let at = format!("{size:?}");
        let on = |s: i64| starts.iter().filter(|&&t| t == s).count();
        assert_eq!(on(playhead - BAR), 1, "{at}: its end never stopped on the playhead once: {starts:?}");
        assert_eq!(on(playhead), 1, "{at}: its start never stopped on the playhead once: {starts:?}");
        let stop = starts.iter().position(|&s| s == playhead - BAR).unwrap();
        assert_eq!(said[stop], "clip 1 on the playhead", "{at}");
        assert_eq!(lanes.steps(), 1, "{at}: the ride is one undo step");

        // Snap off: a column a press, past the playhead without a stop.
        press(&mut lanes.app, KeyCode::Char('u'));
        press(&mut lanes.app, KeyCode::Char('#'));
        assert!(!lanes.app.nav.clip_snap);
        assert!(lanes.status().starts_with("snap off"), "{at}: {}", lanes.status());
        lanes.hold(a, 0);
        let cell = lanes.app.lane_cell();
        for n in 1..=4 {
            press(&mut lanes.app, KeyCode::Char('l'));
            assert_eq!(lanes.spans(a)[0].0, n * cell, "{at}: press {n} with snap off");
        }
        lanes.app.engine.transport.set_position(5 * cell + 1);
        press(&mut lanes.app, KeyCode::Char('l'));
        assert_eq!(lanes.spans(a)[0].0, 5 * cell, "{at}: snap off stopped at the playhead");
    }
}

/// Snap off, the mouse puts a clip on the very tick under the pointer, and
/// nothing pulls it.
#[test]
fn snap_off_a_drag_lands_where_it_is_let_go() {
    for size in [BIG, SMALL] {
        let mut lanes = zoomed(size, "");
        let (a, b) = (lanes.a, lanes.b);
        lanes.lay(a, beats(0, 1, 60));
        lanes.lay(b, beats(4 * BAR + ODD, 1, 64));
        press(&mut lanes.app, KeyCode::Char('#'));
        lanes.frame();
        // A place the grid would move and a column from the other clip.
        let x = lanes.column(4 * BAR + ODD);
        let rect = lanes.app.mouse.hits.find(crate::ui::hit::Target::Track(a, phosphor_app::state::TrackElement::Clip(0))).unwrap();
        let from = rect.x + 1;
        let want = lanes.tick_at(x) - lanes.tick_at(from);
        crate::test_clip_drag::drag_on(&mut lanes.app, size, (from, rect.y), (x, rect.y), KeyModifiers::NONE);
        let at = format!("{size:?}");
        assert_eq!(lanes.spans(a), vec![(want, BAR)], "{at}: snap off moved it somewhere else");
        assert_ne!(want, 4 * BAR + ODD, "{at}: the test drag would meet the edge anyway");
        assert!(!lanes.status().contains("meets"), "{at}: {}", lanes.status());
    }
}

/// Snap off is said on the ruler for as long as it is off, and a click on
/// the words turns it back on, as `#` does.
#[test]
fn snap_off_is_on_the_ruler_and_a_click_there_turns_it_on() {
    for size in [BIG, SMALL] {
        let mut lanes = zoomed(size, "");
        assert!(!crate::test_support::screen(&lanes.app, size.0, size.1).contains("snap off"));
        press(&mut lanes.app, KeyCode::Char('#'));
        lanes.frame();
        let text = crate::test_support::screen(&lanes.app, size.0, size.1);
        let cue = lanes.app.mouse.hits.find(crate::ui::hit::Target::Action(crate::state::SpaceAction::ToggleSnap));
        let row = cue.and_then(|r| text.lines().nth(usize::from(r.y))).unwrap_or_default();
        // The short form on a narrow screen.
        let cue_words = if size.0 < 100 { "#off" } else { "snap off" };
        assert!(row.contains(cue_words), "{size:?}: no cue on the ruler:\n{text}");
        crate::test_mouse::click(&mut lanes.app, crate::ui::hit::Target::Action(crate::state::SpaceAction::ToggleSnap));
        assert!(lanes.app.nav.clip_snap, "{size:?}: the click did not snap again");
        // From the Space menu too.
        crate::test_mouse::space(&mut lanes.app, '#');
        assert!(!lanes.app.nav.clip_snap, "{size:?}: Space # did nothing");
        assert_eq!(lanes.steps(), 0, "{size:?}: the switch is a setting, not an undo step");
    }
}

/// The switch is kept with the song: saved off, it opens off; a song that
/// snaps writes nothing new, so an old song — which never wrote it — opens
/// snapping.
#[test]
fn snap_is_saved_with_the_song_and_old_songs_open_snapping() {
    let mut lanes = Lanes::new(BIG);
    let file = |app: &crate::app::App| phosphor_app::session::snapshot(&app.nav, &app.engine.transport);
    let on = phosphor_app::session::to_json(&file(&lanes.app)).unwrap();
    assert!(!on.contains("snap_off"), "a song that snaps wrote the switch");
    press(&mut lanes.app, KeyCode::Char('#'));
    let off = phosphor_app::session::to_json(&file(&lanes.app)).unwrap();
    assert!(off.contains("\"snap_off\": true"), "snap off was not saved");

    let dir = std::env::temp_dir().join(format!("phosphor-snap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("free.phos");
    assert!(lanes.app.do_save(&path.display().to_string()));
    let mut back = Lanes::new(BIG);
    back.app.do_load(&path.display().to_string());
    assert!(!back.app.nav.clip_snap, "snap off did not come back");

    // The old song: the same file as a song that snaps writes it.
    let old = path.with_file_name("old.phos");
    std::fs::write(&old, on).unwrap();
    back.app.do_load(&old.display().to_string());
    assert!(back.app.nav.clip_snap, "an old song opened with snap off");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Snap off frees the razor too: a click cuts at the column's own tick,
/// off every grid, and its keys step a column.
#[test]
fn snap_off_frees_the_razor() {
    for size in [BIG, SMALL] {
        let mut lanes = zoomed(size, "");
        let a = lanes.a;
        lanes.lay(a, beats(0, 4, 60));
        press(&mut lanes.app, KeyCode::Char('#'));
        press(&mut lanes.app, KeyCode::Char('t'));
        lanes.frame();
        let rect = lanes.app.mouse.hits.find(crate::ui::hit::Target::Track(a, phosphor_app::state::TrackElement::Clip(0))).unwrap();
        // A column whose first tick is off the grid.
        let x = (rect.x + 2..rect.right() - 1).find(|&x| snap(&lanes, lanes.tick_at(x)) != lanes.tick_at(x)).expect("every column on the grid");
        let at = crate::test_clip_drag::event;
        at(&mut lanes.app, crossterm::event::MouseEventKind::Moved, (x, rect.y), KeyModifiers::NONE);
        lanes.frame();
        at(&mut lanes.app, crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left), (x, rect.y), KeyModifiers::NONE);
        at(&mut lanes.app, crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left), (x, rect.y), KeyModifiers::NONE);
        assert_eq!(lanes.spans(a)[1].0, lanes.tick_at(x), "{size:?}: snap off still cut on the grid");
        let line = lanes.app.nav.razor.tick;
        press(&mut lanes.app, KeyCode::Char('l'));
        assert_eq!(lanes.app.nav.razor.tick, line + lanes.app.lane_cell(), "{size:?}: the razor's l is not a column");
    }
}

/// Snap, the grid, the click, the count-in and take mode are kept in the
/// song file: changing one leaves the song unsaved, so quitting asks.
#[test]
fn song_settings_leave_the_song_unsaved() {
    type Change = fn(&mut crate::app::App);
    let changes: [(&str, Change); 5] = [
        ("snap", |app| press(app, KeyCode::Char('#'))),
        ("grid", |app| press(app, KeyCode::Char('`'))),
        ("click", |app| crate::test_mouse::space(app, 'm')),
        ("count-in", |app| app.step_count_in(true)),
        ("take mode", |app| {
            app.nav.focused_pane = phosphor_app::state::Pane::Transport;
            app.nav.transport_ui.element = phosphor_app::state::TransportElement::RecordMode;
            press(app, KeyCode::Enter);
        }),
    ];
    for (what, change) in changes {
        let mut lanes = Lanes::new(BIG);
        lanes.app.nav.undo_stack.mark_saved();
        assert!(!lanes.app.nav.undo_stack.is_changed());
        change(&mut lanes.app);
        assert!(lanes.app.nav.undo_stack.is_changed(), "changing {what} left the song looking saved");
        lanes.app.request_quit();
        assert!(lanes.app.nav.confirm_modal.open, "quitting after {what} did not ask");
    }
}

/// The magnet pulls only to what is on screen: a clip scrolled off the
/// lanes' page pulls nothing.
#[test]
fn a_clip_off_screen_does_not_pull() {
    let mut lanes = zoomed(BIG, "");
    let (a, b) = (lanes.a, lanes.b);
    let edge = 30 * BAR + ODD;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(b, beats(edge, 1, 64));
    lanes.app.nav.timeline.first_bar = 0;
    lanes.frame();
    let cell = lanes.app.lane_cell();
    let (to, pull) = lanes.app.snap_place(edge - cell, &[0, BAR], a, &[(a, 0)]);
    assert_eq!((to, pull), (snap(&lanes, edge - cell), None), "a clip off the page pulled");
    lanes.app.nav.timeline.first_bar = 29;
    lanes.frame();
    assert_eq!(lanes.app.snap_place(edge - cell, &[0, BAR], a, &[(a, 0)]).0, edge, "on the page it does pull");
}
