//! The ruler making sense to a musician who opens it cold: what it is and
//! what each row is for said on the screen, a value typed the way a hand
//! types it landing where it belongs, every change said with the bars it
//! reaches, the bar grid and the top bar following a signature, and the
//! mouse on every cell of every row. Each bug the owner met is here first.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::context_menu::{MenuAction, Scope};
use phosphor_app::state::ruler::RulerRow;
use phosphor_core::midi_fx::Follow;

use crate::test_clip_drag::event;
use crate::test_clip_editing::{Lanes, BIG, SMALL};
use crate::test_support::{press, screen, type_line};
use crate::ui::hit::Target;

const PPQ: i64 = phosphor_core::transport::Transport::PPQ;
const BAR: i64 = 4 * PPQ;

fn open(size: (u16, u16)) -> Lanes {
    let mut lanes = Lanes::new(size);
    press(&mut lanes.app, KeyCode::Char(' '));
    press(&mut lanes.app, KeyCode::Char('t'));
    assert!(lanes.app.nav.ruler.open);
    lanes.frame();
    lanes
}

/// `a`, the value, Enter.
fn add(lanes: &mut Lanes, value: &str) {
    press(&mut lanes.app, KeyCode::Char('a'));
    assert!(lanes.app.nav.input_modal.open, "a asked for nothing");
    type_line(&mut lanes.app, value);
    press(&mut lanes.app, KeyCode::Enter);
    lanes.frame();
}

/// `l` until the cursor is on `bar` (counted from one).
fn to_bar(lanes: &mut Lanes, bar: i64) {
    while lanes.app.nav.tempo.bar_at(lanes.app.nav.ruler.cursor) + 1 < bar {
        press(&mut lanes.app, KeyCode::Char('l'));
    }
    lanes.frame();
}

fn sigs(lanes: &Lanes) -> Vec<(i64, String)> {
    lanes.app.nav.tempo.meters().iter().map(|p| (p.tick, p.sig.to_string())).collect()
}

fn tempos(lanes: &Lanes) -> Vec<(i64, u32)> {
    lanes.app.nav.tempo.tempos().iter().map(|p| (p.tick, p.centibpm)).collect()
}

fn click(lanes: &mut Lanes, at: (u16, u16), button: MouseButton) {
    event(&mut lanes.app, MouseEventKind::Down(button), at, KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Up(button), at, KeyModifiers::NONE);
    lanes.frame();
}

/// The cells of `row` on the strip over the lanes, left to right — every
/// one of them taking a click as that row.
fn strip_cells(lanes: &Lanes, row: RulerRow) -> (u16, std::ops::Range<u16>) {
    let y = lanes.app.mouse.hits.find(Target::Strip(row)).unwrap_or_else(|| panic!("{row:?} takes no click")).y;
    let lanes_x = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
    let xs = lanes_x.x..lanes_x.right();
    for x in xs.clone() {
        assert_eq!(lanes.app.mouse.hits.at(x, y).map(|(_, t)| t), Some(Target::Strip(row)), "{row:?} at {x}");
    }
    (y, xs)
}

/// A click on a row's name, at the left, picks that row and keeps the bar.
#[test]
fn a_click_on_a_rows_name_picks_the_row() {
    let mut lanes = open(BIG);
    to_bar(&mut lanes, 5);
    for row in RulerRow::ALL {
        let (y, _) = strip_cells(&lanes, row);
        click(&mut lanes, (2, y), MouseButton::Left);
        assert_eq!(lanes.app.nav.ruler.row, row);
        assert_eq!(lanes.app.nav.ruler.cursor, 4 * BAR, "the name moved the cursor");
        assert!(lanes.app.nav.ruler.open);
    }
}

/// The owner opened the ruler, typed 3/4 and nothing happened: the strip
/// opens on the tempo row, which refused it as a tempo. A signature typed
/// there is a signature, put on the sig row at that bar.
#[test]
fn a_signature_typed_on_the_tempo_row_lands_on_the_sig_row() {
    let mut lanes = open(BIG);
    assert_eq!(lanes.app.nav.ruler.row, RulerRow::Tempo);
    add(&mut lanes, "3/4");
    assert_eq!(sigs(&lanes), vec![(0, "3/4".into())], "{}", lanes.status());
    assert_eq!(lanes.app.nav.ruler.row, RulerRow::Signature, "the cursor stayed on the tempo row");
    assert_eq!(lanes.status(), "3/4 for the whole song \u{00b7} 3 beats a bar");
    assert_eq!(tempos(&lanes), vec![(0, 12_000)], "the tempo moved");
}

/// "3 4", "6-8", a bare "5": refused before, read now.
#[test]
fn a_signature_is_read_the_way_a_hand_types_it() {
    let mut lanes = open(BIG);
    press(&mut lanes.app, KeyCode::Char('j'));
    add(&mut lanes, "3 4");
    to_bar(&mut lanes, 5);
    add(&mut lanes, "6-8");
    to_bar(&mut lanes, 7);
    add(&mut lanes, "5");
    let at = |bar: i64| lanes.app.nav.tempo.bar_start(bar - 1);
    assert_eq!(
        sigs(&lanes),
        vec![(0, "3/4".into()), (at(5), "6/8".into()), (at(7), "5/8".into())],
        "{}",
        lanes.status()
    );
}

/// A refusal says how to fix it, on one line of the smallest terminal.
#[test]
fn a_refusal_says_how_and_fits_the_line() {
    let mut lanes = open(SMALL);
    add(&mut lanes, "fast");
    let said = lanes.status();
    assert!(said.contains("128") && said.chars().count() <= 60, "{said}");
    press(&mut lanes.app, KeyCode::Char('j'));
    add(&mut lanes, "3x4");
    let said = lanes.status();
    assert!(said.contains("3/4") && said.chars().count() <= 60, "{said}");
    assert_eq!(sigs(&lanes), vec![(0, "4/4".into())]);
}

/// The owner changed the tempo and the whole song changed: at bar 1 it is
/// the song's tempo, and now it says so.
#[test]
fn the_tempo_at_bar_1_says_it_is_the_whole_songs() {
    let mut lanes = open(BIG);
    press(&mut lanes.app, KeyCode::Char('a'));
    lanes.frame();
    assert!(screen(&lanes.app, 140, 40).contains("song tempo \u{00b7} from bar 1"), "the field does not say whose tempo");
    type_line(&mut lanes.app, "140");
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(tempos(&lanes), vec![(0, 14_000)]);
    assert_eq!(lanes.status(), "song tempo now 140 \u{00b7} every bar");
}

/// A tempo at bar 9 leaves bars 1-8 alone, and says so.
#[test]
fn a_tempo_at_bar_9_leaves_bars_1_to_8_alone() {
    let mut lanes = open(BIG);
    to_bar(&mut lanes, 9);
    press(&mut lanes.app, KeyCode::Char('a'));
    lanes.frame();
    assert!(screen(&lanes.app, 140, 40).contains("tempo from bar 9"));
    type_line(&mut lanes.app, "140");
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(tempos(&lanes), vec![(0, 12_000), (8 * BAR, 14_000)]);
    let map = &lanes.app.nav.tempo;
    assert!((0..8 * BAR).step_by(PPQ as usize).all(|t| map.centibpm_at(t) == 12_000), "bars 1-8 moved");
    assert_eq!(lanes.status(), "tempo 140 from bar 9 \u{00b7} bars 1\u{2013}8 stay 120");
}

/// 3/4 from bar 5: the bars after it are shorter, drawn narrower on the
/// lanes, renumbered, followed by the engine and named on the top bar
/// when the playhead is there.
#[test]
fn a_signature_at_bar_5_reflows_the_bars_and_the_playback() {
    let mut lanes = open(BIG);
    press(&mut lanes.app, KeyCode::Char('j'));
    to_bar(&mut lanes, 5);
    add(&mut lanes, "3/4");
    assert_eq!(lanes.status(), "3/4 from bar 5 \u{00b7} bars 1\u{2013}4 stay 4/4");
    let map = std::sync::Arc::clone(&lanes.app.nav.tempo);
    assert_eq!(map.bar_start(5), 4 * BAR + 3 * PPQ, "bar 6 does not start three beats after bar 5");
    let width = |bar: i64| lanes.column(map.bar_start(bar)) - lanes.column(map.bar_start(bar - 1));
    assert!(width(6) < width(3), "a 3/4 bar is drawn as wide as a 4/4 one");
    let sent = lanes.app.drain_mixer_commands();
    assert!(
        sent.iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::SetTempoMap(m) if m.bar_start(5) == map.bar_start(5))),
        "the engine was not given the new bars"
    );
    let top = |lanes: &Lanes| screen(&lanes.app, 140, 40).lines().next().unwrap_or("").to_string();
    assert!(top(&lanes).contains("4/4"), "{}", top(&lanes));
    lanes.app.engine.transport.set_position(map.bar_start(5));
    assert!(top(&lanes).contains("3/4"), "the top bar does not follow the playhead: {}", top(&lanes));
}

/// Opened cold, every row says what it is for and its key; the cursor's
/// row names its bar. At 60×16 the one folded line says the cursor row's.
#[test]
fn every_empty_row_says_what_it_is_for() {
    let lanes = open(BIG);
    let shown = screen(&lanes.app, 140, 40);
    for row in RulerRow::ALL {
        let help = phosphor_app::state::ruler::row_help(row);
        assert!(shown.contains(help), "{row:?} does not say {help:?}:\n{shown}");
    }
    assert!(shown.contains("bar 1"), "the cursor's bar is not named:\n{shown}");
    let small = screen(&lanes.app, 60, 16);
    assert!(small.contains("the whole song"), "the folded line says nothing:\n{small}");
    assert!(small.lines().all(|l| l.chars().count() <= 60));
}

/// A row with something on it stops explaining itself.
#[test]
fn a_row_with_a_change_stops_explaining() {
    let mut lanes = open(BIG);
    to_bar(&mut lanes, 3);
    add(&mut lanes, "100");
    let shown = screen(&lanes.app, 140, 40);
    let line = |label: &str| shown.lines().find(|l| l.contains(label)).unwrap_or("").to_string();
    assert!(!line("tempo").contains(phosphor_app::state::ruler::row_help(RulerRow::Tempo)), "{shown}");
    assert!(line("time sig").contains(phosphor_app::state::ruler::row_help(RulerRow::Signature)), "{shown}");
}

/// Every cell of every row takes a click: the cursor goes to that row and
/// that bar, and the strip stays up. Before, a click there did nothing.
#[test]
fn a_click_on_any_cell_of_a_row_puts_the_cursor_there() {
    for size in [BIG, SMALL] {
        let mut lanes = open(size);
        let rows: &[RulerRow] = if size == BIG { &RulerRow::ALL } else { &[RulerRow::Tempo] };
        let numbers = lanes.app.mouse.hits.find(Target::Ruler).unwrap().y;
        for &row in rows {
            let (y, xs) = strip_cells(&lanes, row);
            for x in xs {
                let tick = lanes.tick_at(x);
                // A click on the bar numbers between, so two clicks on one
                // row are never taken for a double click.
                click(&mut lanes, (x, numbers), MouseButton::Left);
                click(&mut lanes, (x, y), MouseButton::Left);
                let map = &lanes.app.nav.tempo;
                assert!(lanes.app.nav.ruler.open, "a click at {x} closed the ruler");
                assert_eq!(lanes.app.nav.ruler.row, row, "a click at {x},{y} {size:?}");
                assert_eq!(lanes.app.nav.ruler.cursor, map.bar_start(map.bar_at(tick)), "a click at {x} {size:?}");
            }
        }
    }
}

/// A click on the bar numbers with the strip up moves its cursor there.
#[test]
fn a_click_on_the_bar_numbers_moves_the_cursor() {
    let mut lanes = open(BIG);
    let rect = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
    let x = lanes.column(6 * BAR) + 1;
    click(&mut lanes, (x, rect.y), MouseButton::Left);
    assert!(lanes.app.nav.ruler.open);
    assert_eq!(lanes.app.nav.ruler.cursor, 6 * BAR);
}

/// A double click is `a` there.
#[test]
fn a_double_click_asks_for_a_value_there() {
    let mut lanes = open(BIG);
    let (y, _) = strip_cells(&lanes, RulerRow::Signature);
    let x = lanes.column(4 * BAR) + 1;
    click(&mut lanes, (x, y), MouseButton::Left);
    click(&mut lanes, (x, y), MouseButton::Left);
    assert!(lanes.app.nav.input_modal.open, "a double click asked nothing");
    type_line(&mut lanes.app, "7/8");
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(sigs(&lanes), vec![(0, "4/4".into()), (4 * BAR, "7/8".into())]);
}

/// A right-click opens that row's menu at that bar; its items are the
/// row's keys. The sections row has the bar numbers' menu.
#[test]
fn a_right_click_opens_the_rows_menu() {
    let mut lanes = open(BIG);
    let x = lanes.column(2 * BAR) + 1;
    for (row, scope) in [
        (RulerRow::Section, Scope::Ruler),
        (RulerRow::Tempo, Scope::TempoRow),
        (RulerRow::Signature, Scope::SignatureRow),
        (RulerRow::Chords, Scope::ChordRow),
    ] {
        let (y, _) = strip_cells(&lanes, row);
        click(&mut lanes, (x, y), MouseButton::Right);
        let menu = lanes.app.nav.context_menu.as_ref().unwrap_or_else(|| panic!("no menu on {row:?}"));
        assert_eq!(menu.scope, scope);
        assert!(menu.title.contains("bar 3"), "{}", menu.title);
        assert_eq!(lanes.app.nav.ruler.row, row);
        press(&mut lanes.app, KeyCode::Esc);
        lanes.frame();
        assert!(lanes.app.nav.ruler.open, "Esc on the menu closed the ruler");
    }
    // "tempo here…" is `a` at the bar right-clicked; with no change there
    // and none after, delete and ramp would refuse, so they are dim.
    let (y, _) = strip_cells(&lanes, RulerRow::Tempo);
    click(&mut lanes, (x, y), MouseButton::Right);
    let menu = lanes.app.nav.context_menu.as_ref().unwrap();
    let dim = |key: char| {
        let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(MenuAction::RulerKey(key))).unwrap();
        menu.standing[line].dim
    };
    assert!(dim('d') && dim('r') && !dim('a'), "refused items are not dim");
    let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(MenuAction::RulerKey('a'))).unwrap();
    lanes.app.run_context_line(line);
    type_line(&mut lanes.app, "90");
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(tempos(&lanes), vec![(0, 12_000), (2 * BAR, 9_000)]);
}

/// The chord row says what it is for and `f` makes the track follow it —
/// the one key between writing chords and hearing them.
#[test]
fn f_on_the_chord_row_makes_the_track_follow() {
    let mut lanes = open(BIG);
    press(&mut lanes.app, KeyCode::Char('j'));
    press(&mut lanes.app, KeyCode::Char('j'));
    assert_eq!(lanes.app.nav.ruler.row, RulerRow::Chords);
    let track = lanes.app.nav.track_cursor;
    press(&mut lanes.app, KeyCode::Char('f'));
    assert_eq!(lanes.app.nav.tracks[track].follow, Follow::Scale, "{}", lanes.status());
    let name = lanes.app.nav.tracks[track].name.clone();
    assert!(lanes.status().starts_with(&format!("{name}: follows")), "the track is not named: {}", lanes.status());
    press(&mut lanes.app, KeyCode::Char('a'));
    type_line(&mut lanes.app, "Cm7");
    press(&mut lanes.app, KeyCode::Enter);
    press(&mut lanes.app, KeyCode::Char('f'));
    assert_eq!(lanes.app.nav.tracks[track].follow, Follow::Chords);
    assert!(lanes.status().ends_with("f: voicing"), "the next press is not named: {}", lanes.status());
    press(&mut lanes.app, KeyCode::Char('u'));
    press(&mut lanes.app, KeyCode::Char('u'));
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.app.nav.tracks[track].follow, Follow::Off, "u did not take the follow back");
}

/// A refusal that fills the line is said whole, without the track's name
/// squeezing it past 60 columns.
#[test]
fn f_on_a_track_that_cannot_follow_says_why_on_one_line() {
    let mut lanes = open(BIG);
    lanes.app.create_instrument_track(crate::state::InstrumentType::DrumRack);
    let track = lanes.app.nav.track_cursor;
    lanes.app.nav.tracks[track].name = "a very long drum track name".into();
    let why = lanes.app.nav.tracks[track].follow_refusal().expect("a Drum Rack follows");
    lanes.app.nav.ruler.row = RulerRow::Chords;
    press(&mut lanes.app, KeyCode::Char('f'));
    assert_eq!(lanes.app.nav.tracks[track].follow, Follow::Off);
    assert_eq!(lanes.status(), why, "the refusal was cut or lost");
    assert!(lanes.status().chars().count() <= 60);
}
