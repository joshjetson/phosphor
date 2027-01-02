//! The live lanes, drawn the way the front end draws them.

use super::gather::{self, Window};
use crate::app::App;
use crate::state::InstrumentType;
use crate::test_chords::tests::clip_of;
use phosphor_app::motion::Level;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;
use ratatui::buffer::Buffer;

const BAR: i64 = Transport::PPQ * 4;
const W: u16 = 160;
const H: u16 = 50;

/// A track playing `instrument`, with motion on full — the lanes are
/// motion, and every test here but the one about motion off wants them.
fn app_with(instrument: InstrumentType) -> (App, usize) {
    let (mut app, ti) = crate::test_chords::tests::app_with(instrument);
    app.nav.motion.level = Level::Full;
    (app, ti)
}

/// With motion off the box stays the inspector while the song plays: the
/// screen as it always was.
#[test]
fn with_motion_off_the_box_stays_the_inspector() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    app.nav.motion.level = Level::Off;
    app.engine.transport.play();
    let text = box_rows(&frame(&app)).join("\n");
    assert!(text.contains("velocity spread"), "the lanes showed with motion off:\n{text}");
}

fn frame(app: &App) -> Buffer {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(W, H)).unwrap();
    let snap = app.engine.transport.snapshot();
    terminal.draw(|f| crate::ui::render(f, &snap, &app.nav, None)).unwrap();
    terminal.backend().buffer().clone()
}

/// The box beside the roll, a row a string, frame included.
fn box_rows(buf: &Buffer) -> Vec<String> {
    (0..H).map(|y| (W - super::super::note_inspector_width(W)..W).map(|x| buf[(x, y)].symbol()).collect()).collect()
}

/// Where the lane labelled `label` has its chip: the row, and a cell of it.
fn chip(buf: &Buffer, label: &str) -> Option<(u16, u16)> {
    let rows = box_rows(buf);
    let x0 = W - super::super::note_inspector_width(W);
    rows.iter().enumerate().find_map(|(y, row)| {
        row.find(label).map(|i| (y as u16, x0 + row[..i].chars().count() as u16))
    })
}

/// The label track `ti`'s lane is drawn with, as the screen shows it.
fn lane_label(app: &App, ti: usize) -> String {
    gather::label(&app.nav.tracks[ti].name).iter().collect::<String>().trim_end().to_string()
}

/// Stopped, the box is the inspector as it was, with no title on its frame.
#[test]
fn stopped_the_box_is_the_inspector_without_a_title() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    let rows = box_rows(&frame(&app));
    let text = rows.join("\n");
    assert!(text.contains("velocity spread"), "the inspector is not shown:\n{text}");
    let top = rows.iter().find(|r| r.starts_with('\u{250C}')).expect("the box's frame");
    assert!(top.chars().skip(1).take(26).all(|c| c == '\u{2500}'), "the frame still has a title: {top}");
    assert!(chip(&frame(&app), &lane_label(&app, ti)).is_none(), "lanes drawn while stopped");
}

/// Playing, the box is the lanes: the open track's label under the hit
/// line, and the cursor's note on the bottom row.
#[test]
fn playing_the_box_is_the_lanes() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    app.engine.transport.play();
    let buf = frame(&app);
    let text = box_rows(&buf).join("\n");
    assert!(!text.contains("velocity spread"), "the inspector is still up:\n{text}");
    assert!(chip(&buf, &lane_label(&app, ti)).is_some(), "no lane label:\n{text}");
    assert!(text.contains('\u{2500}') || text.contains('\u{2501}'), "no hit line:\n{text}");
}

/// A note lights its lane's label on the tick the playhead reaches its
/// start, not a tick before — and a tick before, its block sits on the row
/// just over the hit line.
#[test]
fn a_note_lights_its_lane_as_the_playhead_reaches_it() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    let label = lane_label(&app, ti);
    app.engine.transport.play();
    let glow = crate::theme::lane_glow();

    app.engine.transport.set_position(BAR - 1);
    let buf = frame(&app);
    let (y, x) = chip(&buf, &label).expect("a chip");
    assert_ne!(buf[(x, y)].bg, glow, "the label lit before its note");
    // The block, a tick away, fills the bottom of the row over the line.
    let over = y - 2;
    let row: String = box_rows(&buf)[usize::from(over)].clone();
    let x0 = W - super::super::note_inspector_width(W);
    let block_cells = (x0..W).filter(|&cx| buf[(cx, over)].symbol() != " " || buf[(cx, over)].bg != buf[(x0 + 1, over)].bg).count();
    assert!(block_cells > 0, "no block just over the hit line: {row}");

    app.engine.transport.set_position(BAR);
    let buf = frame(&app);
    let (y, x) = chip(&buf, &label).expect("a chip");
    assert_eq!(buf[(x, y)].bg, glow, "the label did not light as its note began");
    // The sounding note glows on the road.
    let lit = (x0..W).any(|cx| buf[(cx, y - 2)].bg == glow || buf[(cx, y - 2)].fg == glow);
    assert!(lit, "the sounding note does not glow");
}

/// A muted track's lane never lights: the box shows what is heard.
#[test]
fn a_muted_lane_never_lights() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62]);
    app.nav.tracks[ti].muted = true;
    app.engine.transport.play();
    app.engine.transport.set_position(BAR);
    let buf = frame(&app);
    let (y, x) = chip(&buf, &lane_label(&app, ti)).expect("a chip");
    assert_ne!(buf[(x, y)].bg, crate::theme::lane_glow());
}

/// Keys held while stopped bring the lanes up, the keys' track lit.
#[test]
fn held_keys_bring_the_lanes_up_while_stopped() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62]);
    app.nav.live_keys.set(60, true);
    let buf = frame(&app);
    let text = box_rows(&buf).join("\n");
    let (y, x) = chip(&buf, &lane_label(&app, ti)).unwrap_or_else(|| panic!("no lanes for held keys:\n{text}"));
    assert!(app.nav.tracks[ti].is_midi_target(), "the new track does not take the keys");
    assert_eq!(buf[(x, y)].bg, crate::theme::lane_glow(), "the keys' lane is not lit");
}

/// Ten thousand notes, in no order: the notes are sorted once, not every
/// frame, and a frame gathers the bar ahead — a handful — not the clip.
#[test]
fn ten_thousand_notes_cost_a_window() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60]);
    let sixteenth = Transport::PPQ / 4;
    let clip = &mut app.nav.tracks[ti].clips[0];
    clip.length_ticks = 10_000 * sixteenth;
    // Reversed, and every other one swapped, so the clip's order is not
    // the order they start in.
    clip.notes = (0..10_000i64).rev().map(|i| NoteSnapshot::new(48 + (i % 24) as u8, 100, i * sixteenth, sixteenth)).collect();
    clip.notes.chunks_mut(2).for_each(<[NoteSnapshot]>::reverse);
    app.engine.transport.play();
    frame(&app);
    let sorted = gather::sorts();
    for step in 0..60 {
        app.engine.transport.set_position(100 * BAR + step * 64);
        frame(&app);
    }
    assert_eq!(gather::sorts(), sorted, "a frame that changed nothing sorted the notes again");
    let snap = app.engine.transport.snapshot();
    let window = Window::of(&app.nav.tempo, snap.position_ticks);
    let lanes = gather::lanes(&app.nav, &snap, window, false);
    let gathered = gather::with_notes(&app.nav, &snap, &lanes, window, <[_]>::len);
    // A bar of sixteenths and the few just behind the playhead.
    assert!((16..=24).contains(&gathered), "gathered {gathered} notes for a bar");
    assert!(gathered <= gather::MAX_NOTES);
}

/// The bar ahead is the window, and a note the transport loop brings round
/// comes down after the loop's end, not lost at it.
#[test]
fn the_loop_brings_its_start_round_behind_its_end() {
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    app.engine.transport.set_loop_range(0, 2 * BAR);
    app.engine.transport.toggle_loop();
    app.engine.transport.play();
    app.engine.transport.set_position(2 * BAR - Transport::PPQ);
    let snap = app.engine.transport.snapshot();
    let window = Window::of(&app.nav.tempo, snap.position_ticks);
    assert_eq!(window.ahead, BAR);
    let lanes = gather::lanes(&app.nav, &snap, window, false);
    let froms: Vec<i64> = gather::with_notes(&app.nav, &snap, &lanes, window, |notes| notes.iter().map(|n| n.from).collect());
    // The loop's first note, a beat ahead, after the wrap; nothing from
    // bar 3, which the loop never reaches.
    assert!(froms.contains(&Transport::PPQ), "the wrapped note is missing: {froms:?}");
    assert!(!froms.iter().any(|&f| f > Transport::PPQ && f < BAR), "notes past the loop's end: {froms:?}");
}

/// In a terminal the lanes' picture for a window is never worked out:
/// once the first frame has made the note order's room, drawing the lanes
/// while a note sounds reaches the allocator not once, and keeps no
/// picture.
#[test]
fn a_terminal_works_out_no_lane_picture_and_allocates_nothing() {
    use crate::test_fx_eq::tests::alloc_count::allocations_during;
    assert!(!crate::pixels::on());
    let (mut app, ti) = app_with(InstrumentType::Synth);
    clip_of(&mut app, ti, &[60, 62, 64, 65]);
    app.engine.transport.play();
    app.engine.transport.set_position(Transport::PPQ / 4);
    let snap = app.engine.transport.snapshot();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(30, 30)).unwrap();
    let area = ratatui::layout::Rect::new(1, 1, 28, 28);
    let mut counts = Vec::new();
    for _ in 0..2 {
        terminal.draw(|f| counts.push(allocations_during(|| super::render(f, area, &app.nav, &snap, None)))).unwrap();
    }
    assert!(terminal.backend().buffer().content.iter().any(|c| c.symbol() == "\u{2501}"), "the lanes were not drawn");
    assert_eq!(counts[1], 0, "the lanes reached the allocator in a terminal: {counts:?}");
    assert!(crate::pixels::tests::sink_untouched(), "the terminal kept a picture");
}

/// Every theme draws the lanes in its own colours, and a lit label reads.
#[test]
fn a_lit_label_reads_in_every_theme() {
    for index in 0..crate::theme::THEME_COUNT {
        crate::theme::set_theme(index);
        let glow = crate::theme::lane_glow();
        let rest = crate::theme::blend(crate::theme::bg_val(), crate::theme::normal_val(), 10);
        for chip in [glow, rest] {
            let ink = crate::theme::ink_on(chip);
            let ratio = crate::theme::legible_contrast(ink, chip);
            assert!(ratio >= 4.5, "{}: a label reads {ratio:.2}:1", crate::theme::theme_name());
        }
        let road = crate::theme::legible_contrast(glow, super::lane_fill(0));
        assert!(road >= 2.0, "{}: a sounding note is {road:.2}:1 on its lane", crate::theme::theme_name());
    }
    crate::theme::set_theme(0);
}
