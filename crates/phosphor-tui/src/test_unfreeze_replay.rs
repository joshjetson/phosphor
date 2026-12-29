//! "unfreeze it to edit? y" when the frozen track is not the cursor's:
//! the track asked about is unfrozen, the cursor stays where the player
//! has it, and the edit the key asked for lands where it would have —
//! a paste of two tracks' clips, a carry of a held clip onto the frozen
//! row.

use std::path::PathBuf;
use std::sync::Arc;

use crossterm::event::KeyCode;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::*;
use crate::test_support::{press, press_shift};

/// Four synths with one clip each in bar 1, track 2 frozen, the cursor on
/// track 0's clip, selected.
fn four_synths() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
    for _ in 0..4 {
        app.create_instrument_track(InstrumentType::Synth);
    }
    for track in &mut app.nav.tracks[..4] {
        let mut clip = Clip::of_notes(0, 3840, vec![NoteSnapshot::new(60, 100, 0, 960)]);
        clip.number = 1;
        track.clips.push(clip);
    }
    let map = Arc::clone(&app.nav.tempo);
    app.nav.tracks[2].frozen = Some(phosphor_app::freeze::Frozen::new(PathBuf::from("f.wav"), None, map, None));
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, true);
    app.nav.track_element = TrackElement::Clip(0);
    app
}

fn counts(app: &App) -> Vec<usize> {
    app.nav.tracks[..4].iter().map(|t| t.clips.len()).collect()
}

#[test]
fn a_paste_that_reaches_a_frozen_track_lands_where_it_was_asked_for() {
    let mut app = four_synths();
    // Tracks 0 and 1's clips, yanked.
    press_shift(&mut app, 'J');
    press(&mut app, KeyCode::Char('y'));
    // Pasted from track 1: it reaches track 2, which asks.
    press(&mut app, KeyCode::Esc);
    app.nav.track_cursor = 1;
    app.nav.track_selected = true;
    app.nav.track_element = TrackElement::Clip(0);
    press(&mut app, KeyCode::Char('p'));
    assert!(app.nav.confirm_modal.open, "the paste onto a frozen track did not ask");
    assert_eq!(app.nav.track_cursor, 1, "asking moved the cursor");
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.tracks[2].frozen.is_none(), "the track asked about was not unfrozen");
    assert_eq!(counts(&app), vec![1, 2, 2, 1], "the paste landed on the wrong tracks");
}

/// Space+D over clips selected on two tracks, one frozen: the question is
/// about the frozen one, a yes unfreezes it and leaves the cursor on the
/// player's track; a Space chord is not played again, so nothing is
/// deleted unasked.
#[test]
fn deleting_a_selection_that_reaches_a_frozen_track_keeps_the_cursor() {
    let mut app = four_synths();
    app.nav.track_cursor = 1;
    app.nav.track_element = TrackElement::Clip(0);
    // Widened up over the frozen track, so the cursor ends past it.
    app.nav.track_cursor = 3;
    press_shift(&mut app, 'K');
    press_shift(&mut app, 'K');
    let at = app.nav.track_cursor;
    assert_ne!(at, 2);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('d'));
    assert!(app.nav.confirm_modal.open, "deleting onto a frozen track did not ask");
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.tracks[2].frozen.is_none(), "the track asked about was not unfrozen");
    assert_eq!(app.nav.track_cursor, at, "the yes moved the cursor");
    assert_eq!(counts(&app), vec![1, 1, 1, 1], "a Space chord was played again and deleted unasked");
}

/// On a frozen track F is the way back, and the hint bar says so.
#[test]
fn the_hint_bar_offers_unfreeze_on_a_frozen_track() {
    let mut app = four_synths();
    app.nav.track_cursor = 2;
    let text = crate::test_support::screen(&app, 200, 40);
    assert!(text.contains("unfreeze"), "the bar offers freeze on a frozen track:\n{text}");
    app.nav.track_selected = false;
    let text = crate::test_support::screen(&app, 200, 40);
    assert!(text.contains("unfreeze"), "the row's bar offers freeze on a frozen track:\n{text}");
}

#[test]
fn carrying_a_held_clip_onto_a_frozen_row_carries_it_there_after_the_yes() {
    let mut app = four_synths();
    // In bar 2, so it lands beside the frozen track's own clip.
    app.nav.tracks[1].clips[0].start_tick = 3840;
    app.nav.track_cursor = 1;
    app.nav.track_element = TrackElement::Clip(0);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.element_locked, "the clip was not held");
    // Down a row, onto the frozen track: it asks.
    press_shift(&mut app, 'J');
    assert!(app.nav.confirm_modal.open, "carrying onto a frozen track did not ask");
    assert_eq!(app.nav.track_cursor, 1, "asking moved the cursor");
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.tracks[2].frozen.is_none());
    assert_eq!(counts(&app), vec![1, 0, 2, 1], "the carry did not take the clip onto the unfrozen track");
}
