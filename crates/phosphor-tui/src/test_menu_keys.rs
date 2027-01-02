//! Every right-click menu against the keys: each item's shown key is the
//! key it presses where it presses it — no stale label, no item running to
//! nowhere — and the menus added for a device's controls, a rack's slot,
//! an automation lane and a single clip's join each do what their key
//! does, opened the way a terminal reports a right-click.

use crossterm::event::{KeyCode, KeyModifiers};

use phosphor_app::state::context_menu::{Line, MenuAction, Scope, ALL, GRID};
use phosphor_app::state::note_card::Card;
use phosphor_app::state::{FxType, FxView, TrackElement};

use crate::app::context_menu::{keys_of, Spot};
use crate::app::App;
use crate::test_clip_editing::{beats, Lanes};
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{cell_of, handle_of, run, BIG};
use crate::test_sgr::{report, sgr};
use crate::ui::hit::{Control, List, Target};

const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

/// How a key is written on a menu line.
fn written((code, mods): (KeyCode, KeyModifiers)) -> String {
    match code {
        KeyCode::Char(' ') => "spc".into(),
        KeyCode::Char(c) if mods.contains(KeyModifiers::CONTROL) => format!("^{}", c.to_ascii_uppercase()),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Backspace => "\u{232b}".into(),
        other => format!("{other:?}"),
    }
}

/// A key a payload carries, as a menu line writes it.
fn char_key(c: char) -> String {
    match c {
        '\n' => "enter".into(),
        '\u{8}' => "\u{232b}".into(),
        c => c.to_string(),
    }
}

/// What the line for `action` in `scope`'s menu has to say its key is:
/// what the item presses, read off the same tables it presses from — or,
/// for the few items that are no key but a place's gesture or a cell's
/// name, the words for them. An action no rule knows fails the test: a
/// new item must say where its key comes from.
fn expected(action: MenuAction, scope: Scope) -> String {
    if let Some((spot, keys)) = keys_of(action, scope) {
        // Enter on a named cell is written as the cell's name.
        return match spot {
            Spot::Cell(TrackElement::PrePost) => "pst".into(),
            Spot::Cell(TrackElement::Mono) => "mono".into(),
            Spot::Cell(TrackElement::Fx) => "fx".into(),
            _ => keys.into_iter().map(written).collect::<Vec<_>>().join(" "),
        };
    }
    if let Some(key) = crate::app::roll_nav::roll_key(action) {
        return key.to_string();
    }
    match action {
        MenuAction::LoopKey(c)
        | MenuAction::RulerKey(c)
        | MenuAction::TakeKey(c)
        | MenuAction::NoteKey(c)
        | MenuAction::SoundKey(c)
        | MenuAction::RackKey(c)
        | MenuAction::PanelKey(c)
        | MenuAction::LaneKey(c) => char_key(c),
        MenuAction::NextBank => "L".into(),
        MenuAction::PrevBank => "H".into(),
        MenuAction::NextPatch => "l".into(),
        MenuAction::PrevPatch => "h".into(),
        // The razor's key, where a right-click gave the menu no place.
        MenuAction::SplitHere => "t".into(),
        // A place's paste, a double click's clip, the lanes' snap and grid.
        MenuAction::PasteHere | MenuAction::PasteSection => "p".into(),
        MenuAction::NewClip | MenuAction::PickBank | MenuAction::TypeValue => "dbl-click".into(),
        MenuAction::Snap => "#".into(),
        MenuAction::Grid => "`".into(),
        MenuAction::SetGrid(_) => String::new(),
        // The ruler's sections-row keys and the brace's Space L.
        MenuAction::AddSection => "a".into(),
        MenuAction::SongEnd => "e".into(),
        MenuAction::LoopBar => "spc l".into(),
        MenuAction::OpenMixer => "spc 4".into(),
        MenuAction::LowCut => "LC".into(),
        MenuAction::NoteCard(Card::Quantize) => "spc q".into(),
        MenuAction::NoteCard(Card::Groove) => ";".into(),
        MenuAction::NoteCard(_) | MenuAction::NoteTool(_) => String::new(),
        other => panic!("{other:?} in {scope:?}: no rule says what key it presses"),
    }
}

/// Every scope, with its lines.
fn every_menu() -> Vec<(Scope, &'static [Line])> {
    use Scope as S;
    let scopes = [
        S::Clip,
        S::Clips,
        S::Lane,
        S::Track,
        S::Return,
        S::Master,
        S::Mixer,
        S::Ruler,
        S::Brace,
        S::TempoRow,
        S::SignatureRow,
        S::ChordRow,
        S::Grid,
        S::Program,
        S::Roll,
        S::Take,
        S::Notes,
        S::Effect,
        S::Panel,
        S::Band,
        S::Instrument,
        S::Automation,
    ];
    scopes.into_iter().map(|s| (s, s.lines())).collect()
}

/// Each item's shown key is the key it presses, in every menu, and every
/// menu is reached by a scope.
#[test]
fn every_items_shown_key_is_the_key_it_presses() {
    let menus = every_menu();
    for table in ALL.iter().chain([&GRID]) {
        assert!(menus.iter().any(|(_, lines)| *lines == *table), "a menu no scope opens");
    }
    for (scope, lines) in menus {
        for line in lines {
            let Line::Item { action, label, key } = *line else { continue };
            assert_eq!(key, expected(action, scope), "{scope:?} \u{2014} \"{label}\" shows {key:?}");
        }
    }
}

// ── The new items, run ──

/// A right-click at `at`, the menu's line for `action` clicked, as a
/// terminal reports both.
fn choose(app: &mut App, size: (u16, u16), at: (u16, u16), action: MenuAction) {
    run(app, size, vec![sgr(&report(2, at, false)), sgr(&report(2, at, true))]);
    let menu = app.nav.context_menu.as_ref().unwrap_or_else(|| panic!("no menu opened at {at:?}"));
    let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).unwrap_or_else(|| panic!("{action:?} is not in the {:?} menu", menu.scope));
    let rect = app.mouse.hits.find(Target::ContextRow(line)).expect("the line is drawn");
    run(app, size, vec![sgr(&report(0, (rect.x + 1, rect.y), false)), sgr(&report(0, (rect.x + 1, rect.y), true))]);
}

/// A single clip's menu joins it with the clip after it, as `g` on the
/// held clip does — one clip left, both clips' notes in it, one undo step.
#[test]
fn a_single_clips_menu_joins_it_with_the_next() {
    let mut lanes = Lanes::new((140, 40));
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(BAR, 1, 64));
    lanes.frame();
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).expect("clip 1 drawn");
    let notes: usize = lanes.app.nav.tracks[a].clips.iter().map(|c| c.notes.len()).sum();
    let before = lanes.steps();
    choose(&mut lanes.app, (140, 40), (rect.x + 1, rect.y), MenuAction::JoinNext);
    let clips = &lanes.app.nav.tracks[a].clips;
    assert_eq!(clips.len(), 1, "the two clips were not joined: {}", lanes.status());
    assert_eq!(clips[0].notes.len(), notes, "the joined clip lost notes");
    assert_eq!(lanes.steps(), before + 1, "one undo step");
}

/// A dim "unlink" on a clip that is no linked copy says why and changes
/// nothing, rather than pressing its key.
#[test]
fn a_dim_unlink_says_why() {
    let mut lanes = Lanes::new((140, 40));
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.frame();
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).expect("clip drawn");
    let before = lanes.steps();
    choose(&mut lanes.app, (140, 40), (rect.x + 1, rect.y), MenuAction::Unlink);
    assert!(lanes.status().contains("not a linked copy"), "said {:?}", lanes.status());
    assert_eq!(lanes.steps(), before);
}

fn eq_app() -> App {
    let mut app = crate::test_mouse_controls::fx_app(&[FxType::Eq], true);
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

/// An EQ band's dot's menu switches the band, and types a value into it.
#[test]
fn an_eq_dots_menu_switches_the_band_and_types() {
    let mut app = eq_app();
    let dot = cell_of(&app, handle_of(&app, Control::EqParam(3, FxView::FREQ)));
    let on = app.nav.current_track().unwrap().fx_chain[0].params[3 * FxView::CONTROLS + FxView::ON];
    choose(&mut app, BIG, dot, MenuAction::PanelKey('o'));
    assert_eq!(app.nav.clip_view.fx.band, 3, "the menu was about band 4");
    assert_ne!(app.nav.current_track().unwrap().fx_chain[0].params[3 * FxView::CONTROLS + FxView::ON], on, "o switched it");
    let dot = cell_of(&app, handle_of(&app, Control::EqParam(3, FxView::FREQ)));
    choose(&mut app, BIG, dot, MenuAction::TypeValue);
    assert!(app.nav.input_modal.open, "no value asked for");
}

/// A rack slot's menu bypasses the slot and asks before deleting it.
#[test]
fn a_rack_slots_menu_runs_the_racks_keys() {
    let mut app = eq_app();
    let rect = app.mouse.hits.find(Target::Row(List::Rack, 0)).expect("slot drawn");
    choose(&mut app, BIG, (rect.x + 4, rect.y), MenuAction::RackKey('b'));
    assert!(app.nav.current_track().unwrap().fx_chain[0].bypass, "b bypassed it");
    let rect = app.mouse.hits.find(Target::Row(List::Rack, 0)).expect("slot drawn");
    choose(&mut app, BIG, (rect.x + 4, rect.y), MenuAction::RackKey('d'));
    assert!(app.nav.confirm_modal.open, "delete asks");
}

/// An instrument knob's menu types a value, and teaches a controller.
#[test]
fn an_instrument_knobs_menu_types_and_learns() {
    let mut app = crate::test_mouse_controls::inst_app(phosphor_app::state::InstrumentType::Juno60);
    frame_at(&mut app, BIG.0, BIG.1);
    let knob = app.mouse.hits.find(Target::Control(Control::Inst(12))).or_else(|| {
        app.nav.point_at_control(12, false);
        frame_at(&mut app, BIG.0, BIG.1);
        app.mouse.hits.find(Target::Control(Control::Inst(12)))
    });
    let rect = knob.expect("the cutoff knob drawn");
    choose(&mut app, BIG, (rect.x + 1, rect.y), MenuAction::TypeValue);
    assert!(app.nav.input_modal.open, "no value asked for");
    crate::test_support::press(&mut app, KeyCode::Esc);
    frame_at(&mut app, BIG.0, BIG.1);
    let rect = app.mouse.hits.find(Target::Control(Control::Inst(12))).expect("still drawn");
    choose(&mut app, BIG, (rect.x + 1, rect.y), MenuAction::PanelKey('M'));
    assert!(app.nav.midi_learn.armed.is_some(), "M armed a learn");
}

/// A mixer strip's menu renames it.
#[test]
fn a_mixer_strips_menu_renames_it() {
    let mut app = crate::test_mouse::app();
    crate::test_mouse::space(&mut app, '4');
    frame_at(&mut app, BIG.0, BIG.1);
    let strip = app.mouse.hits.spots().find_map(|(r, t)| matches!(t, Target::Mixer(crate::ui::hit::MixHit::Strip(_))).then_some(r)).expect("a strip");
    choose(&mut app, BIG, (strip.x + 1, strip.y), MenuAction::Rename);
    assert!(app.nav.input_modal.open, "no name asked for");
}

/// An automation lane's empty ground opens the lane's menu there, and "add
/// a point here" puts a point at the place right-clicked.
#[test]
fn an_automation_lanes_menu_adds_a_point_where_it_was_opened() {
    let mut lanes = Lanes::new((140, 40));
    let a = lanes.a;
    lanes.app.nav.track_cursor = a;
    crate::test_support::press_shift(&mut lanes.app, 'A');
    lanes.frame();
    let lane = lanes.app.mouse.hits.find(Target::Envelope(a)).expect("the lane drawn");
    let at = (lanes.column(2 * BAR), lane.y);
    choose(&mut lanes.app, (140, 40), at, MenuAction::LaneKey('a'));
    let points = lanes.app.nav.tracks[a].automation.shown_lane().map_or(0, |l| l.points.len());
    assert!(points >= 1, "no point was added: {}", lanes.status());
}
