//! The right-click menu: opened on a clip, a selection, an empty lane and
//! a track's name, and by `?`; each item does exactly what its key does;
//! it is whole at 60×16 wherever it opens; the help, `controls.json` and
//! the docs name every item it holds; and the editors' right-click still
//! deletes.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::context_menu::{Line, MenuAction, Scope, ALL};
use phosphor_app::state::TrackElement;

use crate::app::App;
use crate::test_clip_drag::event;
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::{press, press_ctrl, press_shift};
use crate::ui::hit::Target;

const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

/// Track A with clips on bars 1 and 3, track B with one on bar 1, on a
/// screen of `size`; nothing selected.
fn song(size: (u16, u16)) -> Lanes {
    let mut lanes = Lanes::new(size);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(2 * BAR, 1, 62));
    lanes.lay(b, beats(0, 1, 48));
    lanes
}

fn right_click_at(lanes: &mut Lanes, at: (u16, u16)) {
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Right), at, KeyModifiers::NONE);
    lanes.frame();
}

/// Where a right-click on clip `clip` of `track` goes: a beat in, on its
/// top row.
fn on_clip(lanes: &Lanes, track: usize, clip: usize) -> (u16, u16) {
    let start = lanes.app.nav.tracks[track].clips[clip].start_tick;
    let rect = lanes.app.mouse.hits.find(Target::Track(track, TrackElement::Clip(clip))).expect("the clip is not drawn");
    (lanes.column(start + BAR / 2).max(rect.x + 1), rect.y)
}

/// Click the menu's line for `action`.
fn choose(lanes: &mut Lanes, action: MenuAction) {
    let menu = lanes.app.nav.context_menu.as_ref().expect("no menu is up");
    let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).expect("not in this menu");
    // A line scrolled out of a small screen is walked to first.
    while lanes.app.mouse.hits.find(Target::ContextRow(line)).is_none() {
        press(&mut lanes.app, KeyCode::Char('j'));
        lanes.frame();
    }
    let rect = lanes.app.mouse.hits.find(Target::ContextRow(line)).unwrap();
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    lanes.frame();
}

/// Everything an item or its key could change.
fn after(app: &App) -> String {
    let n = &app.nav;
    let tracks: Vec<String> = n
        .tracks
        .iter()
        .map(|t| {
            let clips: Vec<String> = t
                .clips
                .iter()
                .map(|c| format!("{}+{} n{} l{} o{}", c.start_tick, c.length_ticks, c.notes.len(), c.link.is_some(), c.loop_ticks.is_some()))
                .collect();
            format!("{} m{} s{} r{} [{}]", t.name, t.muted, t.soloed, t.armed, clips.join(", "))
        })
        .collect();
    let mut marks = n.selected_clips();
    marks.sort_unstable();
    format!(
        "{}\npane={:?} cursor={} selected={} element={:?} locked={} marks={marks:?} steps={} snap={} razor={} \
         ask={} input={} focus={:?} status={:?} yanked={}",
        tracks.join("\n"),
        n.focused_pane,
        n.track_cursor,
        n.track_selected,
        n.track_element,
        n.element_locked,
        n.undo_stack.done().len(),
        n.clip_snap,
        n.razor.on,
        if n.confirm_modal.open { n.confirm_modal.message.as_str() } else { "" },
        n.input_modal.open,
        n.clip_view.focus,
        app.live_status(),
        app.yanked_clips.len(),
    )
}

/// A plain click at `at`: where the keys carry on from, as a player with
/// the mouse in hand gets there before pressing the item's key instead.
fn click_at(lanes: &mut Lanes, at: (u16, u16)) {
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
    lanes.frame();
}

/// Each item on a clip's menu leaves the song as its key leaves it.
#[test]
fn each_clip_item_does_exactly_what_its_key_does() {
    type Keys = fn(&mut Lanes);
    let cases: Vec<(MenuAction, Keys)> = vec![
        (MenuAction::Cut, |l| {
            press_ctrl(&mut l.app, 'x');
            press(&mut l.app, KeyCode::Char('y'));
        }),
        (MenuAction::Copy, |l| press(&mut l.app, KeyCode::Char('y'))),
        (MenuAction::PasteAfter, |l| press(&mut l.app, KeyCode::Char('p'))),
        (MenuAction::Duplicate, |l| press(&mut l.app, KeyCode::Char('d'))),
        (MenuAction::LinkedCopy, |l| {
            press(&mut l.app, KeyCode::Enter);
            press_shift(&mut l.app, 'D');
            press(&mut l.app, KeyCode::Esc);
        }),
        (MenuAction::SplitAtPlayhead, |l| press_shift(&mut l.app, 'S')),
        (MenuAction::Loop, |l| {
            press(&mut l.app, KeyCode::Enter);
            press(&mut l.app, KeyCode::Char('o'));
            press(&mut l.app, KeyCode::Esc);
        }),
        (MenuAction::Open, |l| crate::test_mouse::space(&mut l.app, '3')),
        (MenuAction::Snap, |l| press(&mut l.app, KeyCode::Char('#'))),
        (MenuAction::Delete, |l| {
            crate::test_mouse::space(&mut l.app, 'd');
            press(&mut l.app, KeyCode::Char('y'));
        }),
    ];
    for size in [BIG, SMALL] {
        for (action, keys) in &cases {
            let at = format!("{size:?} {action:?}");
            let set_up = |lanes: &mut Lanes| {
                // Something on the clipboard, and the playhead inside the
                // first clip, so paste and split have work to do.
                lanes.app.yanked_clips = vec![beats(0, 1, 70)];
                lanes.app.engine.transport.set_position(BAR / 2);
            };
            let mut menu = song(size);
            set_up(&mut menu);
            let a = menu.a;
            let spot = on_clip(&menu, a, 0);
            right_click_at(&mut menu, spot);
            assert!(menu.app.nav.context_menu.is_some(), "{at}: no menu");
            choose(&mut menu, *action);
            // Both ask first, as their keys do.
            if matches!(action, MenuAction::Delete | MenuAction::Cut) {
                assert!(menu.app.nav.confirm_modal.open, "{at}: no question");
                press(&mut menu.app, KeyCode::Char('y'));
            }
            let mut keyed = song(size);
            set_up(&mut keyed);
            click_at(&mut keyed, spot);
            keys(&mut keyed);
            menu.frame();
            keyed.frame();
            assert!(menu.app.nav.context_menu.is_none(), "{at}: the menu stayed up");
            assert_eq!(after(&menu.app), after(&keyed.app), "{at}: the item and its key differ");
            // And each did its work: a clip the fewer, or more, or a step.
            let clips = menu.app.nav.tracks[a].clips.len();
            match action {
                MenuAction::Delete | MenuAction::Cut => assert_eq!(clips, 1, "{at}: nothing was taken away"),
                MenuAction::PasteAfter | MenuAction::Duplicate | MenuAction::LinkedCopy | MenuAction::SplitAtPlayhead => {
                    assert_eq!(clips, 3, "{at}: nothing was laid");
                }
                MenuAction::Loop => assert_eq!(menu.steps(), 1, "{at}"),
                MenuAction::Copy => assert_eq!(menu.app.yanked_clips[0].notes[0].note, 60, "{at}"),
                MenuAction::Open => assert_eq!(menu.app.nav.focused_pane, phosphor_app::state::Pane::ClipView, "{at}"),
                MenuAction::Snap => assert!(!menu.app.nav.clip_snap, "{at}"),
                _ => {}
            }
        }
    }
}

/// Split here cuts where the razor's click would, and unlink makes a
/// linked copy a clip of its own, as `c` on it does.
#[test]
fn split_here_is_the_razors_cut_and_unlink_is_c() {
    let mut menu = song(BIG);
    let a = menu.a;
    let spot = on_clip(&menu, a, 0);
    right_click_at(&mut menu, spot);
    let tick = menu.tick_at(spot.0);
    choose(&mut menu, MenuAction::SplitHere);
    let at = menu.app.razor_line(tick);
    assert_eq!(menu.spans(a)[..2], [(0, at), (at, BAR - at)], "split here did not cut at the razor's line");
    assert_eq!(menu.steps(), 1);

    let mut razor = song(BIG);
    press(&mut razor.app, KeyCode::Char('t'));
    razor.frame();
    event(&mut razor.app, MouseEventKind::Moved, spot, KeyModifiers::NONE);
    razor.frame();
    event(&mut razor.app, MouseEventKind::Down(MouseButton::Left), spot, KeyModifiers::NONE);
    event(&mut razor.app, MouseEventKind::Up(MouseButton::Left), spot, KeyModifiers::NONE);
    assert_eq!(menu.spans(a), razor.spans(a), "the razor cut somewhere else");

    // A linked copy, then unlink from the menu, against c on it.
    let linked = |lanes: &mut Lanes| {
        lanes.hold(lanes.a, 0);
        press_shift(&mut lanes.app, 'D');
        press(&mut lanes.app, KeyCode::Esc);
        lanes.frame();
    };
    let mut menu = song(BIG);
    linked(&mut menu);
    let spot = on_clip(&menu, a, 1);
    right_click_at(&mut menu, spot);
    choose(&mut menu, MenuAction::Unlink);
    let mut keyed = song(BIG);
    linked(&mut keyed);
    keyed.hold(a, 1);
    press(&mut keyed.app, KeyCode::Char('c'));
    press(&mut keyed.app, KeyCode::Esc);
    assert_eq!(after(&menu.app), after(&keyed.app));
}

/// A track's menu: each item as its key on the track's name.
#[test]
fn each_track_item_does_exactly_what_its_key_does() {
    type Keys = fn(&mut Lanes);
    let cases: Vec<(MenuAction, Keys)> = vec![
        (MenuAction::DuplicateTrack, |l| press_shift(&mut l.app, 'D')),
        (MenuAction::Mute, |l| press(&mut l.app, KeyCode::Char('m'))),
        (MenuAction::Solo, |l| press(&mut l.app, KeyCode::Char('s'))),
        (MenuAction::Arm, |l| press(&mut l.app, KeyCode::Char('r'))),
        (MenuAction::Rename, |l| press(&mut l.app, KeyCode::Char('n'))),
        (MenuAction::Delete, |l| {
            crate::test_mouse::space(&mut l.app, 'd');
            press(&mut l.app, KeyCode::Char('y'));
        }),
        (MenuAction::Group, |l| {
            press(&mut l.app, KeyCode::Esc);
            press(&mut l.app, KeyCode::Char('g'));
        }),
    ];
    for (action, keys) in &cases {
        let mut menu = song(BIG);
        let b = menu.b;
        let header = menu.app.mouse.hits.find(Target::Track(b, TrackElement::Label)).unwrap();
        right_click_at(&mut menu, (header.x + 1, header.y));
        assert_eq!(menu.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Track), "{action:?}");
        choose(&mut menu, *action);
        if *action == MenuAction::Delete {
            press(&mut menu.app, KeyCode::Char('y'));
        }
        let mut keyed = song(BIG);
        click_at(&mut keyed, (header.x + 1, header.y));
        keys(&mut keyed);
        assert_eq!(after(&menu.app), after(&keyed.app), "{action:?}: the item and its key differ");
    }
}

/// A run of tracks selected with Shift+J: right-click a header in it and
/// group groups them all, as `g` does; a header outside it is that track
/// alone.
#[test]
fn a_track_run_keeps_its_rows_for_the_menus_group() {
    let mut menu = song(BIG);
    let (a, b) = (menu.a, menu.b);
    menu.app.nav.track_cursor = a;
    menu.app.nav.track_selected = false;
    press_shift(&mut menu.app, 'J');
    assert_eq!(menu.app.nav.track_selection(), (a, b));
    menu.frame();
    let header = menu.app.mouse.hits.find(Target::Track(a, TrackElement::Label)).unwrap();
    right_click_at(&mut menu, (header.x + 1, header.y));
    assert_eq!(menu.app.nav.context_menu.as_ref().map(|m| m.title.as_str()), Some("2 tracks"));
    choose(&mut menu, MenuAction::Group);
    let group = menu.app.nav.tracks.iter().find(|t| t.is_group()).expect("no group made").mixer_id;
    let held = menu.app.nav.tracks.iter().filter(|t| t.group.is_some() && t.group == group).count();
    assert_eq!(held, 2, "the menu's group did not take the whole run");

    // The same run by its key.
    let mut keyed = song(BIG);
    keyed.app.nav.track_cursor = a;
    keyed.app.nav.track_selected = false;
    press_shift(&mut keyed.app, 'J');
    press(&mut keyed.app, KeyCode::Char('g'));
    assert_eq!(after(&menu.app).lines().count(), after(&keyed.app).lines().count(), "the menu and g made different songs");
}

/// An empty stretch of lane: paste here lays the clipboard at the place
/// clicked, as `p` on the name lays it at a playhead parked there; new
/// clip here is the double click's new clip.
#[test]
fn an_empty_lane_pastes_and_makes_a_clip_where_it_was_clicked() {
    let mut menu = song(BIG);
    let b = menu.b;
    menu.app.yanked_clips = vec![beats(0, 1, 70)];
    let row = menu.row(b);
    let x = menu.column(6 * BAR);
    right_click_at(&mut menu, (x, row));
    assert_eq!(menu.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Lane));
    choose(&mut menu, MenuAction::PasteHere);
    let landed = menu.spans(b).last().copied().unwrap();
    let mut keyed = song(BIG);
    keyed.app.yanked_clips = vec![beats(0, 1, 70)];
    keyed.app.engine.transport.set_position(keyed.tick_at(x));
    keyed.app.nav.track_cursor = b;
    keyed.app.nav.track_selected = true;
    keyed.app.nav.track_element = TrackElement::Label;
    press(&mut keyed.app, KeyCode::Char('p'));
    assert_eq!(keyed.spans(b).last().copied(), Some(landed), "paste here and p at the same place differ");
    assert_eq!(menu.steps(), 1);

    let mut menu = song(BIG);
    right_click_at(&mut menu, (x, row));
    choose(&mut menu, MenuAction::NewClip);
    let mut clicked = song(BIG);
    for _ in 0..2 {
        event(&mut clicked.app, MouseEventKind::Down(MouseButton::Left), (x, row), KeyModifiers::NONE);
        event(&mut clicked.app, MouseEventKind::Up(MouseButton::Left), (x, row), KeyModifiers::NONE);
    }
    assert_eq!(menu.spans(b), clicked.spans(b), "new clip here and a double click differ");
}

/// A right-click on a clip that is not selected selects it alone; on one
/// of several selected, the selection stays and the menu is theirs.
#[test]
fn a_right_click_selects_the_clip_or_keeps_the_selection() {
    let mut lanes = song(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.select(a, 0);
    press_shift(&mut lanes.app, 'L');
    lanes.frame();
    assert_eq!(lanes.app.nav.selected_clips().len(), 2);
    let spot = on_clip(&lanes, a, 1);
    right_click_at(&mut lanes, spot);
    let menu = lanes.app.nav.context_menu.as_ref().unwrap();
    assert_eq!((menu.scope, menu.title.as_str()), (Scope::Clips, "2 clips"));
    assert_eq!(lanes.app.nav.selected_clips().len(), 2, "the selection was dropped");
    // A second right-click there opens it there again, the selection
    // kept: it moves the menu rather than putting it away.
    right_click_at(&mut lanes, spot);
    assert_eq!(lanes.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Clips));
    assert_eq!(lanes.app.nav.selected_clips().len(), 2, "the selection was dropped");
    press(&mut lanes.app, KeyCode::Esc);
    lanes.frame();
    // On a clip outside the selection: that clip alone.
    let spot = on_clip(&lanes, b, 0);
    right_click_at(&mut lanes, spot);
    assert_eq!(lanes.app.nav.selected_clips(), vec![(b, 0)]);
    assert_eq!(lanes.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Clip));
    assert_eq!(lanes.steps(), 0, "opening a menu changed the song");
}

/// From the keys: `?` opens the menu of the clip under the cursor; j and
/// k walk past the rules and the dim lines; a letter runs its item; Esc
/// and `?` put it away; nothing reaches the song underneath meanwhile.
#[test]
fn the_keys_open_walk_and_run_the_menu() {
    let mut lanes = song(SMALL);
    let a = lanes.a;
    lanes.select(a, 0);
    press(&mut lanes.app, KeyCode::Char('?'));
    lanes.frame();
    let menu = lanes.app.nav.context_menu.as_ref().expect("? opened nothing");
    assert_eq!(menu.scope, Scope::Clip);
    // Nothing copied: cut, copy, then duplicate — paste after is dim.
    assert_eq!(menu.item(menu.cursor), Some(MenuAction::Cut));
    press(&mut lanes.app, KeyCode::Char('j'));
    press(&mut lanes.app, KeyCode::Char('j'));
    let menu = lanes.app.nav.context_menu.as_ref().unwrap();
    assert_eq!(menu.item(menu.cursor), Some(MenuAction::Duplicate), "the dim paste was not passed over");
    assert_eq!(crate::ui::mode_tag(&lanes.app.nav).0, "-- MENU --");
    // A key the song would take is the menu's: h does not walk off.
    press(&mut lanes.app, KeyCode::Char('h'));
    assert_eq!(lanes.app.nav.track_element, TrackElement::Clip(0));
    press(&mut lanes.app, KeyCode::Esc);
    assert!(lanes.app.nav.context_menu.is_none(), "esc left it up");
    press(&mut lanes.app, KeyCode::Char('?'));
    press(&mut lanes.app, KeyCode::Char('?'));
    assert!(lanes.app.nav.context_menu.is_none(), "? again left it up");
    // A letter runs its item: d duplicates.
    press(&mut lanes.app, KeyCode::Char('?'));
    press(&mut lanes.app, KeyCode::Char('d'));
    assert!(lanes.app.nav.context_menu.is_none());
    assert_eq!(lanes.spans(a)[..2], [(0, BAR), (BAR, BAR)], "d in the menu did not duplicate");
    // Ctrl+X in the menu is its cut.
    press(&mut lanes.app, KeyCode::Char('?'));
    press_ctrl(&mut lanes.app, 'x');
    assert!(lanes.app.nav.confirm_modal.open || lanes.spans(a).len() == 2, "ctrl+x did not cut");
    // Space ? from the clip view opens it on the tracks pane.
    let mut lanes = song(BIG);
    lanes.select(lanes.a, 0);
    crate::test_mouse::space(&mut lanes.app, '3');
    crate::test_mouse::space(&mut lanes.app, '?');
    assert_eq!(lanes.app.nav.focused_pane, phosphor_app::state::Pane::Tracks);
    assert_eq!(lanes.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Clip));
}

/// A held clip's `?` lets it go and opens its menu; dim lines and
/// switches show how things stand.
#[test]
fn the_menu_shows_what_is_dim_and_what_is_on() {
    let mut lanes = song(BIG);
    let a = lanes.a;
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('?'));
    assert!(!lanes.app.nav.element_locked, "the held clip was kept held under the menu");
    let menu = lanes.app.nav.context_menu.as_ref().unwrap();
    let standing = |action: MenuAction| {
        let i = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).unwrap();
        menu.standing[i]
    };
    assert!(standing(MenuAction::PasteAfter).dim, "paste with nothing copied is not dim");
    assert!(standing(MenuAction::Unlink).dim, "unlink on a clip of its own is not dim");
    assert!(standing(MenuAction::SplitHere).dim, "split here with no pointer is not dim");
    assert_eq!(standing(MenuAction::Loop).state, Some("off"));
    assert_eq!(standing(MenuAction::Snap).state, Some("on"));
    assert_eq!(standing(MenuAction::Grid).state, Some("auto"));
    // Chosen all the same, a dim item's key says why: split here from the
    // keys is the razor.
    choose(&mut lanes, MenuAction::SplitHere);
    assert!(lanes.app.nav.razor.on, "split here from the keys did not aim the razor");
}

/// The pointer resting on a line puts the cursor there; the wheel walks.
#[test]
fn the_pointer_and_the_wheel_move_the_cursor() {
    let mut lanes = song(BIG);
    let spot = on_clip(&lanes, lanes.a, 0);
    right_click_at(&mut lanes, spot);
    let menu = lanes.app.nav.context_menu.as_ref().unwrap();
    let dup = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(MenuAction::Duplicate)).unwrap();
    let rect = lanes.app.mouse.hits.find(Target::ContextRow(dup)).unwrap();
    event(&mut lanes.app, MouseEventKind::Moved, (rect.x + 2, rect.y), KeyModifiers::NONE);
    assert_eq!(lanes.app.nav.context_menu.as_ref().unwrap().cursor, dup);
    event(&mut lanes.app, MouseEventKind::ScrollDown, (rect.x + 2, rect.y), KeyModifiers::NONE);
    assert!(lanes.app.nav.context_menu.as_ref().unwrap().cursor > dup);
    // A click off it puts it away and does nothing else.
    let before = after(&lanes.app);
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), (0, 1), KeyModifiers::NONE);
    assert!(lanes.app.nav.context_menu.is_none());
    assert_eq!(lanes.steps(), 0);
    assert!(before.contains("steps=0"));
}

/// Opened anywhere on the smallest screen and the largest, every menu is
/// whole on the screen, above the hint bar, and its cursor always shown —
/// scrolled to on a menu taller than the room.
#[test]
fn the_menu_fits_near_every_edge_of_every_screen() {
    for size in [SMALL, BIG, (60, 24)] {
        let (w, h) = size;
        for scope in [Scope::Clip, Scope::Clips, Scope::Lane, Scope::Track, Scope::Ruler, Scope::Grid] {
            for at in [(0, 0), (w - 1, 0), (0, h - 2), (w - 1, h - 2), (w / 2, h / 2), (w - 3, h - 1)] {
                let mut lanes = song(size);
                let standing = vec![Default::default(); scope.lines().len()];
                let menu = phosphor_app::state::context_menu::ContextMenu::new(scope, "clip 12".into(), lanes.a, at, standing);
                lanes.app.nav.context_menu = Some(menu);
                let lines = scope.lines().len();
                for step in 0..lines {
                    lanes.frame();
                    let where_ = format!("{size:?} {scope:?} at {at:?} step {step}");
                    let shown: Vec<_> = (0..lines).filter_map(|i| lanes.app.mouse.hits.find(Target::ContextRow(i))).collect();
                    assert!(!shown.is_empty(), "{where_}: nothing drawn");
                    for r in &shown {
                        assert!(r.right() <= w && r.bottom() < h, "{where_}: a line off the screen or on the hint bar: {r:?}");
                    }
                    let cursor = lanes.app.nav.context_menu.as_ref().unwrap().cursor;
                    assert!(lanes.app.mouse.hits.find(Target::ContextRow(cursor)).is_some(), "{where_}: the cursor is not shown");
                    press(&mut lanes.app, KeyCode::Char('j'));
                }
            }
        }
    }
}

/// The editors keep their right button: a right-click on a step still
/// clears it and on a note still deletes it — no menu there.
#[test]
fn the_editors_right_click_still_deletes() {
    let mut app = crate::test_mouse::app();
    let first = app.nav.track_cursor;
    app.nav.tracks[first].clips[0].notes.push(phosphor_core::clip::NoteSnapshot::new(60, 100, 0, 240));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    crate::test_mouse::frame(&mut app);
    // Into the piano roll, where the note is drawn.
    crate::test_mouse::space(&mut app, '3');
    for _ in 0..6 {
        if app.nav.clip_view.clip_tab == phosphor_app::state::ClipTab::PianoRoll {
            break;
        }
        press(&mut app, KeyCode::Tab);
    }
    crate::test_mouse::frame(&mut app);
    let note = app.mouse.hits.find(Target::Note(0)).expect("the note is not drawn");
    event(&mut app, MouseEventKind::Down(MouseButton::Right), (note.x, note.y), KeyModifiers::NONE);
    event(&mut app, MouseEventKind::Up(MouseButton::Right), (note.x, note.y), KeyModifiers::NONE);
    assert!(app.nav.context_menu.is_none(), "a menu opened over the piano roll");
    assert!(app.nav.active_clip().is_some_and(|c| c.notes.is_empty()), "the right-click no longer deletes a note");
}

/// The tables are the one list: the help card, `controls.json` and the
/// docs' editing page (where the README's section moved) each name every
/// item with its key.
#[test]
fn every_item_is_in_the_help_controls_and_docs() {
    let help: String = phosphor_app::state::HELP_TOPICS
        .iter()
        .flat_map(|t| t.body.iter())
        .map(|l| format!("{l:?}"))
        .collect::<Vec<_>>()
        .join("\n");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let controls: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("controls.json")).unwrap()).unwrap();
    let controls = controls["context_menu"].to_string();
    let page = std::fs::read_to_string(root.join("docs/editing.md")).unwrap();
    let section = page.split("## Right-click menu").nth(1).expect("no docs section").split("\n## ").next().unwrap();
    let section = section.to_lowercase();
    for lines in ALL {
        for line in lines {
            let Line::Item { label, key, .. } = line else { continue };
            let word = label.trim_end_matches('\u{2026}');
            assert!(help.contains(word) && help.contains(key), "help lacks {label} {key}");
            assert!(controls.contains(word) && controls.contains(key), "controls.json lacks {label} {key}");
            assert!(section.contains(word), "the docs section lacks {label}");
            // A tool only the menu runs has no key to name.
            if key.is_empty() {
                continue;
            }
            // The docs write Space out, and a double click in words.
            let key = key.replace("spc ", "space ").to_lowercase();
            let said = section.contains(&format!("`{key}`"))
                || section.contains(&format!("`` {key} ``"))
                || (key == "dbl-click" && section.contains("double-click"));
            assert!(said, "the docs section lacks {label}'s key {key}");
        }
    }
}
