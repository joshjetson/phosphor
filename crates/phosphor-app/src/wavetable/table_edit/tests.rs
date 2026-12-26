//! Editing a table on the panel: where `e` opens, what each key makes of
//! the frames, the first edit making the table the oscillator's own, and
//! the undo steps.

use phosphor_dsp::wavetable::panel::{osc, osc_param};

use super::*;
use crate::wavetable::testing::nav_on;

fn steps(nav: &NavState) -> usize {
    nav.undo_stack.done().len()
}

fn frames(nav: &NavState) -> Frames {
    nav.table_frames(0).unwrap()
}

/// `e` opens on the frame the position knob plays; the first edit makes
/// the factory table the oscillator's own under its name, one undo step.
#[test]
fn e_opens_on_the_heard_frame_and_the_first_edit_owns_the_table() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    let before = frames(&nav);
    nav.open_table_edit();
    let edit = nav.table_edit().unwrap();
    assert_eq!(edit.frame, (0.75f32 * (before.count() - 1) as f32).round() as usize, "not the frame the knob plays");
    assert!(nav.user_table_reading(0).is_none());
    nav.hold_table_frame();
    nav.raise_table_column(4);
    assert_eq!(nav.user_table_reading(0).map(|r| r.0), Some(format!("USER:{}", before.name)));
    assert_eq!(steps(&nav), 1);
    // A ride of the same frame is one step.
    nav.walk_table_column(1);
    nav.walk_table_column(1);
    nav.raise_table_column(-2);
    assert_eq!(steps(&nav), 1, "a ride took more than one step");
    assert_eq!(nav.table_edit().unwrap().column, 2);
    // Let go and held again, it is a ride of its own.
    nav.hold_table_frame();
    nav.hold_table_frame();
    nav.raise_table_column(3);
    assert_eq!(steps(&nav), 2, "a second ride folded into the first");
}

/// Walking a held frame carries the level along: the columns walked over
/// come out at the level carried.
#[test]
fn walking_carries_the_level() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    nav.hold_table_frame();
    nav.toggle_table_snap();
    for _ in 0..40 {
        nav.raise_table_column(1);
    }
    let edit = nav.table_edit().unwrap();
    let carried = frames(&nav).column_level(edit.frame, 0, edit.columns());
    for _ in 0..3 {
        nav.walk_table_column(1);
    }
    let after = frames(&nav);
    for c in 1..=3 {
        assert_eq!(after.column_level(edit.frame, c, edit.columns()), carried, "column {c} was not given the level");
    }
    assert_eq!(carried, 1.0, "forty raises of a sixteenth stop at the top");
}

/// The build brings a table to one level and takes its DC out, but the
/// editor works on the points as drawn: a long run of edits to one column
/// leaves every other point exactly where it was.
#[test]
fn edits_never_drift() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    nav.hold_table_frame();
    nav.raise_table_column(1);
    let first = frames(&nav);
    for _ in 0..30 {
        nav.raise_table_column(1);
        nav.raise_table_column(-1);
    }
    nav.raise_table_column(20);
    let after = frames(&nav);
    let edit = nav.table_edit().unwrap();
    let width = FRAME / edit.columns();
    for (i, (a, b)) in first.points.iter().zip(&after.points).enumerate() {
        let in_column = i / FRAME == edit.frame && (i % FRAME) / width == edit.column;
        if !in_column {
            assert_eq!(a, b, "point {i} moved");
        }
    }
}

/// `a` adds a copy after and moves onto it; `d` asks and deletes, the last
/// frame staying; `y`/`p` copy one frame over another; J/K move a frame.
#[test]
fn frames_are_added_deleted_copied_and_moved() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    let count = frames(&nav).count();
    let start = nav.table_edit().unwrap().frame;
    nav.add_table_frame();
    assert_eq!(frames(&nav).count(), count + 1);
    assert_eq!(nav.table_edit().unwrap().frame, start + 1);
    let f = frames(&nav);
    assert_eq!(f.frame(start), f.frame(start + 1), "the new frame is not a copy");
    nav.ask_delete_table_frame();
    assert!(nav.asking_to_delete_frame());
    nav.answer_delete_table_frame(false);
    assert_eq!(frames(&nav).count(), count + 1, "a no deleted");
    nav.ask_delete_table_frame();
    nav.answer_delete_table_frame(true);
    assert_eq!(frames(&nav).count(), count);
    nav.move_table_frame(-100);
    nav.copy_table_frame();
    nav.move_table_frame(1);
    nav.paste_table_frame();
    let f = frames(&nav);
    assert!(f.frame(0).iter().zip(f.frame(1)).all(|(a, b)| (a - b).abs() < 1e-4), "paste did not copy the frame");
    let second = f.frame(2).to_vec();
    nav.shift_table_frame(true);
    assert_eq!(nav.table_edit().unwrap().frame, 2);
    let moved = frames(&nav);
    assert!(moved.frame(1).iter().zip(&second).all(|(a, b)| (a - b).abs() < 1e-4), "J did not move the frame later");
}

/// `n` leaves the frame with no DC at full level (before the whole table
/// is brought to one level); `f` fills copies with an even crossfade.
#[test]
fn normalise_and_fill() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    nav.hold_table_frame();
    nav.raise_table_column(8);
    nav.hold_table_frame();
    nav.normalise_table_frame();
    let edit = nav.table_edit().unwrap();
    let f = frames(&nav);
    let mean = f.frame(edit.frame).iter().sum::<f32>() / FRAME as f32;
    assert!(mean.abs() < 1e-3, "DC left: {mean}");
    // Fill: a frame, two copies, the last copy changed, f on the first.
    nav.move_table_frame(-100);
    nav.add_table_frame();
    nav.add_table_frame();
    nav.add_table_frame();
    nav.paste_table_frame();
    nav.copy_table_frame();
    let before = frames(&nav);
    nav.move_table_frame(-3);
    assert!(nav.fill_table_frames().say.is_some());
    let filled = frames(&nav);
    // The copies between frame 0 and the next that differs now step evenly.
    let at = |f: &Frames, i: usize| f.frame(i)[100];
    let next = (1..before.count()).find(|&j| before.frame(j) != before.frame(0)).unwrap();
    if next > 1 {
        let step = (at(&filled, next) - at(&filled, 0)) / next as f32;
        for j in 1..next {
            assert!((at(&filled, j) - (at(&filled, 0) + step * j as f32)).abs() < 0.05, "frame {j} off the line");
        }
    }
}

/// The editor builds only the frames it changes, yet its table is the very
/// one its file builds from scratch: the same id and the same points, so a
/// song saved and opened again plays what was heard.
#[test]
fn an_edited_table_is_the_one_its_file_builds() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    nav.add_table_frame();
    nav.hold_table_frame();
    nav.raise_table_column(5);
    nav.walk_table_column(3);
    nav.hold_table_frame();
    nav.shift_table_frame(false);
    nav.normalise_table_frame();
    let mine = nav.tracks[nav.track_cursor].user_tables[0].clone().unwrap();
    let rebuilt = UserTable::from_bytes(&mine.name, mine.bytes().unwrap().clone(), mine.place).unwrap();
    assert_eq!(rebuilt.id, mine.id, "the file builds another table");
    let (a, b) = (rebuilt.table().unwrap(), mine.table().unwrap());
    assert_eq!(a.cycles(), b.cycles());
    assert_eq!(a.frames(), b.frames());
}

/// How long an edit of a full table takes: the cost every key pays.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_an_edit_of_256_frames() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    nav.open_table_edit();
    for _ in 0..8 {
        nav.add_table_frame();
    }
    let points: Vec<f32> = frames(&nav).frame(0).repeat(256);
    let table = crate::wavetable::user::tests::table_of("big", &points, nav.table_place(0));
    nav.put_user_table(0, table);
    nav.hold_table_frame();
    // The first edit works the cache out; the ones after pay only their
    // own frame.
    let started = std::time::Instant::now();
    nav.raise_table_column(1);
    println!("the first edit of 256 frames took {:?}", started.elapsed());
    let started = std::time::Instant::now();
    for _ in 0..10 {
        nav.raise_table_column(1);
    }
    println!("each edit after took {:?}", started.elapsed() / 10);
}
