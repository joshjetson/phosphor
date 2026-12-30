//! Programs in banks, through every road a player turns them: the keys on
//! the panel and the face, the narrow `[synth]` column, the mouse wheel and
//! a drag, and the Deck's column knobs. Stepping the program stays in its
//! bank; the stride and the bank control change bank on the same program
//! number. See `phosphor_app::program_bank`.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::program_bank::{banks, selected};
use phosphor_app::state::{ClipTab, ClipViewFocus, FxPanelTab, InstrumentType};
use phosphor_dsp::{cs80, dx7, juno, jupiter, odyssey, organ, phatty, prophet6, rhodes, synth, teo5, wavetable};

use crate::app::App;
use crate::test_mouse::{click, frame, mouse, spot};
use crate::test_mouse_controls::panel_app;
use crate::test_support::{press, press_shift};
use crate::ui::hit::{Control, Target};

/// Every instrument with a factory set in banks, and its program control.
const PROGRAMS: [(InstrumentType, usize); 13] = [
    (InstrumentType::Wavetable, phosphor_dsp::wavetable::panel::P_PATCH),
    (InstrumentType::Cs80, cs80::P_PATCH),
    (InstrumentType::B3, organ::P_PATCH),
    (InstrumentType::Teo5, teo5::P_PROGRAM),
    (InstrumentType::Prophet6, prophet6::P_PROGRAM),
    (InstrumentType::DX7, dx7::P_PATCH),
    (InstrumentType::Jupiter8, jupiter::P_PATCH),
    (InstrumentType::Juno60, juno::P_PATCH),
    (InstrumentType::Juno106, juno::j106::P_PATCH),
    (InstrumentType::Synth, synth::P_PATCH),
    (InstrumentType::Odyssey, odyssey::P_PATCH),
    (InstrumentType::LittlePhatty, phatty::P_PATCH),
    (InstrumentType::Rhodes, rhodes::P_PATCH),
];

fn instrument(app: &App) -> InstrumentType {
    app.nav.current_track().unwrap().instrument_type.unwrap()
}

fn params(app: &App) -> Vec<f32> {
    app.nav.current_track().unwrap().synth_params.clone()
}

/// The program the track is on, counted through every bank.
fn program(app: &App) -> usize {
    selected(instrument(app), &params(app)).unwrap()
}

/// Its bank and its place in it.
fn place(app: &App) -> (usize, usize) {
    phosphor_app::program_bank::locate(banks(instrument(app)).unwrap(), program(app))
}

/// A panel with the cursor on `control`.
fn on(instrument: InstrumentType, control: usize) -> App {
    let mut app = panel_app(instrument);
    app.nav.clip_view.synth_param_cursor = control;
    frame(&mut app);
    app
}

/// The owner's report, on every instrument: `l` through a whole bank comes
/// round to its first program without the bank moving, `h` goes back
/// round, and `L` is the next bank on the same program number.
#[test]
fn the_keys_step_a_program_round_its_bank_on_every_instrument() {
    for (instrument, control) in PROGRAMS {
        let mut app = on(instrument, control);
        let (bank, slot) = place(&app);
        let size = banks(instrument).unwrap()[bank];
        for _ in 0..size {
            press(&mut app, KeyCode::Char('l'));
            assert_eq!(place(&app).0, bank, "{instrument:?}: the bank moved under l");
        }
        assert_eq!(place(&app), (bank, slot), "{instrument:?}: a whole bank of l did not come round");
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(place(&app), (bank, (slot + size - 1) % size), "{instrument:?}: h did not go back round");
        press(&mut app, KeyCode::Char('l'));
        let sizes = banks(instrument).unwrap();
        press_shift(&mut app, 'L');
        if sizes.len() > 1 {
            assert_eq!(place(&app), ((bank + 1) % sizes.len(), slot), "{instrument:?}: L is the next bank");
        } else {
            assert_eq!(place(&app), (0, (slot + 10) % size), "{instrument:?}: L strides ten in one bank");
        }
        // What the keys moved is what the instrument hears and the undo
        // takes back: the whole sweep is one step.
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(place(&app), (bank, slot), "{instrument:?}: u did not take the sweep back");
    }
}

/// The bank control on the two-knob instruments: the next bank, the same
/// program number, round from the last bank to the first.
#[test]
fn the_bank_control_keeps_the_program_number() {
    for (instrument, bank_control, program_control) in [
        (InstrumentType::Teo5, teo5::P_BANK, teo5::P_PROGRAM),
        (InstrumentType::Prophet6, prophet6::P_BANK, prophet6::P_PROGRAM),
        (InstrumentType::DX7, dx7::P_BANK, dx7::P_PATCH),
    ] {
        let mut app = on(instrument, program_control);
        for _ in 0..6 {
            press(&mut app, KeyCode::Char('l'));
        }
        let (bank, slot) = place(&app);
        app.nav.clip_view.synth_param_cursor = bank_control;
        let count = banks(instrument).unwrap().len();
        for step in 1..=count {
            press(&mut app, KeyCode::Char('l'));
            assert_eq!(place(&app), ((bank + step) % count, slot), "{instrument:?} bank step {step}");
        }
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(place(&app), ((bank + count - 1) % count, slot), "{instrument:?}: h on the bank");
    }
}

/// The wheel and a drag turn a program exactly as the keys do: the same
/// program, the same bank, the same panel.
#[test]
fn the_mouse_steps_a_program_as_the_keys_do() {
    let target = Target::Control(Control::Inst(teo5::P_PROGRAM));
    let mut wheeled = on(InstrumentType::Teo5, teo5::P_PROGRAM);
    let mut keyed = on(InstrumentType::Teo5, teo5::P_PROGRAM);
    click(&mut wheeled, target);
    for _ in 0..20 {
        let at = spot(&wheeled, target);
        mouse(&mut wheeled, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
        frame(&mut wheeled);
        press(&mut keyed, KeyCode::Char('l'));
    }
    assert_eq!(place(&wheeled), (0, 4), "twenty notches round a bank of sixteen");
    assert_eq!(params(&wheeled), params(&keyed));

    let mut dragged = on(InstrumentType::Teo5, teo5::P_PROGRAM);
    let (x, y) = spot(&dragged, target);
    mouse(&mut dragged, MouseEventKind::Down(MouseButton::Left), (x, y), KeyModifiers::NONE);
    for up in 1..=20u16 {
        mouse(&mut dragged, MouseEventKind::Drag(MouseButton::Left), (x, y - up.min(y)), KeyModifiers::NONE);
    }
    mouse(&mut dragged, MouseEventKind::Up(MouseButton::Left), (x, y - 20u16.min(y)), KeyModifiers::NONE);
    frame(&mut dragged);
    let rows = 20u16.min(y) as usize;
    assert_eq!(place(&dragged), (0, rows % 16), "a drag of {rows} rows");
}

/// The Deck's column knob over the program turns it as `l` does.
#[test]
fn a_deck_knob_steps_a_program_round_its_bank() {
    let mut app = on(InstrumentType::Prophet6, prophet6::P_PROGRAM);
    app.deck.page = 0;
    app.turn_knob(0, -1);
    assert_eq!(place(&app), (0, 99), "down from program 0 is 99 of the same bank");
    app.turn_knob(0, 1);
    assert_eq!(place(&app), (0, 0));
    app.turn_knob(1, 1);
    assert_eq!(place(&app), (1, 0), "knob 2 is the bank");
}

/// The narrow `[synth]` column beside the piano roll takes the stride too.
#[test]
fn the_synth_column_strides_by_bank() {
    let mut app = on(InstrumentType::Jupiter8, jupiter::P_PATCH);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    assert!(!app.nav.synth_column_is_index());
    press(&mut app, KeyCode::Char('l'));
    press_shift(&mut app, 'L');
    assert_eq!(place(&app), (1, 1), "11 NEG SYNC, l, then L: 22");
    press_shift(&mut app, 'H');
    press_shift(&mut app, 'H');
    assert_eq!(place(&app), (7, 1), "down from bank 1 comes round to bank 8");
}

/// A song saved on a program opens on that program — nothing new is
/// saved, and nothing saved before reads differently — and stepping from
/// there stays in the bank it opened in.
#[test]
fn a_saved_song_opens_on_its_program_and_steps_in_its_bank() {
    let dir = std::env::temp_dir().join(format!("phosphor-program-banks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (instrument, control) in PROGRAMS {
        let mut saving = on(instrument, control);
        press_shift(&mut saving, 'L');
        for _ in 0..3 {
            press(&mut saving, KeyCode::Char('l'));
        }
        let path = dir.join(format!("{instrument:?}.phos"));
        saving.do_save(&path.to_string_lossy());

        let mut reopened = crate::test_mouse::app();
        reopened.do_load(&path.to_string_lossy());
        // The song holds the two synth tracks the test app starts with too;
        // the one the keys moved is where it was.
        reopened.nav.track_cursor = saving.nav.track_cursor;
        assert_eq!(params(&reopened), params(&saving), "{instrument:?} reopened on another program");
        let (bank, _) = place(&reopened);
        let mut app = on(instrument, control);
        app.nav.tracks[app.nav.track_cursor].synth_params = params(&reopened);
        for _ in 0..banks(instrument).unwrap()[bank] {
            press(&mut app, KeyCode::Char('l'));
            assert_eq!(place(&app).0, bank, "{instrument:?}: the reopened song's bank moved");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// In the smallest terminal the narrow `[synth]` column still shows every
/// one of a program name's twelve columns, the number being in the
/// control's name — so no two programs read alike for a cut-off ending.
#[test]
fn the_synth_column_shows_the_whole_program_name_at_60_by_16() {
    for (instrument, control, label) in [
        (InstrumentType::Prophet6, prophet6::P_PROGRAM, prophet6::program_label as fn(usize) -> &'static str),
        (InstrumentType::Teo5, teo5::P_PROGRAM, teo5::program_label),
    ] {
        let wide = (0..100).find(|&i| label(i).chars().count() == 12).unwrap();
        let mut app = on(instrument, control);
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        for _ in 0..wide {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(program(&app), wide);
        crate::test_mouse::frame_at(&mut app, 60, 16);
        let text = crate::test_fx_tape::tests::screen(&app, 60, 16);
        assert!(text.contains(label(wide)), "{instrument:?}: {:?} cut short:\n{text}", label(wide));
        let first = usize::from(instrument != InstrumentType::Prophet6);
        assert!(text.contains(&format!("{:02}", wide + first)), "{instrument:?}: no number:\n{text}");
    }
}

/// Enter on a program, then a number: that program of this bank.
#[test]
fn typing_a_number_picks_that_program_of_the_bank() {
    let mut app = on(InstrumentType::Prophet6, prophet6::P_PROGRAM);
    press_shift(&mut app, 'L');
    press_shift(&mut app, 'L');
    // What Enter's field hands over when the player types 57.
    app.control_value_typed("57");
    assert_eq!(place(&app), (2, 57), "57 of bank 3");
    app.control_value_typed("100");
    assert_eq!(place(&app), (2, 57), "past the bank nothing moves");
}

/// The screen: the bank reads as the bank alone, the program leads with
/// its number in the bank, and the hint bar says what steps what.
#[test]
fn the_panel_says_bank_and_program_and_what_steps_them() {
    let mut app = on(InstrumentType::Teo5, teo5::P_PROGRAM);
    for _ in 0..6 {
        press(&mut app, KeyCode::Char('l'));
    }
    // The flash `v` left would stand over the hints.
    app.status_message = None;
    let text = crate::test_fx_tape::tests::screen(&app, 120, 40);
    assert!(text.contains("bank 1"), "the bank reads as the bank:\n{text}");
    assert!(text.contains(teo5::program_label(6)), "the program's whole name:\n{text}");
    assert!(text.contains(&format!("07 {}", teo5::program_tag(6))), "its number and category:\n{text}");
    let last = text.lines().last().unwrap();
    assert!(last.contains("program") && last.contains("H/L") && last.contains("bank"), "hint bar:\n{last}");
    // Off the program, the hints are the panel's own again.
    app.nav.clip_view.synth_param_cursor = teo5::P_CUTOFF;
    let text = crate::test_fx_tape::tests::screen(&app, 120, 40);
    let last = text.lines().last().unwrap();
    assert!(!last.contains("program") && last.contains("stride"), "hint bar:\n{last}");
}

/// The one-knob instruments numbered in banks.
const BANK_ROWS: [(InstrumentType, usize); 6] = [
    (InstrumentType::Juno106, juno::j106::P_PATCH),
    (InstrumentType::Juno60, juno::P_PATCH),
    (InstrumentType::Jupiter8, jupiter::P_PATCH),
    (InstrumentType::Synth, synth::P_PATCH),
    (InstrumentType::Cs80, cs80::P_PATCH),
    (InstrumentType::Wavetable, wavetable::panel::P_PATCH),
];

/// The owner's second report — "there is no place to cycle banks visible"
/// — on every one-knob bank: the panel shows a bank row over the patch,
/// `k` goes up onto it, `h`/`l` there change the bank on the same place,
/// and `j` comes back down to the patch, whose name says where in its bank
/// it is.
#[test]
fn the_bank_row_is_on_the_panel_and_turns_the_bank() {
    for (instrument, control) in BANK_ROWS {
        let mut app = on(instrument, control);
        let count = banks(instrument).unwrap().len();
        let text = crate::test_fx_tape::tests::screen(&app, 140, 40);
        let label = phosphor_app::program_bank::bank_label(instrument, &params(&app)).unwrap();
        assert!(text.contains(&format!("{label} of {count}")), "{instrument:?}: no bank row:\n{text}");
        let (bank, slot) = place(&app);
        let here = format!("{}/{}", slot + 1, banks(instrument).unwrap()[bank]);
        assert!(text.contains(&here), "{instrument:?}: no place in the bank, {here}:\n{text}");
        press(&mut app, KeyCode::Char('l'));
        let (bank, slot) = place(&app);
        press(&mut app, KeyCode::Char('k'));
        assert!(app.nav.on_bank_row(), "{instrument:?}: k from the patch is the bank row");
        press(&mut app, KeyCode::Char('l'));
        let sizes = banks(instrument).unwrap();
        let next = (bank + 1) % count;
        assert_eq!(place(&app), (next, slot.min(sizes[next] - 1)), "{instrument:?}: l on the bank row");
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(place(&app), (bank, slot), "{instrument:?}: h on the bank row");
        press(&mut app, KeyCode::Char('j'));
        assert!(!app.nav.on_bank_row() && app.nav.clip_view.synth_param_cursor == control, "{instrument:?}: j back to the patch");
    }
}

/// Stepping round a bank says so when it comes round, naming the bank H/L
/// reaches next.
#[test]
fn coming_round_a_bank_says_how_to_reach_the_next() {
    let mut app = on(InstrumentType::Juno106, juno::j106::P_PATCH);
    for _ in 0..8 {
        press(&mut app, KeyCode::Char('l'));
    }
    let said = app.status_message.clone().map(|(text, _)| text).unwrap_or_default();
    assert!(said.contains("bank A1 starts over") && said.contains("H/L for bank A2"), "{said}");
}

/// The mouse: a click on the bank row puts the cursor there, the wheel
/// over it turns banks, and a click on the patch row puts it back — on the
/// panel and in the narrow column alike.
#[test]
fn the_mouse_turns_the_bank_row() {
    let control = juno::j106::P_PATCH;
    let mut app = on(InstrumentType::Juno106, control);
    let bank_row = Target::Control(Control::Bank(control));
    click(&mut app, bank_row);
    assert!(app.nav.on_bank_row(), "a click on the bank row is the bank row");
    let at = spot(&app, bank_row);
    mouse(&mut app, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
    frame(&mut app);
    mouse(&mut app, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
    frame(&mut app);
    assert_eq!(place(&app), (2, 0), "two notches: bank A3");
    click(&mut app, Target::Control(Control::Inst(control)));
    assert!(!app.nav.on_bank_row(), "a click on the patch row is the patch");

    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    frame(&mut app);
    click(&mut app, Target::Control(Control::StripBank(control)));
    assert!(app.nav.on_bank_row(), "the narrow column's bank row");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(place(&app), (1, 0), "h on it: bank A2");
}

/// A right-click on the patch opens the program menu: the next bank, and a
/// bank picked by name.
#[test]
fn the_program_menu_steps_and_picks_banks() {
    use phosphor_app::state::context_menu::{MenuAction, Scope};
    let control = juno::j106::P_PATCH;
    let mut app = on(InstrumentType::Juno106, control);
    let patch = spot(&app, Target::Control(Control::Inst(control)));
    let choose = |app: &mut App, action: MenuAction| {
        mouse(app, MouseEventKind::Down(MouseButton::Right), patch, KeyModifiers::NONE);
        frame(app);
        let menu = app.nav.context_menu.as_ref().expect("a right-click on the patch opens a menu");
        assert_eq!(menu.scope, Scope::Program);
        let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).unwrap();
        app.run_context_line(line);
        frame(app);
    };
    choose(&mut app, MenuAction::NextBank);
    assert_eq!(place(&app), (1, 0), "next bank: A2");
    choose(&mut app, MenuAction::NextPatch);
    assert_eq!(place(&app), (1, 1), "next patch in bank: A22");
    choose(&mut app, MenuAction::PickBank);
    assert!(app.nav.on_bank_row(), "pick bank asks on the bank row");
    app.control_value_typed("B5");
    assert_eq!(place(&app), (12, 1), "B5, on the same place: B52");
    // The bank on the PATCH box's rule has the same menu.
    let mut app = on(InstrumentType::Juno106, control);
    click(&mut app, Target::Control(Control::Bank(control)));
    let bank = spot(&app, Target::Control(Control::Bank(control)));
    mouse(&mut app, MouseEventKind::ScrollUp, bank, KeyModifiers::NONE);
    frame(&mut app);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Right), bank, KeyModifiers::NONE);
    frame(&mut app);
    assert!(app.nav.context_menu.as_ref().is_some_and(|m| m.scope == Scope::Program), "no menu on the bank");
}

/// In the smallest terminal the narrow column still shows the bank row and
/// the patch under it.
#[test]
fn the_bank_row_fits_60_by_16() {
    let mut app = on(InstrumentType::Juno106, juno::j106::P_PATCH);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    crate::test_mouse::frame_at(&mut app, 60, 16);
    let text = crate::test_fx_tape::tests::screen(&app, 60, 16);
    assert!(text.contains("A1 of 28") && text.contains("A11 BRASS") && text.contains("1/8"), "{text}");
}

/// The Wavetable's ten banks at the smallest size: the bank row drawn with
/// its name and count (`texture of 10` was cut to `texture of 1`, another
/// count), and every bank reached from it with `l`, each drawn in turn,
/// round to the first again.
#[test]
fn the_wavetables_ten_banks_fit_60_by_16() {
    let control = wavetable::panel::P_PATCH;
    let mut app = on(InstrumentType::Wavetable, control);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    let names: Vec<String> = (0..10).map(|b| phosphor_app::program_bank::bank_name(InstrumentType::Wavetable, b)).collect();
    assert_eq!(names.len(), banks(InstrumentType::Wavetable).unwrap().len());
    press(&mut app, KeyCode::Char('k'));
    assert!(app.nav.on_bank_row(), "k from the patch is the bank row");
    for (b, name) in names.iter().enumerate() {
        crate::test_mouse::frame_at(&mut app, 60, 16);
        let text = crate::test_fx_tape::tests::screen(&app, 60, 16);
        // Whole where it fits, `texture/10` where it does not: never cut.
        let drawn = text.contains(&format!("{name} of 10")) || text.contains(&format!("{name}/10"));
        assert!(drawn, "bank {b} ({name}) is not drawn whole at 60x16:\n{text}");
        assert_eq!(place(&app).0, b, "l did not reach bank {name}");
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(place(&app).0, 0, "the banks do not come round");
}

/// The CS-80's library banks at the smallest size, through the bank row:
/// every bank drawn whole with its name and count and the patch under it
/// showing its own label, never bank A's; the patches picked there undo
/// and redo like any other run of turns of the knob, and a song saved on
/// one opens on it.
#[test]
fn the_cs80_library_banks_fit_step_undo_and_reopen() {
    let control = cs80::P_PATCH;
    let mut app = on(InstrumentType::Cs80, control);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    let sizes = banks(InstrumentType::Cs80).unwrap();
    press(&mut app, KeyCode::Char('k'));
    for (b, &size) in sizes.iter().enumerate() {
        crate::test_mouse::frame_at(&mut app, 60, 16);
        let text = crate::test_fx_tape::tests::screen(&app, 60, 16);
        let name = phosphor_app::program_bank::bank_name(InstrumentType::Cs80, b);
        let count = sizes.len();
        let drawn = text.contains(&format!("{name} of {count}")) || text.contains(&format!("{name}/{count}"));
        assert!(drawn, "bank {name} is not drawn whole at 60x16:\n{text}");
        let label = cs80::PATCH_LABELS[program(&app)];
        assert!(text.contains(label), "bank {name}: the patch's own label {label:?}:\n{text}");
        assert_eq!(place(&app), (b, 2.min(size - 1)), "l on the bank row reaches bank {name} on the same place");
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(place(&app).0, 0, "the banks come round");

    // To the brass bank, its third patch, then the fourth.
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(place(&app), (3, 3));
    let brass = params(&app);
    let whole = cs80::params_for_patch_keeping(cs80::patch_knob(program(&app)), &brass);
    assert_eq!(brass, whole.to_vec(), "the whole patch loaded");
    // One run of turns on the knob is one undo, as on every instrument:
    // back to A03, where the run began.
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(place(&app), (0, 2), "u takes the patch back");
    crate::test_support::press_ctrl(&mut app, 'r');
    assert_eq!(params(&app), brass, "Ctrl+R puts it back, every lever");

    let dir = std::env::temp_dir().join(format!("phosphor-cs80-banks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cs80.phos");
    app.do_save(&path.to_string_lossy());
    let mut reopened = crate::test_mouse::app();
    reopened.do_load(&path.to_string_lossy());
    reopened.nav.track_cursor = app.nav.track_cursor;
    assert_eq!(params(&reopened), brass, "the song opens on its library patch");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Juno-106's 28 banks (A1..B8 plus the 12 library banks) step cleanly
/// through the bank row at 60x16 and come round to A1 again.
#[test]
fn the_juno106_library_banks_step_and_fit_60_by_16() {
    let mut app = on(InstrumentType::Juno106, juno::j106::P_PATCH);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    let sizes = banks(InstrumentType::Juno106).unwrap();
    assert_eq!(sizes.len(), juno::j106::BANK_COUNT);
    press(&mut app, KeyCode::Char('k'));
    assert!(app.nav.on_bank_row(), "k from the patch is the bank row");
    for (b, &_size) in sizes.iter().enumerate() {
        crate::test_mouse::frame_at(&mut app, 60, 16);
        let text = crate::test_fx_tape::tests::screen(&app, 60, 16);
        let name = phosphor_app::program_bank::bank_name(InstrumentType::Juno106, b);
        let count = sizes.len();
        let drawn = text.contains(&format!("{name} of {count}")) || text.contains(&format!("{name}/{count}"));
        assert!(drawn, "bank {name} is not drawn whole at 60x16:\n{text}");
        let label = juno::j106::PATCH_LABELS[program(&app)];
        assert!(text.contains(label), "bank {name}: missing patch label {label:?}:\n{text}");
        assert_eq!(place(&app), (b, 0), "bank {name} place");
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(place(&app).0, 0, "the banks come round");
}
