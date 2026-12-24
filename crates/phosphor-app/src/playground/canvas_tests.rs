//! The canvas's rules, without a screen: the first move pins every circle
//! where the grid drew it, a circle put down on another lands on the
//! nearest free place, a new one lands beside the one the cursor was on,
//! the cursor walks to the nearest circle, and the places go into the song
//! and come back — a song that never moved one writing none.

use super::canvas::{Grid, Place, Way, PITCH};
use super::tests::read_slot;
use super::*;

/// A grid of three across from the canvas's corner, as the screen lays
/// one.
const GRID: Grid = Grid { cols: 3, from: Place { x: 2, y: 1 } };

fn circles(count: usize) -> PlaygroundState {
    let mut pg = PlaygroundState::default();
    for _ in 0..count {
        read_slot(&mut pg);
    }
    pg
}

fn places(pg: &PlaygroundState) -> Vec<Place> {
    (0..pg.slots.len()).map(|i| pg.place(i, GRID, 0)).collect()
}

#[test]
fn the_first_move_pins_every_circle_where_the_grid_drew_it() {
    let mut pg = circles(4);
    assert!(!pg.pinned());
    let grid = places(&pg);
    assert_eq!(grid[1], Place::new(2 + PITCH.x, 1));
    assert_eq!(grid[3], Place::new(2, 1 + PITCH.y), "the fourth starts the second row");
    let to = Place::new(40, 20);
    assert!(pg.move_circle(1, to, GRID));
    assert!(pg.pinned());
    let now = places(&pg);
    assert_eq!(now[1], to);
    for i in [0, 2, 3] {
        assert_eq!(now[i], grid[i], "circle {i} moved with the first");
    }
    assert!(!pg.move_circle(1, to, GRID), "a move to where it is moved it");
    assert!(!pg.move_circle(9, to, GRID), "a circle that is not there moved");
}

#[test]
fn a_circle_put_down_on_another_lands_on_the_nearest_free_place() {
    let mut pg = circles(3);
    pg.move_circle(0, Place::new(20, 8), GRID);
    pg.move_circle(1, Place::new(40, 8), GRID);
    // Dropped two units right of circle 0, on it: the free place nearest
    // is beside it with a unit to spare for the wires, the same every time.
    pg.move_circle(2, Place::new(22, 8), GRID);
    let landing = pg.landing(2).unwrap();
    assert_eq!(pg.land(2), Some(landing), "it landed elsewhere than it showed");
    assert_eq!(landing, Place::new(29, 8), "not the nearest free place");
    // Landed clear of every other circle, a unit to spare across.
    let all = places(&pg);
    for (i, p) in all.iter().enumerate().take(2) {
        let clear = p.x.abs_diff(landing.x) > PITCH.x || p.y.abs_diff(landing.y) >= PITCH.y;
        assert!(clear, "it is on or against circle {i}");
    }
    // Right against another, it moves the unit off; where nothing is in
    // the way, it stays where it was put.
    pg.move_circle(2, Place::new(20 + PITCH.x, 8), GRID);
    assert_eq!(pg.land(2), Some(Place::new(20 + PITCH.x + 1, 8)));
    pg.move_circle(2, Place::new(60, 30), GRID);
    assert_eq!(pg.land(2), Some(Place::new(60, 30)));
}

#[test]
fn a_new_circle_lands_beside_the_one_the_cursor_was_on() {
    let mut pg = circles(3);
    // In the grid, the cell after the last.
    assert_eq!(pg.spare(GRID, 0), GRID.place(3));
    pg.move_circle(0, Place::new(0, 20), GRID);
    // Right of circle 0, along its row.
    assert_eq!(pg.spare(GRID, 0), Place::new(PITCH.x, 20));
    // Taken: the next along.
    pg.move_circle(2, Place::new(PITCH.x, 20), GRID);
    assert_eq!(pg.spare(GRID, 0), Place::new(2 * PITCH.x, 20));
    // A circle made lands beside the last one, every circle keeping a
    // place of its own.
    let index = pg.add_track_slot(5, 0, "bass".into());
    assert!(pg.slots.iter().all(|s| s.at.is_some()), "a circle made on a canvas has no place");
    let spot = Place::new(70, 30);
    pg.place_new(index, spot);
    assert_eq!(pg.place(index, GRID, 0), spot);
    // A paste is the same: a place of its own, never its original's.
    let copy = pg.copy(0).unwrap();
    let pasted = pg.paste(&copy, 1);
    assert_ne!(pg.slots[pasted].at, pg.slots[0].at, "the paste sat on its original");
}

#[test]
fn the_cursor_walks_to_the_nearest_circle_that_way() {
    let mut pg = circles(4);
    for (i, (x, y)) in [(0, 0), (30, 1), (10, 12), (40, 20)].into_iter().enumerate() {
        pg.move_circle(i, Place::new(x, y), GRID);
    }
    // The add circle is among them, beside circle 0: right of 0 it comes
    // first; past it, 1 a little off the row, not 2 below on the slant.
    assert_eq!(pg.spare(GRID, 0), Place::new(PITCH.x, 0));
    assert_eq!(pg.nearest(0, Way::Right, GRID, 0), Some(4));
    assert_eq!(pg.nearest(4, Way::Right, GRID, 0), Some(1));
    assert_eq!(pg.nearest(0, Way::Down, GRID, 0), Some(2));
    assert_eq!(pg.nearest(1, Way::Left, GRID, 0), Some(4));
    assert_eq!(pg.nearest(0, Way::Left, GRID, 0), None, "nothing left of the first");
    assert_eq!(pg.nearest(0, Way::Up, GRID, 0), None);
    // Up from 3: 1 in the cone, not 2 nearer but on the slant.
    assert_eq!(pg.nearest(3, Way::Up, GRID, 0), Some(1));
    // Down from 2, nothing in the cone: the nearest below at all.
    assert_eq!(pg.nearest(2, Way::Down, GRID, 0), Some(3));
    assert_eq!(pg.nearest(2, Way::Right, GRID, 0), Some(3), "3 is more across than down");
    assert_eq!(pg.nearest(3, Way::Right, GRID, 0), None);
}

#[test]
fn the_places_go_into_the_song_and_come_back() {
    let mut pg = circles(3);
    let saved = pg.to_session(|_| None);
    assert!(saved.is_none() || saved.unwrap().slots.iter().all(|s| s.at.is_none()), "a grid wrote places");
    pg.set_quantum(phosphor_core::mixer::playground::Quantum::Beat, &mut Commands::new());
    let saved = pg.to_session(|_| None).unwrap();
    assert!(saved.slots.iter().all(|s| s.at.is_none()), "circles never moved wrote places");
    let text = serde_json::to_string(&saved).unwrap();
    assert!(!text.contains("\"at\""), "{text}");

    pg.move_circle(2, Place::new(33, 17), GRID);
    let saved = pg.to_session(|_| None).unwrap();
    let mut back = PlaygroundState::default();
    back.restore(Some(&saved), (std::path::Path::new("/songs"), &[]), 120.0, &mut Commands::new());
    assert_eq!(places(&back), places(&pg));
    assert!(back.pinned());

    // A file with places for some circles only — written by hand — gives
    // the rest a free place each.
    let mut partial = saved.clone();
    partial.slots[0].at = None;
    let mut back = PlaygroundState::default();
    back.restore(Some(&partial), (std::path::Path::new("/songs"), &[]), 120.0, &mut Commands::new());
    assert!(back.slots.iter().all(|s| s.at.is_some()));
    assert_ne!(back.slots[0].at, back.slots[1].at);
}

#[test]
fn a_move_is_a_change_an_undo_step_sees() {
    let mut pg = circles(2);
    let before = pg.circles();
    pg.move_circle(0, Place::new(30, 9), GRID);
    assert!(!before.same_as(&pg.circles()), "a move left the circles the same");
    let mut out = Commands::new();
    let song_tracks = super::tests::tracks();
    let tempo = super::tests::map(120.0);
    pg.put_circles(&before, Song { tracks: &song_tracks, tempo: &tempo }, &mut out);
    assert!(!pg.pinned(), "undoing the first move kept the places");
}
