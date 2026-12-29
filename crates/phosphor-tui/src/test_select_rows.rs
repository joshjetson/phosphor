//! j/k with a track selected: the track above or below, selected on the
//! same cell — never a key that does nothing.

use crossterm::event::KeyCode;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::{Clip, InstrumentType, Pane, TrackElement};
use crate::test_support::press;

const BAR: i64 = 3840;

/// Two synths: the first with a clip in bar 2, the second with clips in
/// bars 1 and 2. The first selected, in the tracks pane.
fn two_synths() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    app.create_instrument_track(InstrumentType::Synth);
    let clip = |bar: i64| Clip::of_notes(bar * BAR, BAR, vec![NoteSnapshot::new(60, 100, 0, 960)]);
    app.nav.tracks[0].clips = vec![clip(1)];
    app.nav.tracks[1].clips = vec![clip(0), clip(1)];
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, false);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.track_selected);
    app
}

#[test]
fn j_and_k_move_a_selected_track_down_its_column() {
    let mut app = two_synths();
    app.nav.track_element = TrackElement::Volume;
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.nav.track_cursor, 1, "j did nothing on a selected track");
    assert!(app.nav.track_selected, "j left the selection");
    assert_eq!(app.nav.track_element, TrackElement::Volume, "j left the fader column");
    press(&mut app, KeyCode::Char('k'));
    assert_eq!((app.nav.track_cursor, app.nav.track_element), (0, TrackElement::Volume));
    // At the top it stays.
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(app.nav.track_cursor, 0);
}

/// On a clip, j lands on the clip of the next track at the same time, and
/// the roll shows it.
#[test]
fn j_on_a_clip_lands_on_the_clip_at_the_same_time() {
    let mut app = two_synths();
    press(&mut app, KeyCode::Char('l'));
    while !matches!(app.nav.track_element, TrackElement::Clip(_)) {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Char('j'));
    assert_eq!((app.nav.track_cursor, app.nav.track_element), (1, TrackElement::Clip(1)));
    assert_eq!(app.nav.clip_view_target, Some((1, 1)), "the roll shows another clip");
}

/// A row without the cell — a return has no solo — lands on the nearest
/// one it has.
#[test]
fn a_row_without_the_cell_takes_the_nearest_it_has() {
    let mut app = two_synths();
    app.nav.track_cursor = 1;
    app.nav.track_element = TrackElement::Solo;
    press(&mut app, KeyCode::Char('j'));
    let track = &app.nav.tracks[app.nav.track_cursor];
    assert!(track.is_bus(), "the row under the last synth is not a return");
    assert_eq!(app.nav.track_element, TrackElement::Mute);
    assert!(track.has_cell(app.nav.track_element));
}
