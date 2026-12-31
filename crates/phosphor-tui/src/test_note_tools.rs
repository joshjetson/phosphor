//! The piano roll's note tools, through the real keys: quantize on a
//! highlight or the whole clip, the cards' live preview, Esc and one undo
//! step, the played timing kept, the groove played and printed, a take
//! recorded against it, duplicate, chop, legato, fit to scale, the octave
//! keys, the notes menu by key and by right-click — and the card whole on
//! the smallest screen.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::context_menu::Scope;
use phosphor_app::state::{ClipTab, ClipViewFocus, GridResolution, InstrumentType, Pane, PianoRollFocus};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::groove::Groove;
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::{frame, frame_at, mouse, space};
use crate::test_support::{press, press_ctrl, press_shift, screen};
use crate::ui::hit::Target;

const BAR: i64 = 4 * Transport::PPQ;

/// A synth track with one bar of `notes`, open in the roll on a sixteenth
/// grid, browsing, a frame drawn.
fn roll(notes: Vec<NoteSnapshot>) -> (App, usize) {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let ti = app.nav.track_cursor;
    app.nav.tracks[ti].clips.push(crate::state::Clip::of_notes(0, BAR, notes));
    app.nav.open_clip_view(ti, 0);
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
    app.nav.clip_view.piano_roll.grid = GridResolution::Sixteenth;
    frame(&mut app);
    (app, ti)
}

fn n(pitch: u8, start: i64, len: i64) -> NoteSnapshot {
    NoteSnapshot::new(pitch, 100, start, len)
}

fn notes(app: &App, ti: usize) -> Vec<(u8, i64, i64)> {
    let mut all: Vec<_> = app.nav.tracks[ti].clips[0].notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks)).collect();
    all.sort_unstable_by_key(|&(p, s, _)| (s, p));
    all
}

fn starts(app: &App, ti: usize) -> Vec<i64> {
    notes(app, ti).into_iter().map(|(_, s, _)| s).collect()
}

/// Columns `from..=to` of the roll highlighted, as H/L leave them.
fn highlight(app: &mut App, from: usize, to: usize) {
    let pr = &mut app.nav.clip_view.piano_roll;
    pr.column = from;
    pr.highlight_start = Some(from);
    pr.highlight_end = Some(to);
}

fn status(app: &App) -> String {
    app.live_status().unwrap_or_default().to_string()
}

fn sloppy() -> Vec<NoteSnapshot> {
    vec![n(60, 250, 100), n(62, 470, 100), n(64, 1010, 400)]
}

#[test]
fn q_quantizes_the_highlight_and_leaves_the_rest() {
    let (mut app, ti) = roll(sloppy());
    let columns = app.nav.clip_view.piano_roll.column_count;
    assert_eq!(columns, 16, "a bar of sixteenths");
    highlight(&mut app, 0, 3);
    let steps = app.nav.undo_stack.done().len();
    press_shift(&mut app, 'Q');
    assert_eq!(starts(&app, ti), vec![240, 480, 1010], "the note outside the highlight moved");
    assert!(status(&app).contains("quantized 2 notes"), "{}", status(&app));
    assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "not one undo step");
    app.perform_undo();
    assert_eq!(starts(&app, ti), vec![250, 470, 1010]);
}

#[test]
fn with_nothing_highlighted_q_is_the_whole_clip() {
    let (mut app, ti) = roll(sloppy());
    press_shift(&mut app, 'Q');
    assert_eq!(starts(&app, ti), vec![240, 480, 960]);
    assert!(status(&app).contains("whole clip quantized"), "{}", status(&app));
}

#[test]
fn the_quantize_card_plays_its_change_and_esc_puts_it_back() {
    let (mut app, ti) = roll(sloppy());
    let steps = app.nav.undo_stack.done().len();
    space(&mut app, 'q');
    assert!(app.nav.note_card.is_some(), "Space then q opened no card");
    assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- QUANTIZE --");
    // The card plays it already: all the way, on the roll's grid.
    assert_eq!(starts(&app, ti), vec![240, 480, 960]);
    let shot = screen(&app, 120, 40);
    assert!(shot.contains("quantize") && shot.contains("whole clip"), "the card is not drawn:\n{shot}");
    // Down to strength and six steps softer: 70%.
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    for _ in 0..6 {
        press(&mut app, KeyCode::Char('h'));
    }
    assert_eq!(app.nav.card_settings.quantize.strength, 70);
    assert_eq!(starts(&app, ti), vec![243, 477, 975], "the preview is not 70% of the way");
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.note_card.is_none());
    assert_eq!(starts(&app, ti), vec![250, 470, 1010], "Esc left the notes moved");
    assert_eq!(app.nav.undo_stack.done().len(), steps, "a card put back took an undo step");
    // Again, kept: one step, and the softer setting stays for Q.
    space(&mut app, 'q');
    press(&mut app, KeyCode::Enter);
    assert_eq!(starts(&app, ti), vec![243, 477, 975]);
    assert_eq!(app.nav.undo_stack.done().len(), steps + 1);
    assert_eq!(app.nav.card_settings.quantize.strength, 70, "the card forgot its strength");
}

#[test]
fn a_softer_quantize_after_a_full_one_works_from_the_played_take() {
    let (mut app, ti) = roll(sloppy());
    press_shift(&mut app, 'Q');
    assert_eq!(starts(&app, ti), vec![240, 480, 960]);
    app.nav.card_settings.quantize.strength = 50;
    press_shift(&mut app, 'Q');
    assert_eq!(starts(&app, ti), vec![245, 475, 985], "the second quantize worked from the first");
    // Played timing back, from the notes menu.
    press(&mut app, KeyCode::Char('?'));
    let menu = app.nav.context_menu.as_ref().expect("? opened no menu");
    assert_eq!(menu.scope, Scope::Notes);
    let line = menu.lines().iter().position(|l| matches!(l, phosphor_app::state::context_menu::Line::Item { label: "played timing back", .. })).unwrap();
    app.run_context_line(line);
    assert_eq!(starts(&app, ti), vec![250, 470, 1010], "the take did not come back");
}

#[test]
fn swing_in_the_card_puts_the_offbeats_on_the_swung_lines() {
    let hats: Vec<NoteSnapshot> = (0..4).map(|k| n(42, k * 240 + 7, 60)).collect();
    let (mut app, ti) = roll(hats);
    space(&mut app, 'q');
    press(&mut app, KeyCode::Char('j'));
    // L walks the MPC's steps: 54, 58, 62.
    for _ in 0..3 {
        press_shift(&mut app, 'L');
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(starts(&app, ti), vec![0, 297, 480, 777]);
}

#[test]
fn the_groove_swings_what_plays_and_the_notes_stay_put() {
    let hats: Vec<NoteSnapshot> = (0..16).map(|k| n(42, k * 240, 100)).collect();
    let (mut app, ti) = roll(hats);
    let drawn = notes(&app, ti);
    press(&mut app, KeyCode::Char(';'));
    assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- GROOVE --");
    for _ in 0..3 {
        press_shift(&mut app, 'L');
    }
    press(&mut app, KeyCode::Enter);
    let clip = &app.nav.tracks[ti].clips[0];
    assert_eq!(clip.groove, Some(Groove { swing: 62, ..Groove::straight(240) }));
    assert_eq!(notes(&app, ti), drawn, "the groove moved the drawn notes");
    let ons: Vec<i64> = clip.events_for_audio(&app.nav.tempo).iter().filter(|e| e.status & 0xF0 == 0x90).map(|e| e.tick).take(4).collect();
    assert_eq!(ons, vec![0, 297, 480, 777]);
    frame(&mut app);
    let shot = screen(&app, 140, 40);
    assert!(shot.contains("swing 62 1/16"), "the header does not say the groove:\n{shot}");
    // Written in with c: the notes where they were heard, the groove off.
    press(&mut app, KeyCode::Char(';'));
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.nav.tracks[ti].clips[0].groove, None);
    assert_eq!(starts(&app, ti)[..4], [0, 297, 480, 777]);
    app.perform_undo();
    assert_eq!(notes(&app, ti), drawn, "undo did not take the print back");
    assert!(app.nav.tracks[ti].clips[0].groove.is_some(), "undo did not give the groove back");
}

#[test]
fn a_take_recorded_into_a_swung_clip_plays_where_it_was_played() {
    let (mut app, ti) = roll(vec![n(36, 0, 100)]);
    app.nav.tracks[ti].clips[0].groove = Some(Groove { swing: 62, ..Groove::straight(240) });
    let id = app.nav.tracks[ti].mixer_id.unwrap();
    // Played on the swung e of beat one and the swung a of beat two.
    let snap = phosphor_core::clip::ClipSnapshot {
        track_id: id,
        clip_index: 0,
        start_tick: 0,
        length_ticks: BAR,
        event_count: 4,
        notes: vec![n(60, 297, 100), n(62, 960 + 720 + 57, 100)],
        controls: Vec::new(),
        played: false,
    };
    app.engine.transport.set_loop_bars(1, 1);
    app.engine.transport.start_loop_record();
    app.nav.receive_clip_snapshot(snap, true);
    app.engine.transport.stop_loop_record();
    let clip = &app.nav.tracks[ti].clips[0];
    assert!(clip.groove.is_some(), "the take landed the clip straight");
    let stored: Vec<i64> = clip.notes.iter().filter(|n| n.note >= 60).map(|n| n.start_tick).collect();
    assert_eq!(stored, vec![240, 960 + 720], "the take was not kept on the grid it was played against");
    let ons: Vec<i64> = clip.events_for_audio(&app.nav.tempo).iter().filter(|e| e.status & 0xF0 == 0x90 && e.data1 >= 60).map(|e| e.tick).collect();
    assert_eq!(ons, vec![297, 960 + 720 + 57], "the take does not play where it was played");
}

#[test]
fn d_lays_a_run_of_copies_growing_the_clip() {
    let (mut app, ti) = roll(vec![n(60, 0, 240), n(64, 480, 240)]);
    highlight(&mut app, 0, 15);
    press_shift(&mut app, 'D');
    assert_eq!(app.nav.tracks[ti].clips[0].length_ticks, 2 * BAR, "the clip did not grow for the copy");
    assert_eq!(starts(&app, ti), vec![0, 480, BAR, BAR + 480]);
    assert_eq!(app.nav.clip_view.piano_roll.highlight_range(), Some((16, 31)), "the highlight did not go onto the copy");
    frame(&mut app);
    press_ctrl(&mut app, 'd');
    assert_eq!(app.nav.tracks[ti].clips[0].length_ticks, 3 * BAR);
    assert_eq!(starts(&app, ti).len(), 6, "Ctrl+D did not copy again");
    app.perform_undo();
    assert_eq!(app.nav.tracks[ti].clips[0].length_ticks, 2 * BAR, "undo left the growth");
    assert_eq!(starts(&app, ti).len(), 4);
    // No highlight: said, nothing changed.
    app.nav.clip_view.piano_roll.clear_all_highlights();
    press_shift(&mut app, 'D');
    assert!(status(&app).contains("highlight notes to duplicate"), "{}", status(&app));
}

#[test]
fn t_chops_at_the_grid_or_the_cursor_and_e_holds_each_to_the_next() {
    let (mut app, ti) = roll(vec![n(60, 0, 960), n(64, 1920, 480)]);
    highlight(&mut app, 0, 3);
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(starts(&app, ti), vec![0, 240, 480, 720, 1920]);
    press_shift(&mut app, 'E');
    let lens: Vec<i64> = notes(&app, ti).iter().map(|&(_, _, l)| l).collect();
    assert_eq!(lens, vec![240, 240, 240, 240, 480], "legato stretched past the highlight or missed one");
    // Nothing highlighted: the note under the cursor, cut at the cursor.
    app.nav.clip_view.piano_roll.clear_all_highlights();
    let pr = &mut app.nav.clip_view.piano_roll;
    pr.cursor_note = 64;
    pr.column = 9;
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(starts(&app, ti), vec![0, 240, 480, 720, 1920, 2160]);
}

#[test]
fn f_fits_to_the_song_key_and_says_why_not_without_one() {
    let (mut app, ti) = roll(vec![n(61, 0, 240), n(63, 240, 240), n(66, 480, 240)]);
    press_shift(&mut app, 'F');
    assert!(status(&app).contains("no key or chords"), "{}", status(&app));
    assert_eq!(notes(&app, ti)[0].0, 61);
    // D dorian.
    let dorian = phosphor_core::chord_vocab::KEY_SCALES.iter().position(|(w, _)| *w == "dorian").unwrap();
    app.nav.chords = app.nav.chords.clone().keyed(Some(phosphor_app::chords::SongKey { tonic: 2, scale: dorian }));
    app.push_chord_map();
    press_shift(&mut app, 'F');
    let pitches: Vec<u8> = notes(&app, ti).iter().map(|&(p, ..)| p).collect();
    assert_eq!(pitches, vec![60, 62, 65], "C# E♭ F# did not go to C D F");
    assert!(status(&app).contains("D dorian"), "{}", status(&app));
}

#[test]
fn braces_move_a_highlight_by_octaves_and_the_cursor_without_one() {
    let (mut app, ti) = roll(vec![n(60, 0, 240), n(64, 240, 240)]);
    highlight(&mut app, 0, 1);
    press(&mut app, KeyCode::Char('}'));
    let pitches: Vec<u8> = notes(&app, ti).iter().map(|&(p, ..)| p).collect();
    assert_eq!(pitches, vec![72, 76]);
    press(&mut app, KeyCode::Char('{'));
    press(&mut app, KeyCode::Char('{'));
    let pitches: Vec<u8> = notes(&app, ti).iter().map(|&(p, ..)| p).collect();
    assert_eq!(pitches, vec![48, 52]);
    app.nav.clip_view.piano_roll.clear_all_highlights();
    let cursor = app.nav.clip_view.piano_roll.cursor_note;
    press(&mut app, KeyCode::Char('}'));
    assert_eq!(app.nav.clip_view.piano_roll.cursor_note, cursor + 12, "the brace without a highlight no longer jumps the cursor");
}

#[test]
fn a_right_click_on_the_empty_grid_opens_the_notes_menu() {
    let (mut app, ti) = roll(vec![n(60, 0, 240)]);
    let (w, h) = (crate::test_mouse::W, crate::test_mouse::H);
    let empty = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .find(|&(x, y)| matches!(app.mouse.hits.at(x, y), Some((_, Target::RollCell { pitch, .. })) if pitch != 60))
        .expect("no empty grid cell drawn");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Right), empty, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Right), empty, KeyModifiers::NONE);
    let menu = app.nav.context_menu.as_ref().expect("the right-click opened no menu");
    assert_eq!(menu.scope, Scope::Notes);
    assert_eq!(menu.title, "whole clip");
    assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 1, "the right-click deleted a note");
    // A letter runs its item: E is legato.
    press_shift(&mut app, 'E');
    assert!(app.nav.context_menu.is_none());
}

#[test]
fn the_cards_are_whole_on_the_smallest_screen() {
    let (mut app, _) = roll(sloppy());
    frame_at(&mut app, 60, 16);
    for open in [';', '?'] {
        press(&mut app, KeyCode::Char(open));
        if open == '?' {
            // The menu's humanize… opens its card.
            let menu = app.nav.context_menu.as_ref().unwrap();
            let line = menu.lines().iter().position(|l| matches!(l, phosphor_app::state::context_menu::Line::Item { label: "humanize\u{2026}", .. })).unwrap();
            app.run_context_line(line);
        }
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("enter") && shot.contains("esc"), "the card's foot is cut:\n{shot}");
        assert!(shot.contains("apply"), "the card's last row is cut:\n{shot}");
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn a_card_s_keys_win_the_hint_bar_over_the_update_notice() {
    let (mut app, _) = roll(sloppy());
    app.nav.update_available = Some("9.9.9".into());
    frame_at(&mut app, 60, 16);
    assert!(screen(&app, 60, 16).contains("9.9.9"), "the notice is not up to begin with");
    space(&mut app, 'q');
    let shot = screen(&app, 60, 16);
    let bar = shot.lines().last().unwrap();
    assert!(bar.contains("esc") && bar.contains("keep") && !bar.contains("9.9.9"), "the notice hid the card's keys:\n{bar}");
}

#[test]
fn edit_mode_tools_act_on_the_selected_notes() {
    let (mut app, ti) = roll(sloppy());
    app.enter_edit_mode();
    app.nav.clip_view.piano_roll.edit_selected = vec![2];
    press_shift(&mut app, 'Q');
    assert_eq!(starts(&app, ti), vec![250, 470, 960], "edit mode quantized more than the selection");
    press(&mut app, KeyCode::Char('}'));
    assert_eq!(notes(&app, ti)[2].0, 76);
}

#[test]
fn played_timing_and_the_groove_survive_a_save() {
    let dir = phosphor_app::paths::ScratchDir::new("phosphor-note-tools");
    let (mut app, ti) = roll(sloppy());
    press_shift(&mut app, 'Q');
    app.nav.tracks[ti].clips[0].groove = Some(Groove { swing: 58, push_ms: 9, ..Groove::straight(480) });
    let path = dir.join("tools.phos");
    assert!(app.do_save(&path.display().to_string()));
    let mut opened = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    opened.do_load(&path.display().to_string());
    let ti = opened.nav.tracks.iter().position(|t| !t.clips.is_empty()).unwrap();
    let clip = &opened.nav.tracks[ti].clips[0];
    assert_eq!(clip.groove, Some(Groove { swing: 58, push_ms: 9, step: 480 }));
    let played: Vec<i64> = clip.notes.iter().map(phosphor_core::clip::NoteSnapshot::played_start).collect();
    assert_eq!(played, vec![250, 470, 1010], "the played timing was not saved");
}
