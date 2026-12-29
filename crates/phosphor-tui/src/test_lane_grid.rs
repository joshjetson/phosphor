//! The lanes' grid: auto, or a note value chosen — triplets too. Chosen,
//! it is what a drag, the keys and the razor land on, at every zoom, from
//! each bar line across a change of meter; picked from the right-click
//! menu it is what `` ` `` sets; the song keeps it, and an old song opens
//! on auto.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::context_menu::{MenuAction, Scope};
use phosphor_app::state::lane_grid::LANE_GRIDS;
use phosphor_app::state::{LoopStep, TrackElement};
use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};
use phosphor_core::transport::Transport;

use crate::test_clip_drag::{drag_on, event};
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::press;
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;

/// Whether `tick` is on `grid`'s lines, counted from its bar line.
fn on_grid(lanes: &Lanes, grid: LoopStep, tick: i64) -> bool {
    grid.before(&lanes.app.nav.tempo, tick + 1) == tick
}

fn right_click(lanes: &mut Lanes, at: (u16, u16)) {
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Right), at, KeyModifiers::NONE);
    lanes.frame();
}

/// Click the menu's line for `action`, walking to it first if a small
/// screen has it scrolled away.
fn choose(lanes: &mut Lanes, action: MenuAction) {
    let menu = lanes.app.nav.context_menu.as_ref().expect("no menu is up");
    let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).expect("not in this menu");
    for _ in 0..menu.lines().len() {
        if lanes.app.mouse.hits.find(Target::ContextRow(line)).is_some() {
            break;
        }
        let down = lanes.app.nav.context_menu.as_ref().unwrap().cursor < line;
        press(&mut lanes.app, if down { KeyCode::Char('j') } else { KeyCode::Char('k') });
        lanes.frame();
    }
    let rect = lanes.app.mouse.hits.find(Target::ContextRow(line)).expect("the line is not drawn");
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    lanes.frame();
}

#[test]
fn picking_each_grid_from_the_menu_is_what_the_key_sets() {
    for size in [BIG, SMALL] {
        for (n, &grid) in LANE_GRIDS.iter().enumerate() {
            let mut menu = Lanes::new(size);
            let a = menu.a;
            menu.lay(a, beats(0, 1, 60));
            let rect = menu.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
            right_click(&mut menu, (rect.x + 1, rect.y));
            choose(&mut menu, MenuAction::Grid);
            let list = menu.app.nav.context_menu.as_ref().expect("the grid list did not open");
            assert_eq!(list.scope, Scope::Grid);
            assert_eq!(list.item(list.cursor), Some(MenuAction::SetGrid(None)), "the list is not on the grid in use");
            choose(&mut menu, MenuAction::SetGrid(grid));

            let mut keyed = Lanes::new(size);
            keyed.lay(keyed.a, beats(0, 1, 60));
            // From the tracks pane, with nothing selected, as from a clip.
            for _ in 0..(n + LANE_GRIDS.len()) % LANE_GRIDS.len() {
                press(&mut keyed.app, KeyCode::Char('`'));
            }
            let at = format!("{size:?} {grid:?}");
            assert_eq!(menu.app.nav.lane_grid, grid, "{at}: the menu set another grid");
            assert_eq!(keyed.app.nav.lane_grid, grid, "{at}: the key set another grid");
            if n > 0 {
                assert_eq!(menu.status(), keyed.status(), "{at}: they say different things");
            }
            assert_eq!(menu.steps(), 0, "{at}: the grid is a setting, not an undo step");
        }
    }
    // Space ` opens the list from the keys; Enter keeps the one under the
    // cursor, j walks it.
    let mut lanes = Lanes::new(BIG);
    crate::test_mouse::space(&mut lanes.app, '`');
    assert_eq!(lanes.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Grid));
    press(&mut lanes.app, KeyCode::Char('j'));
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(lanes.app.nav.lane_grid, Some(LoopStep::Bar));
}

/// Every chosen grid is what a drag lands on, at two zooms: on its line
/// nearest where the clip was let go.
#[test]
fn a_drag_lands_on_the_chosen_grid_at_every_zoom() {
    for size in [BIG, SMALL] {
        for zoom in ["", "z"] {
            for grid in LANE_GRIDS.iter().flatten().copied() {
                let mut lanes = Lanes::new(size);
                for key in zoom.chars() {
                    press(&mut lanes.app, KeyCode::Char(key));
                }
                lanes.app.nav.timeline.first_bar = 0;
                lanes.app.nav.lane_grid = Some(grid);
                let a = lanes.a;
                lanes.lay(a, beats(0, 1, 60));
                let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
                let from = rect.x + 1;
                let to = lanes.column(5 * BAR + PPQ / 3 + 7);
                let raw = lanes.tick_at(to) - lanes.tick_at(from);
                drag_on(&mut lanes.app, size, (from, rect.y), (to, rect.y), KeyModifiers::NONE);
                let start = lanes.spans(a)[0].0;
                let at = format!("{size:?} zoom {zoom:?} {grid:?}");
                assert_eq!(start, phosphor_app::state::razor::snap(grid, &lanes.app.nav.tempo, raw), "{at}");
                assert!(on_grid(&lanes, grid, start), "{at}: {start} is off the grid");
            }
        }
    }
}

/// A triplet grid across a change of meter: h/l step on it from each bar
/// line, so a bar of 7/8 holds its own triplets and the next bar starts
/// them afresh; the razor cuts on the same lines.
#[test]
fn the_keys_and_the_razor_step_a_triplet_grid_across_a_meter_change() {
    let mut lanes = Lanes::new(BIG);
    let map = TempoMap::new(
        vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
        vec![MeterPoint { tick: 0, sig: Signature::COMMON }, MeterPoint { tick: BAR, sig: Signature::new(7, 8).unwrap() }],
    );
    lanes.app.change_tempo_map(map, "tempo", None);
    lanes.app.nav.lane_grid = Some(LoopStep::QuarterT);
    lanes.app.engine.transport.set_position(20 * BAR);
    let a = lanes.a;
    lanes.lay(a, beats(BAR, 1, 60));
    lanes.hold(a, 0);
    let mut starts = Vec::new();
    for _ in 0..7 {
        press(&mut lanes.app, KeyCode::Char('l'));
        starts.push(lanes.spans(a)[0].0);
    }
    // The 7/8 bar runs 3840 to 7200: triplet quarters of 640 from 3840,
    // then the bar line, then 640s again from it.
    assert_eq!(starts, vec![4480, 5120, 5760, 6400, 7040, 7200, 7840]);
    press(&mut lanes.app, KeyCode::Esc);
    press(&mut lanes.app, KeyCode::Char('u'));

    // The razor on the same grid: its line steps the triplets too.
    lanes.select(a, 0);
    press(&mut lanes.app, KeyCode::Char('t'));
    let line = lanes.app.nav.razor.tick;
    press(&mut lanes.app, KeyCode::Char('l'));
    let stepped = lanes.app.nav.razor.tick;
    assert_eq!(stepped, LoopStep::QuarterT.after(&lanes.app.nav.tempo, line), "the razor's line left the grid");
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(lanes.spans(a)[1].0, stepped, "the razor cut off the grid");
    assert_eq!((stepped - BAR) % 640, 0, "a triplet line is not 640 ticks from the bar line");
}

/// Auto is what there always was: the grid follows the zoom.
#[test]
fn auto_follows_the_zoom_as_before() {
    let mut lanes = Lanes::new(BIG);
    assert_eq!(lanes.app.nav.lane_grid, None);
    let near = lanes.app.clip_grid();
    press(&mut lanes.app, KeyCode::Char('Z'));
    press(&mut lanes.app, KeyCode::Char('Z'));
    lanes.frame();
    assert_ne!(lanes.app.clip_grid(), near, "auto did not follow the zoom");
    lanes.app.nav.lane_grid = Some(LoopStep::EighthT);
    assert_eq!(lanes.app.clip_grid(), LoopStep::EighthT, "a chosen grid moved with the zoom");
}

/// The ruler names a chosen grid, a click there opens the list, and the
/// grid's lines are dotted in where they fit.
#[test]
fn a_chosen_grid_is_on_the_ruler_and_its_lines_are_drawn() {
    for size in [BIG, SMALL] {
        let mut lanes = Lanes::new(size);
        // Two bars across: a triplet quarter is two columns or more even
        // on the smallest screen.
        for _ in 0..3 {
            press(&mut lanes.app, KeyCode::Char('z'));
        }
        lanes.app.nav.timeline.first_bar = 0;
        lanes.frame();
        let before = crate::test_support::screen(&lanes.app, size.0, size.1);
        lanes.app.nav.lane_grid = Some(LoopStep::QuarterT);
        lanes.frame();
        let text = crate::test_support::screen(&lanes.app, size.0, size.1);
        // "grid 1/4T", or just "1/4T" on a narrow screen.
        let named = if size.0 < 100 { "1/4T" } else { "grid 1/4T" };
        assert!(text.contains(named), "{size:?}: the grid is not named:\n{text}");
        assert!(text.matches('\u{00b7}').count() > before.matches('\u{00b7}').count(), "{size:?}: no triplet lines drawn");
        crate::test_mouse::click(&mut lanes.app, Target::Action(crate::state::SpaceAction::LaneGrid));
        assert_eq!(lanes.app.nav.context_menu.as_ref().map(|m| m.scope), Some(Scope::Grid), "{size:?}");
    }
}

/// Zoomed out over a long song, the grid's tag leaves the bar numbers
/// whole: a number it would cover is left out, never cut — at 128 bars
/// `grid 1/16T` sat over the last numbers and left a stray digit.
#[test]
fn the_grid_tag_never_cuts_a_bar_number() {
    for size in [BIG, SMALL, (100, 30), (120, 30)] {
        let mut lanes = Lanes::new(size);
        let a = lanes.a;
        lanes.app.nav.tracks[a].clips.push(beats(127 * BAR, 1, 60));
        lanes.app.nav.tracks[a].order_clips();
        lanes.app.nav.lane_grid = Some(LoopStep::SixteenthT);
        for zoom in 0..8 {
            press(&mut lanes.app, KeyCode::Char('Z'));
            lanes.frame();
            let text = crate::test_support::screen(&lanes.app, size.0, size.1);
            let tag = if size.0 < 70 { "1/16T" } else { " grid 1/16T " };
            let Some(line) = text.lines().find(|l| l.contains(tag)) else { continue };
            let before = &line[..line.find(tag).unwrap()];
            let ruler = before.rsplit('\u{2502}').next().unwrap_or(before);
            let numbers: Vec<i64> = ruler.split_whitespace().filter_map(|t| t.parse().ok()).collect();
            for pair in numbers.windows(2) {
                assert!(pair[1] > pair[0], "{size:?} zoom {zoom}: the numbers run {numbers:?} — one is cut:\n{line}");
            }
            if let [.., last_but_one, last] = numbers[..] {
                let step = numbers[1] - numbers[0];
                assert_eq!(last - last_but_one, step, "{size:?} zoom {zoom}: the last number is cut:\n{line}");
            }
        }
    }
}

/// Kept with the song; an old song, which never says, opens on auto.
#[test]
fn the_grid_is_saved_with_the_song_and_old_songs_open_on_auto() {
    let mut lanes = Lanes::new(BIG);
    let json = |app: &crate::app::App| phosphor_app::session::to_json(&phosphor_app::session::snapshot(&app.nav, &app.engine.transport)).unwrap();
    let old = json(&lanes.app);
    assert!(!old.contains("lane_grid"), "auto wrote the grid");
    lanes.app.nav.lane_grid = Some(LoopStep::SixteenthT);
    assert!(json(&lanes.app).contains("\"lane_grid\": \"1/16T\""));
    let dir = std::env::temp_dir().join(format!("phosphor-grid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("triplets.phos");
    assert!(lanes.app.do_save(&path.display().to_string()));
    let mut back = Lanes::new(BIG);
    back.app.do_load(&path.display().to_string());
    assert_eq!(back.app.nav.lane_grid, Some(LoopStep::SixteenthT));
    let older = dir.join("old.phos");
    std::fs::write(&older, old).unwrap();
    back.app.do_load(&older.display().to_string());
    assert_eq!(back.app.nav.lane_grid, None, "an old song did not open on auto");
    let _ = std::fs::remove_dir_all(&dir);
}
