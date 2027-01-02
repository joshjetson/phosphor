//! The drags a musician makes on the song every day, as a terminal sends
//! them — SGR bytes through the real event loop: a fade's shape up its
//! handle, an audio clip's gain on its tag, an automation segment bent on
//! its line, the wheel over the bar numbers, a tempo change and a section's
//! start carried along the ruler's strip, and the column numbers over the
//! piano roll and the step grid. Each is a key's own edit, one undo step.

use std::path::PathBuf;
use std::sync::Arc;

use crossterm::event::KeyCode;

use phosphor_app::state::ruler::RulerRow;
use phosphor_core::project::TrackKind;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::state::*;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{double, drag, run, wheel, BIG};
use crate::test_sgr::{report, sgr};
use crate::test_support::{press, press_shift};
use crate::ui::hit::{Edge, Target};

const BEAT: i64 = Transport::PPQ;

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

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

/// An audio track with one sixteen-beat clip, held with Enter.
fn audio_app() -> (App, usize) {
    let mut app = crate::test_mouse::app();
    app.create_audio_track();
    let track = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
    let pcm = Arc::new(SamplePcm { data: vec![0.3; 44_100 * 20], channels: 1, sample_rate: 44_100.0 });
    let audio = AudioClip::of_take(AudioTake { path: PathBuf::from("t.wav"), pcm: Some(pcm), skip: 0 });
    app.place_clip(track, Clip::of_audio(0, 16 * BEAT, audio));
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_cursor = track;
    app.nav.track_selected = true;
    app.nav.track_element = TrackElement::Clip(0);
    press(&mut app, KeyCode::Enter);
    frame_at(&mut app, BIG.0, BIG.1);
    (app, track)
}

fn audio(app: &App, track: usize) -> &AudioClip {
    app.nav.tracks[track].clips[0].audio.as_ref().unwrap()
}

/// A fade's handle dragged up steps its shape as `k` in the fades mode
/// does, one undo step; dragged sideways it still sets the length; a
/// double click opens the fades mode on that end.
#[test]
fn a_fades_handle_drags_its_shape_up_and_its_length_across() {
    let (mut app, track) = audio_app();
    press(&mut app, KeyCode::Char('f'));
    for _ in 0..4 {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Esc);
    frame_at(&mut app, BIG.0, BIG.1);
    let fade = audio(&app, track).fades.fade_in;
    assert!(fade.is_on(), "no fade made");
    let at = cells(&app, Target::FadeHandle(track, 0, Edge::Left))[0];
    let before = steps(&app);
    drag(&mut app, BIG, at, (at.0, at.1.saturating_sub(2)));
    let now = audio(&app, track).fades.fade_in;
    assert_eq!(now.shape, fade.shape.cycle(2), "two rows up is two steps of shape");
    assert_eq!(now.ticks, fade.ticks, "a shape drag moved the length");
    assert_eq!(steps(&app), before + 1, "the drag is one undo step");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(audio(&app, track).fades.fade_in.shape, fade.shape, "u took the shape back");
    frame_at(&mut app, BIG.0, BIG.1);
    let at = cells(&app, Target::FadeHandle(track, 0, Edge::Left))[0];
    drag(&mut app, BIG, at, (at.0 + 3, at.1));
    assert!(audio(&app, track).fades.fade_in.ticks > fade.ticks, "sideways no longer sets the length");
    assert_eq!(audio(&app, track).fades.fade_in.shape, fade.shape, "a length drag bent the shape");
    frame_at(&mut app, BIG.0, BIG.1);
    let at = cells(&app, Target::FadeHandle(track, 0, Edge::Left))[0];
    app.mouse.last = None;
    double(&mut app, BIG, at);
    assert!(app.nav.fade_mode.is_some(), "a double click did not open the fades mode");
}

/// A held audio clip wears a gain tag: every cell of it dragged up turns
/// the gain up, one undo step; a double click puts it back to 0 dB, as
/// Backspace in the clip's view does.
#[test]
fn an_audio_clips_gain_tag_drags_and_double_clicks_back_to_zero() {
    let (app, track) = audio_app();
    let tag = cells(&app, Target::ClipGain(track, 0));
    assert!(!tag.is_empty(), "the held clip has no gain tag");
    for &cell in &tag {
        let (mut app, track) = audio_app();
        let before = steps(&app);
        drag(&mut app, BIG, cell, (cell.0, cell.1.saturating_sub(3)));
        let db = phosphor_dsp::meter::db_of(audio(&app, track).gain).unwrap();
        assert!((db - 3.0).abs() < 0.01, "three rows up from {cell:?} is +3 dB, got {db}");
        assert_eq!(steps(&app), before + 1, "from {cell:?}: one undo step");
        press(&mut app, KeyCode::Char('u'));
        assert!((audio(&app, track).gain - 1.0).abs() < 1e-4, "u took the gain back");
    }
    let (mut app, track) = audio_app();
    let at = tag[0];
    drag(&mut app, BIG, at, (at.0, at.1.saturating_sub(2)));
    frame_at(&mut app, BIG.0, BIG.1);
    let at = cells(&app, Target::ClipGain(track, 0))[0];
    app.mouse.last = None;
    double(&mut app, BIG, at);
    assert!((audio(&app, track).gain - 1.0).abs() < 1e-4, "a double click did not put it back to 0 dB");
    // The key the double click stands for, in the clip's view.
    drag(&mut app, BIG, at, (at.0, at.1.saturating_sub(1)));
    app.nav.open_clip_view(track, 0);
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    press(&mut app, KeyCode::Backspace);
    assert!((audio(&app, track).gain - 1.0).abs() < 1e-4, "Backspace did not put it back to 0 dB");
}

/// The first track's volume lane with two points a few bars apart, the
/// second higher, drawn with the keys.
fn two_points() -> App {
    let mut app = crate::test_mouse::app();
    press_shift(&mut app, 'A');
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('a'));
    for _ in 0..12 {
        press(&mut app, KeyCode::Char('l'));
    }
    press_shift(&mut app, 'K');
    press_shift(&mut app, 'K');
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

fn lane(app: &App) -> &phosphor_app::envelope::Lane {
    app.nav.current_track().unwrap().automation.shown_lane().unwrap()
}

/// A drag up that starts on the line between two points bends that
/// segment, as `.` does, one undo step; `0` straightens it again.
#[test]
fn a_drag_on_an_automation_line_bends_its_segment() {
    let mut app = two_points();
    assert_eq!(lane(&app).points.len(), 2);
    let track = app.nav.track_cursor;
    let rect = app.mouse.hits.tallest(Target::Envelope(track)).expect("the lane");
    let (a, b) = (lane(&app).points[0].tick, lane(&app).points[1].tick);
    let x = (rect.x..rect.right()).find(|&x| app.lane_tick(x).is_some_and(|t| t > a + (b - a) / 3)).unwrap();
    let tick = app.lane_tick(x).unwrap();
    let pos = lane(&app).position_at(tick).unwrap();
    let levels = usize::from(rect.height) * 4;
    let row = rect.y + (((1.0 - pos) * (levels - 1) as f32).round() as usize / 4) as u16;
    let before = steps(&app);
    drag(&mut app, BIG, (x, row), (x, row.saturating_sub(2)));
    assert_eq!(lane(&app).points.len(), 2, "the drag drew instead of bending");
    assert!(lane(&app).points[0].bend > 0.0, "the segment did not bend up");
    assert_eq!(steps(&app), before + 1, "the bend is one undo step");
    press(&mut app, KeyCode::Char('0'));
    assert_eq!(lane(&app).points[0].bend, 0.0, "0 did not straighten it");
}

/// The wheel over the bar numbers zooms the lanes, in and out.
#[test]
fn the_wheel_over_the_bar_numbers_zooms_the_lanes() {
    let mut app = crate::test_mouse::app();
    frame_at(&mut app, BIG.0, BIG.1);
    let ruler = app.mouse.hits.find(Target::Ruler).unwrap();
    let at = (ruler.x + ruler.width / 2, ruler.y);
    let bars = app.nav.timeline.bars;
    wheel(&mut app, BIG, at, true);
    assert!(app.nav.timeline.bars < bars, "the wheel up did not zoom in");
    wheel(&mut app, BIG, at, false);
    wheel(&mut app, BIG, at, false);
    assert!(app.nav.timeline.bars > bars, "the wheel down did not zoom out");
}

/// The first x on the strip's `row` whose bar is `bar` (from 0).
fn strip_x(app: &App, row: RulerRow, bar: i64) -> (u16, u16) {
    let rect = app.mouse.hits.find(Target::Strip(row)).expect("the strip row");
    let x = (rect.x..rect.right()).find(|&x| app.lane_tick_within(x).is_some_and(|t| app.nav.tempo.bar_at(t) == bar)).unwrap();
    (x, rect.y)
}

/// A tempo change and a section's start, pressed on the ruler's strip and
/// dragged two bars on, move there — the section's music staying put —
/// each one undo step; `v` on the sections row carries a start by key.
#[test]
fn points_on_the_ruler_strip_drag_along_their_rows() {
    let mut app = crate::test_mouse::app();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('t'));
    assert!(app.nav.ruler.open, "space t did not open the ruler");
    app.nav.ruler.row = RulerRow::Tempo;
    for _ in 0..2 {
        press(&mut app, KeyCode::Char('l'));
    }
    // What `a` and a typed 140 land as.
    app.ruler_value_typed("140");
    frame_at(&mut app, BIG.0, BIG.1);
    let bar = |app: &App, tick: i64| app.nav.tempo.bar_at(tick);
    assert_eq!(bar(&app, app.nav.tempo.tempos()[1].tick), 2, "the tempo change is not at bar 3");
    let before = steps(&app);
    let (from, to) = (strip_x(&app, RulerRow::Tempo, 2), strip_x(&app, RulerRow::Tempo, 4));
    drag(&mut app, BIG, from, to);
    assert_eq!(bar(&app, app.nav.tempo.tempos()[1].tick), 4, "the tempo change did not follow the drag");
    assert!(!app.nav.ruler.held, "letting go did not put it down");
    assert_eq!(steps(&app), before + 1, "the carry is one undo step");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(bar(&app, app.nav.tempo.tempos()[1].tick), 2, "u did not take the move back");

    // A section at bar 3, carried by key, then by the mouse.
    app.nav.ruler.row = RulerRow::Section;
    app.nav.ruler.cursor = app.nav.tempo.bar_start(2);
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Enter);
    let clips: Vec<(i64, i64)> = app.nav.tracks[0].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect();
    press(&mut app, KeyCode::Char('v'));
    assert!(app.nav.ruler.held, "v did not hold the section's start");
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(bar(&app, app.nav.tempo.sections()[0].tick), 3, "v and l did not move the start a bar");
    frame_at(&mut app, BIG.0, BIG.1);
    let (from, to) = (strip_x(&app, RulerRow::Section, 3), strip_x(&app, RulerRow::Section, 5));
    drag(&mut app, BIG, from, to);
    assert_eq!(bar(&app, app.nav.tempo.sections()[0].tick), 5, "the section's start did not follow the drag");
    let after: Vec<(i64, i64)> = app.nav.tracks[0].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect();
    assert_eq!(after, clips, "moving a section's start moved its music");
}

/// On a frozen track the gain tag asks to unfreeze first and the gain
/// stays where it was.
#[test]
fn the_gain_tag_asks_first_on_a_frozen_track() {
    let (mut app, track) = audio_app();
    crate::test_frozen_handles::freeze(&mut app);
    let at = cells(&app, Target::ClipGain(track, 0))[0];
    drag(&mut app, BIG, at, (at.0, at.1.saturating_sub(2)));
    assert!(app.nav.confirm_modal.open, "the gain tag did not ask");
    assert!((audio(&app, track).gain - 1.0).abs() < 1e-4, "a frozen clip's gain moved");
}

/// A section's start stops short of the song's end mark, saying why; the
/// first section carried off bar 1 says the bars before it are in no
/// section.
#[test]
fn a_section_start_stops_at_the_songs_end_and_says_what_it_leaves() {
    let mut app = crate::test_mouse::app();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('t'));
    app.nav.ruler.row = RulerRow::Section;
    app.nav.ruler.cursor = 0;
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Enter);
    app.nav.ruler.cursor = app.nav.tempo.bar_start(3);
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(app.nav.tempo.end(), Some(app.nav.tempo.bar_start(3)), "no end mark");
    app.nav.ruler.cursor = 0;
    press(&mut app, KeyCode::Char('v'));
    for _ in 0..5 {
        press(&mut app, KeyCode::Char('l'));
    }
    let said = app.live_status().unwrap_or_default().to_string();
    assert_eq!(app.nav.tempo.bar_at(app.nav.tempo.sections()[0].tick), 2, "the start went onto or past the end");
    assert!(said.contains("past the end of the song"), "it did not say why: {said}");
    press(&mut app, KeyCode::Enter);
    let said = app.live_status().unwrap_or_default().to_string();
    assert!(said.contains("bars 1\u{2013}2 are in no section"), "it did not say what it left: {said}");
}

/// Every cell of the number row over the piano roll puts the column
/// cursor on the column under it; every step number over the step grid
/// puts the grid's cursor on that step.
#[test]
fn the_numbers_over_the_roll_and_the_grid_pick_their_column() {
    let mut app = crate::test_mouse_edit::roll_app(&[(60, 0, 240)]);
    frame_at(&mut app, BIG.0, BIG.1);
    let header = app.mouse.hits.spots().find_map(|(r, t)| matches!(t, Target::RollHeader { .. }).then_some(r)).expect("the number row");
    for x in header.x..header.right() {
        let Some((_, Target::RollColumn(col))) = app.mouse.hits.at(x, header.y) else { panic!("no column at {x}") };
        app.mouse.last = None;
        run(&mut app, BIG, vec![sgr(&report(0, (x, header.y), false)), sgr(&report(0, (x, header.y), true))]);
        assert_eq!(app.nav.clip_view.piano_roll.column, usize::from(col), "a click at {x}");
    }
    let mut app = crate::test_mouse_edit::grid_app();
    frame_at(&mut app, BIG.0, BIG.1);
    let numbers: Vec<(ratatui::layout::Rect, usize)> = app
        .mouse
        .hits
        .spots()
        .filter_map(|(r, t)| match t {
            Target::SeqStep(s) => Some((r, s)),
            _ => None,
        })
        .collect();
    assert!(!numbers.is_empty(), "no step numbers");
    for (r, step) in numbers.into_iter().rev() {
        for x in r.x..r.right() {
            app.mouse.last = None;
            run(&mut app, BIG, vec![sgr(&report(0, (x, r.y), false)), sgr(&report(0, (x, r.y), true))]);
            let cursor = app.nav.current_track().unwrap().sequencer.as_deref().unwrap().step_cursor();
            assert_eq!(cursor, step, "a click at {x} on step {}", step + 1);
        }
    }
}
