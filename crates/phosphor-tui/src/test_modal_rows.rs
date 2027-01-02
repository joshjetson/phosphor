//! The rows of the export panel and of a note tool's card, with the mouse
//! as a terminal reports it: a click on a row puts the cursor there as j/k
//! would, its ◀ and ▶ step it as h and l, the wheel walks the rows, and
//! a double click on a row is Enter there — at 140×42 and 60×16.

use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane};
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{click, wheel, BIG, SMALL};
use crate::ui::hit::{List, Target};

fn at(app: &App, target: Target) -> (u16, u16) {
    let r = app.mouse.hits.find(target).unwrap_or_else(|| panic!("{target:?} is not drawn"));
    (r.x, r.y)
}

/// A click where `target` was drawn.
fn tap(app: &mut App, size: (u16, u16), target: Target) {
    let spot = at(app, target);
    click(app, size, spot);
}

fn export_app(size: (u16, u16)) -> App {
    let mut app = crate::test_mouse::app();
    app.open_export_panel();
    frame_at(&mut app, size.0, size.1);
    app
}

/// A click on a row of the export panel walks its cursor there; a click on
/// its ▶ steps the setting on, as l does, and ◀ back, as h.
#[test]
fn the_export_panels_rows_click_and_step() {
    for size in [BIG, SMALL] {
        let mut app = export_app(size);
        let rows = app.nav.export.rows().len();
        for row in (0..rows).rev() {
            tap(&mut app, size, Target::Row(List::Export, row));
            assert_eq!(app.nav.export.cursor, row, "{size:?}: a click on row {row}");
        }
        // The format row steps, both ways.
        let format = app.nav.export.rows().iter().position(|r| *r == phosphor_app::state::export_panel::Row::Format).unwrap();
        let before = app.nav.export.settings.format;
        tap(&mut app, size, Target::RowKey(List::Export, format, 'l'));
        assert_ne!(app.nav.export.settings.format, before, "{size:?}: ▶ did not step the format");
        tap(&mut app, size, Target::RowKey(List::Export, format, 'h'));
        assert_eq!(app.nav.export.settings.format, before, "{size:?}: ◀ did not step it back");
        // The wheel walks the rows.
        let was = app.nav.export.cursor;
        let spot = at(&app, Target::Row(List::Export, 0));
        wheel(&mut app, size, spot, false);
        assert_eq!(app.nav.export.cursor, (was + 1).min(rows - 1), "{size:?}: the wheel did not walk down");
    }
}

/// The practice room covers the song: a key it does not take — `m`, `d` —
/// no longer reaches the song behind it, the hint bar offers the room's
/// own keys (none of which is a song's), and Space still opens the menu.
#[test]
fn the_practice_room_keeps_the_songs_keys_away() {
    use crossterm::event::KeyCode;
    let mut app = crate::test_mouse_controls::inst_app(InstrumentType::Synth);
    app.open_practice();
    frame_at(&mut app, BIG.0, BIG.1);
    let track = app.nav.track_cursor;
    let (muted, tracks) = (app.nav.tracks[track].muted, app.nav.tracks.len());
    for key in ['m', 's', 'd', 'x'] {
        crate::test_support::press(&mut app, KeyCode::Char(key));
    }
    assert_eq!((app.nav.tracks[track].muted, app.nav.tracks.len()), (muted, tracks), "a key reached the hidden song");
    assert!(!app.nav.confirm_modal.open, "a song key asked a question behind the room");
    // A word on the bar takes the hints' place while it lives.
    app.status_message = None;
    frame_at(&mut app, BIG.0, BIG.1);
    let hinted: Vec<char> = app
        .mouse
        .hits
        .spots()
        .filter_map(|(_, t)| match t {
            Target::Key(crossterm::event::KeyCode::Char(c), _) => Some(c),
            _ => None,
        })
        .collect();
    for c in ['m', 'd', 'x', 'r'] {
        assert!(!hinted.contains(&c), "the hint bar offers the song's {c} over the room");
    }
    assert!(hinted.contains(&'w') && hinted.contains(&'c'), "the room's own keys are not on the bar: {hinted:?}");
    crate::test_support::press(&mut app, KeyCode::Char(' '));
    assert!(app.nav.space_menu.open, "Space no longer opens the menu from the room");
}

fn card_app(size: (u16, u16)) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let ti = app.nav.track_cursor;
    let bar = 4 * phosphor_core::transport::Transport::PPQ;
    let notes = vec![phosphor_core::clip::NoteSnapshot::new(60, 100, 250, 100), phosphor_core::clip::NoteSnapshot::new(64, 100, 470, 100)];
    app.nav.tracks[ti].clips.push(crate::state::Clip::of_notes(0, bar, notes));
    app.nav.open_clip_view(ti, 0);
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    frame_at(&mut app, size.0, size.1);
    crate::test_mouse::space(&mut app, 'q');
    frame_at(&mut app, size.0, size.1);
    assert!(app.nav.note_card.is_some(), "Space then q opened no card");
    app
}

/// A click on a card's row walks there; its ▶ and ◀ step the setting; a
/// double click on apply keeps the tool, as Enter.
#[test]
fn a_note_cards_rows_click_and_step() {
    for size in [BIG, SMALL] {
        let mut app = card_app(size);
        let strength = app.nav.card_settings.quantize.strength;
        // Strength is the card's third row, as the keys' j j reach it.
        let row = 2;
        tap(&mut app, size, Target::Row(List::Card, row));
        assert_eq!(app.nav.note_card.as_ref().unwrap().row, row, "{size:?}: a click on the row");
        tap(&mut app, size, Target::RowKey(List::Card, row, 'h'));
        assert!(app.nav.card_settings.quantize.strength < strength, "{size:?}: ◀ did not soften it");
        tap(&mut app, size, Target::RowKey(List::Card, row, 'l'));
        assert_eq!(app.nav.card_settings.quantize.strength, strength, "{size:?}: ▶ did not put it back");
        let rows = app.nav.card_settings.rows(app.nav.note_card.as_ref().unwrap().card, &app.nav.note_card.as_ref().unwrap().ctx).len();
        let apply = Target::Row(List::Card, rows - 1);
        if app.mouse.hits.find(apply).is_some() {
            let spot = at(&app, apply);
            crate::test_picture_handles::double(&mut app, size, spot);
            assert!(app.nav.note_card.is_none(), "{size:?}: a double click on apply did not keep it");
        }
    }
}
