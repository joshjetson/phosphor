//! The rows and fields a second look at the screen found dead, clicked as
//! a terminal reports the mouse — SGR bytes through the real event loop,
//! every cell of every row: the audio setup, the controller map, the
//! progression editor, the sampler's kit list, the step grid's slots, an
//! external synth's fields and the Dream Synth's rows; the transport's
//! song strip, signature and key; the velocity lane's wheel and
//! right-click; the playground's chips; the keys written on an audio
//! track's panel.

use crossterm::event::KeyCode;

use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane};

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{click, run, wheel, BIG, SMALL};
use crate::test_sgr::{report, sgr};
use crate::test_support::press;
use crate::ui::hit::{Control, List, Target};

/// Every cell `target` answers on in the last frame.
fn cells(app: &App, target: Target) -> Vec<(u16, u16)> {
    let mut all: Vec<(u16, u16)> = app
        .mouse
        .hits
        .spots()
        .filter(|&(_, t)| t == target)
        .flat_map(|(r, _)| (r.x..r.right()).flat_map(move |x| (r.y..r.bottom()).map(move |y| (x, y))))
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The rows of `list` drawn in the last frame.
fn rows(app: &App, list: List) -> Vec<usize> {
    let mut rows: Vec<usize> = app
        .mouse
        .hits
        .spots()
        .filter_map(|(_, t)| match t {
            Target::Row(l, i) if l == list => Some(i),
            _ => None,
        })
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

fn right_click(app: &mut App, size: (u16, u16), at: (u16, u16)) {
    run(app, size, vec![sgr(&report(2, at, false)), sgr(&report(2, at, true))]);
}

/// A click that is never the second of a double: the last press forgotten
/// first, as if the pointer had rested.
fn single(app: &mut App, size: (u16, u16), at: (u16, u16)) {
    app.mouse.last = None;
    click(app, size, at);
}

/// Every cell of every drawn row of `list` clicked, each a single click,
/// and the keys' cursor, as `read` reads it, lands on that row each time.
fn every_row_cell(app: &mut App, size: (u16, u16), list: List, read: impl Fn(&App) -> usize) {
    let drawn = rows(app, list);
    assert!(!drawn.is_empty(), "{list:?}: no rows drawn at {size:?}");
    for &row in drawn.iter().rev() {
        for k in 0..cells(app, Target::Row(list, row)).len() {
            let Some(&cell) = cells(app, Target::Row(list, row)).get(k) else { break };
            single(app, size, cell);
            assert_eq!(read(app), row, "{list:?} at {size:?}: a click on {cell:?}");
        }
    }
}

#[test]
fn the_setup_cards_rows_and_tabs_click() {
    for size in [BIG, SMALL] {
        let mut app = crate::test_mouse::app();
        app.open_audio_setup();
        frame_at(&mut app, size.0, size.1);
        every_row_cell(&mut app, size, List::Setup, |a| a.nav.audio_setup.row);
        // Each tab's every cell, clicked from the other tab.
        for tab in [1, 0] {
            for cell in cells(&app, Target::Row(List::SetupTabs, tab)) {
                if usize::from(app.nav.midi_out.setup_midi) == tab {
                    press(&mut app, KeyCode::Tab);
                    frame_at(&mut app, size.0, size.1);
                }
                single(&mut app, size, cell);
                assert_eq!(usize::from(app.nav.midi_out.setup_midi), tab, "{size:?}: tab {tab} at {cell:?}");
            }
        }
    }
}

#[test]
fn the_controller_maps_rows_click() {
    for size in [BIG, SMALL] {
        let mut app = crate::test_mouse::app();
        app.open_midi_map();
        frame_at(&mut app, size.0, size.1);
        every_row_cell(&mut app, size, List::MidiMap, |a| a.nav.midi_learn.list_cursor);
    }
}

#[test]
fn the_progression_editors_rows_and_cells_click() {
    use phosphor_core::midi_fx::UserChord;
    for size in [BIG, SMALL] {
        let mut app = crate::test_mouse::app();
        let chord = UserChord { root: 0, quality: 0, bass: -1, custom: [0; 8], custom_len: 0 };
        app.nav.prog_editor.chords = vec![chord; 3];
        app.nav.prog_editor.open = true;
        frame_at(&mut app, size.0, size.1);
        every_row_cell(&mut app, size, List::Chords, |a| a.nav.prog_editor.row);
        for col in [2, 0, 1] {
            let digit = char::from(b'0' + col as u8);
            let at = cells(&app, Target::RowKey(List::Chords, 1, digit))[0];
            single(&mut app, size, at);
            assert_eq!((app.nav.prog_editor.row, app.nav.prog_editor.col), (1, col), "{size:?}: cell {col}");
        }
    }
}

/// A sampler with sounds on three pads, its pads tab in front.
fn kit_app() -> App {
    use phosphor_app::sampler::SamplerState;
    let mut app = crate::test_mouse::app();
    app.create_instrument_track(InstrumentType::Sampler);
    let track = app.nav.track_cursor;
    let sampler = app.nav.tracks[track].sampler.as_deref_mut().unwrap();
    for note in [60, 62, 64] {
        let pcm = std::sync::Arc::new(phosphor_plugin::sample::SamplePcm { data: vec![0.2; 480], channels: 1, sample_rate: 48_000.0 });
        sampler.add_wav_layer(SamplerState::pad_of_note(note).unwrap(), "a.wav".into(), pcm).unwrap();
    }
    app.nav.clip_view_visible = true;
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::Pads;
    app
}

#[test]
fn the_kit_lists_rows_pick_their_pads() {
    for size in [BIG, SMALL] {
        let mut app = kit_app();
        frame_at(&mut app, size.0, size.1);
        if size == SMALL && rows(&app, List::Kit).is_empty() {
            continue;
        }
        every_row_cell(&mut app, size, List::Kit, |a| a.cursor_sampler().unwrap().cursor);
    }
}

#[test]
fn the_step_grids_slots_click() {
    for size in [BIG, SMALL] {
        let mut app = crate::test_mouse_edit::grid_app();
        frame_at(&mut app, size.0, size.1);
        every_row_cell(&mut app, size, List::Slots, |a| {
            usize::from(a.nav.current_track().unwrap().sequencer.as_deref().unwrap().selected_slot())
        });
    }
}

/// An external synth's fields and the Dream Synth's bank and patch rows
/// take the cursor on a click, as j/k reach them.
#[test]
fn an_external_synths_and_the_dream_synths_rows_click() {
    let mut app = crate::test_mouse::app();
    app.create_instrument_track(InstrumentType::External);
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    frame_at(&mut app, BIG.0, BIG.1);
    let fields: Vec<usize> = (0..12).filter(|&i| app.mouse.hits.find(Target::Control(Control::Ext(i))).is_some()).collect();
    assert!(fields.len() > 1, "no external fields drawn");
    for &i in fields.iter().rev() {
        for cell in cells(&app, Target::Control(Control::Ext(i))) {
            single(&mut app, BIG, cell);
            assert_eq!(app.nav.midi_out.row, i, "field {i} at {cell:?}");
        }
    }

    use phosphor_app::state::dream_panel::Row;
    let computer = crate::test_dream::tests::Computer::new("more-rows");
    let mut app = computer.run();
    crate::test_dream::tests::dream_track(&mut app);
    frame_at(&mut app, BIG.0, BIG.1);
    for row in [Row::Bank, Row::Patch, Row::Bank] {
        let spot = cells(&app, Target::Control(Control::DreamRow(row)));
        assert!(!spot.is_empty(), "{row:?} not drawn");
        for cell in spot {
            single(&mut app, BIG, cell);
            assert_eq!(app.nav.dream.row, row, "{row:?} at {cell:?}");
        }
    }
}

/// The song strip puts the playhead on the bar under the pointer, later
/// cells never earlier bars; the signature opens the ruler on its row.
#[test]
fn the_song_strip_and_the_signature_click() {
    for size in [BIG, SMALL] {
        let mut app = crate::test_mouse::app();
        frame_at(&mut app, size.0, size.1);
        // The strip gives way to the fields on the smallest screen.
        let strip = cells(&app, Target::SongStrip);
        assert!(!strip.is_empty() || size == SMALL, "{size:?}: no song strip");
        if strip.is_empty() {
            continue;
        }
        let mut last = -1;
        for cell in strip {
            single(&mut app, size, cell);
            let at = app.engine.transport.position_ticks();
            assert_eq!(app.nav.tempo.bar_start(app.nav.tempo.bar_at(at)), at, "{size:?}: not on a bar line at {cell:?}");
            assert!(at >= last, "{size:?}: {cell:?} went back to {at} from {last}");
            last = at;
        }
        assert!(last > 0, "{size:?}: the strip's end is still bar 1");
    }
    let mut app = crate::test_mouse::app();
    frame_at(&mut app, BIG.0, BIG.1);
    use phosphor_app::state::ruler::RulerRow;
    let at = cells(&app, Target::RulerField(RulerRow::Signature))[0];
    click(&mut app, BIG, at);
    assert!(app.nav.ruler.open && app.nav.ruler.row == RulerRow::Signature, "the ruler did not open on the signature");
}

/// With the song key picked, the wheel steps its tonic a semitone, one
/// undo step a notch.
#[test]
fn the_wheel_on_the_picked_song_key_steps_the_tonic() {
    use phosphor_app::chords::SongKey;
    let mut app = crate::test_mouse::app();
    app.nav.chords = app.nav.chords.clone().keyed(Some(SongKey { tonic: 4, scale: 1 }));
    app.push_chord_map();
    frame_at(&mut app, BIG.0, BIG.1);
    let at = cells(&app, Target::Transport(crate::state::TransportElement::Key))[0];
    click(&mut app, BIG, at);
    press(&mut app, KeyCode::Esc);
    let before = app.nav.undo_stack.done().len();
    wheel(&mut app, BIG, at, true);
    assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 5, scale: 1 }));
    assert_eq!(app.nav.undo_stack.done().len(), before + 1);
    wheel(&mut app, BIG, at, false);
    assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 4, scale: 1 }));
}

/// The velocity lane: the wheel on a column steps it as k does there, a
/// right-click puts it back as d does.
#[test]
fn the_velocity_lane_wheels_and_right_clicks_as_its_keys() {
    let lane = |app: &mut App| {
        crate::test_support::press_shift(app, 'A');
        frame_at(app, BIG.0, BIG.1);
    };
    let mut mouse = crate::test_mouse_edit::roll_app(&[(60, 0, 240)]);
    lane(&mut mouse);
    let mut keys = crate::test_mouse_edit::roll_app(&[(60, 0, 240)]);
    lane(&mut keys);
    let velocity = |app: &App| app.nav.active_clip().unwrap().notes[0].velocity;
    let at = crate::test_mouse_edit::find(&mouse, |t| matches!(t, Target::LaneCell { col: 0, .. }));
    wheel(&mut mouse, BIG, at, true);
    press(&mut keys, KeyCode::Char('k'));
    assert_eq!(velocity(&mouse), velocity(&keys), "the wheel is not k");
    assert_ne!(velocity(&mouse), 100);
    right_click(&mut mouse, BIG, at);
    press(&mut keys, KeyCode::Char('d'));
    assert_eq!(velocity(&mouse), velocity(&keys), "the right-click is not d");
}

/// The playground's quantum chip: a click steps it on, a right-click back.
#[test]
fn the_playgrounds_chips_step_back_on_a_right_click() {
    use crate::ui::hit::Spot;
    let mut app = crate::test_playground::song();
    crate::test_playground::with_circles(&mut app);
    frame_at(&mut app, BIG.0, BIG.1);
    let was = app.nav.playground.quantum;
    let at = cells(&app, Target::Playground(Spot::Quantum))[0];
    click(&mut app, BIG, at);
    assert_ne!(app.nav.playground.quantum, was);
    right_click(&mut app, BIG, at);
    assert_eq!(app.nav.playground.quantum, was);
    assert!(app.nav.context_menu.is_none(), "a menu opened");
}

/// A chip on the add browser's recent strip presses its digit: the sound
/// added again, as `1` adds it.
#[test]
fn a_recent_chip_adds_as_its_digit() {
    use phosphor_app::state::add_browser::Pick;
    let mut app = crate::test_mouse::app();
    app.nav.instrument_modal.prefs.recent = vec![Pick::instrument(InstrumentType::Synth)];
    crate::test_mouse::space(&mut app, 'a');
    frame_at(&mut app, BIG.0, BIG.1);
    let key = Target::Key(KeyCode::Char('1'), crossterm::event::KeyModifiers::NONE);
    let spot = cells(&app, key);
    assert!(!spot.is_empty(), "no recent chip drawn");
    let tracks = app.nav.tracks.len();
    single(&mut app, BIG, spot[spot.len() / 2]);
    assert_eq!(app.nav.tracks.len(), tracks + 1, "the chip added nothing");
}

/// Each key written on an audio track's panel is a button for it, drawn
/// on its own letter: `i` there switches monitoring.
#[test]
fn the_audio_panels_keys_press_when_clicked() {
    let mut app = crate::test_mouse::app();
    app.create_audio_track();
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    frame_at(&mut app, BIG.0, BIG.1);
    let text = crate::test_support::screen(&app, BIG.0, BIG.1);
    let lines: Vec<Vec<char>> = text.lines().map(|l| l.chars().collect()).collect();
    let keys: Vec<(u16, u16, char)> = app
        .mouse
        .hits
        .spots()
        .filter_map(|(r, t)| match t {
            Target::TabKey(_, key) => Some((r.x, r.y, key)),
            _ => None,
        })
        .collect();
    assert_eq!(keys.len(), 10, "the panel's keys");
    for &(x, y, key) in &keys {
        assert_eq!(lines[usize::from(y)][usize::from(x)], key, "the button for {key} is not on its letter");
    }
    let monitoring = app.nav.current_track().unwrap().monitor;
    let &(x, y, _) = keys.iter().find(|k| k.2 == 'i').unwrap();
    click(&mut app, BIG, (x, y));
    assert_ne!(app.nav.current_track().unwrap().monitor, monitoring, "i did not switch monitoring");
}
