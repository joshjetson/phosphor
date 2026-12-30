//! Each tool with real notes: what it moves, what it leaves, and where the
//! notes it made are.

use super::*;
use phosphor_core::clip::{NoteSnapshot, Played};

const BAR: i64 = 3840;
const Q: i64 = 960;

fn n(pitch: u8, start: i64, len: i64) -> NoteSnapshot {
    NoteSnapshot::new(pitch, 100, start, len)
}

fn all(notes: &[NoteSnapshot]) -> Vec<usize> {
    (0..notes.len()).collect()
}

fn starts(notes: &[NoteSnapshot]) -> Vec<i64> {
    notes.iter().map(|n| n.start_tick).collect()
}

/// The sixteenth grid.
const SIXTEENTH: usize = 3;

#[test]
fn a_softer_quantize_after_a_full_one_works_from_the_played_take() {
    let mut notes = vec![n(60, 250, 200), n(62, 470, 200), n(64, 1010, 400)];
    let picked = all(&notes);
    let (moved, _) = quantize(&mut notes, &picked, Quantize::on(SIXTEENTH), BAR);
    assert_eq!(moved, 3);
    assert_eq!(starts(&notes), vec![240, 480, 960]);
    // At half strength from the played timing, not from the grid.
    let (_, _) = quantize(&mut notes, &picked, Quantize { strength: 50, ..Quantize::on(SIXTEENTH) }, BAR);
    assert_eq!(starts(&notes), vec![245, 475, 985]);
    // Nothing of the way: the take back, to the tick.
    quantize(&mut notes, &picked, Quantize { strength: 0, ..Quantize::on(SIXTEENTH) }, BAR);
    assert_eq!(starts(&notes), vec![250, 470, 1010]);
    assert!(notes.iter().all(|n| n.played == Played::NONE), "the played timing is the note's own again");
}

#[test]
fn a_moved_note_carries_its_played_timing_with_it() {
    let mut notes = vec![n(60, 250, 200)];
    quantize(&mut notes, &[0], Quantize::on(SIXTEENTH), BAR);
    // A hand moves it a beat on, as the roll's l does.
    notes[0].start_tick += Q;
    quantize(&mut notes, &[0], Quantize { strength: 0, ..Quantize::on(SIXTEENTH) }, BAR);
    assert_eq!(notes[0].start_tick, Q + 250, "the played feel went with the note");
}

#[test]
fn swing_quantizes_onto_the_pushed_lines_and_triplets_ignore_it() {
    let mut notes = vec![n(42, 0, 100), n(42, 250, 100), n(42, 470, 100), n(42, 700, 100)];
    let picked = all(&notes);
    quantize(&mut notes, &picked, Quantize { swing: 62, ..Quantize::on(SIXTEENTH) }, BAR);
    assert_eq!(starts(&notes), vec![0, 297, 480, 777]);
    let mut trip = vec![n(42, 330, 100)];
    quantize(&mut trip, &[0], Quantize { swing: 75, ..Quantize::on(7) }, BAR);
    assert_eq!(trip[0].start_tick, 320, "swing means nothing on 1/16T");
}

#[test]
fn ends_snap_only_when_asked_and_never_to_nothing() {
    let mut notes = vec![n(60, 10, 450)];
    quantize(&mut notes, &[0], Quantize::on(SIXTEENTH), BAR);
    assert_eq!((notes[0].start_tick, notes[0].duration_ticks), (0, 450), "the played length kept");
    quantize(&mut notes, &[0], Quantize { ends: true, ..Quantize::on(SIXTEENTH) }, BAR);
    assert_eq!((notes[0].start_tick, notes[0].duration_ticks), (0, 480));
    let mut short = vec![n(60, 230, 20)];
    quantize(&mut short, &[0], Quantize { ends: true, ..Quantize::on(SIXTEENTH) }, BAR);
    assert!(short[0].duration_ticks >= 20, "a short note snapped to nothing");
}

#[test]
fn two_hits_pulled_together_are_one_and_the_target_follows() {
    let mut notes = vec![n(36, 0, 100), n(42, 922, 77), n(42, 998, 77)];
    notes[2].velocity = 110;
    let (_, after) = quantize(&mut notes, &[1, 2], Quantize::on(1), BAR);
    assert_eq!(notes.len(), 2);
    assert_eq!(after, vec![1]);
    assert_eq!(notes[1].velocity, 110, "the harder hit stays");
    assert_eq!(notes[0].start_tick, 0, "a note outside the target is left alone");
}

#[test]
fn a_note_quantized_to_the_clip_end_stays_inside_it() {
    let mut notes = vec![n(60, BAR - 50, 200)];
    quantize(&mut notes, &[0], Quantize::on(1), BAR);
    assert!(notes[0].end_tick() <= BAR);
}

#[test]
fn legato_holds_each_note_to_the_next_chord() {
    let mut notes = vec![n(60, 0, 100), n(64, 0, 100), n(67, 960, 1500), n(72, 1920, 100)];
    let picked = all(&notes);
    assert_eq!(legato(&mut notes, &picked), 3);
    let lens: Vec<i64> = notes.iter().map(|n| n.duration_ticks).collect();
    assert_eq!(lens, vec![960, 960, 960, 100], "trimmed and lengthened alike; the last kept");
}

#[test]
fn chop_cuts_at_every_line_and_glue_puts_it_back() {
    let mut notes = vec![n(60, 0, 960), n(64, 100, 100)];
    let pieces = chop(&mut notes, &[0], 240);
    assert_eq!(pieces, vec![0, 1, 2, 3]);
    assert_eq!(starts(&notes), vec![0, 240, 480, 720, 100]);
    assert!(notes[..4].iter().all(|p| p.duration_ticks == 240));
    let joined = glue(&mut notes, &pieces);
    assert_eq!(joined, vec![0]);
    assert_eq!((notes[0].start_tick, notes[0].duration_ticks), (0, 960));
    assert_eq!(notes.len(), 2, "the other key is not glued in");
}

#[test]
fn chop_at_splits_one_note_and_refuses_its_edges() {
    let mut notes = vec![n(60, 0, 960)];
    assert_eq!(chop_at(&mut notes, 0, 0), None);
    assert_eq!(chop_at(&mut notes, 0, 960), None);
    assert_eq!(chop_at(&mut notes, 0, 300), Some((0, 1)));
    assert_eq!(starts(&notes), vec![0, 300]);
    assert_eq!(notes[1].end_tick(), 960);
}

#[test]
fn reverse_plays_the_span_backwards() {
    let mut notes = vec![n(60, 0, 240), n(62, 960, 480)];
    let picked = all(&notes);
    reverse(&mut notes, &picked, (0, 1920));
    assert_eq!(starts(&notes), vec![1680, 480]);
}

#[test]
fn strum_rolls_a_chord_up_with_its_ends_held() {
    let mut notes = vec![n(67, 0, 960), n(60, 10, 960), n(64, 0, 960), n(72, 1920, 100)];
    let picked = all(&notes);
    assert_eq!(strum(&mut notes, &picked, 30, true), 1, "a lone note is no chord");
    // Lowest first: C at the chord's start, E 30 later, G 60 later.
    assert_eq!(starts(&notes), vec![60, 0, 30, 1920]);
    assert_eq!(notes[0].end_tick(), 960);
    assert_eq!(notes[1].end_tick(), 970, "each end where it was");
}

#[test]
fn duplicate_lays_a_copy_after_the_span_and_keeps_what_is_there() {
    let mut notes = vec![n(60, 0, 240), n(62, 480, 240), n(60, 960, 240)];
    let copies = duplicate(&mut notes, &[0, 1], 960, BAR);
    assert_eq!(copies.len(), 2);
    assert_eq!(notes.len(), 4, "the copy on the note already there is that note");
    let mut s = starts(&notes);
    s.sort_unstable();
    assert_eq!(s, vec![0, 480, 960, 1440]);
    // A copy past the room is not made; one reaching past it is cut.
    let mut edge = vec![n(60, 0, 600), n(62, 1000, 100)];
    let made = duplicate(&mut edge, &[0, 1], 3500, BAR);
    assert_eq!(made.len(), 1);
    assert_eq!(edge[made[0]].end_tick(), BAR);
}

#[test]
fn overlaps_cut_per_key_or_to_one_line() {
    let mut notes = vec![n(60, 0, 960), n(60, 480, 480), n(64, 240, 960)];
    let picked = all(&notes);
    let (changed, _) = overlaps(&mut notes, &picked, false);
    assert_eq!(changed, 1);
    assert_eq!(notes[0].duration_ticks, 480, "the C ends where the next C starts");
    assert_eq!(notes[2].duration_ticks, 960, "the E is another key");
    let mut line = vec![n(60, 0, 960), n(67, 0, 960), n(64, 480, 960)];
    let picked = all(&line);
    let (_, kept) = overlaps(&mut line, &picked, true);
    assert_eq!(line.len(), 2, "struck together, the top note is the line");
    assert_eq!(kept.len(), 2);
    assert_eq!((line[0].note, line[0].duration_ticks), (67, 480));
}

#[test]
fn fit_to_scale_goes_to_the_nearest_note_ties_down() {
    // C major.
    let mask = phosphor_core::chord_vocab::scale_mask(0, &[0, 2, 4, 5, 7, 9, 11]);
    let mut notes = vec![n(61, 0, 10), n(63, 0, 10), n(66, 0, 10), n(60, 0, 10)];
    let picked = all(&notes);
    assert_eq!(fit_to_scale(&mut notes, &picked, |_| mask), 3);
    let pitches: Vec<u8> = notes.iter().map(|n| n.note).collect();
    assert_eq!(pitches, vec![60, 62, 65, 60]);
    // The scale where each note starts: a chord's own over the key.
    let mut two = vec![n(61, 0, 10), n(61, BAR, 10)];
    let d_major = phosphor_core::chord_vocab::scale_mask(2, &[0, 2, 4, 5, 7, 9, 11]);
    fit_to_scale(&mut two, &[0, 1], |t| if t < BAR { mask } else { d_major });
    assert_eq!((two[0].note, two[1].note), (60, 61));
}

#[test]
fn invert_mirrors_by_semitones_or_by_scale_steps() {
    let mut notes = vec![n(60, 0, 10), n(64, 10, 10), n(67, 20, 10)];
    let picked = all(&notes);
    invert(&mut notes, &picked, Pivot::Centre, 0);
    assert_eq!(notes.iter().map(|n| n.note).collect::<Vec<_>>(), vec![67, 63, 60]);
    let major = phosphor_core::chord_vocab::scale_mask(0, &[0, 2, 4, 5, 7, 9, 11]);
    let mut notes = vec![n(60, 0, 10), n(64, 10, 10), n(67, 20, 10)];
    invert(&mut notes, &picked, Pivot::Centre, major);
    assert_eq!(notes.iter().map(|n| n.note).collect::<Vec<_>>(), vec![67, 64, 60], "E stays the middle step");
    let mut about = vec![n(62, 0, 10)];
    invert(&mut about, &[0], Pivot::Note(60), 0);
    assert_eq!(about[0].note, 58);
}

#[test]
fn a_scale_step_walks_the_key_and_off_notes_join_it() {
    let major = phosphor_core::chord_vocab::scale_mask(0, &[0, 2, 4, 5, 7, 9, 11]);
    assert_eq!(scale_step(64, major, true), Some(65));
    assert_eq!(scale_step(65, major, false), Some(64));
    assert_eq!(scale_step(61, major, true), Some(62));
    assert_eq!(scale_step(61, major, false), Some(60));
    assert_eq!(scale_step(60, 0, true), Some(61), "no key: a semitone");
    assert_eq!(scale_step(127, major, true), None);
}

#[test]
fn velocity_sets_and_scales_within_range() {
    let mut notes = vec![n(60, 0, 10), n(62, 0, 10)];
    notes[1].velocity = 120;
    velocity(&mut notes, &[0, 1], None, 150);
    assert_eq!((notes[0].velocity, notes[1].velocity), (127, 127));
    velocity(&mut notes, &[0, 1], Some(40), 100);
    assert_eq!((notes[0].velocity, notes[1].velocity), (40, 40));
}

#[test]
fn humanize_is_the_same_draw_at_any_amount_and_stays_in_the_clip() {
    let grid: Vec<NoteSnapshot> = (0..16).map(|k| n(42, k * 240, 100)).collect();
    let picked = all(&grid);
    let run = |timing| {
        let mut notes = grid.clone();
        humanize(&mut notes, &picked, Humanize { timing, velocity: 8, seed: 7 }, BAR);
        notes
    };
    let (small, big, again) = (run(10), run(40), run(10));
    assert_eq!(small, again, "one seed, one take");
    for ((s, b), g) in small.iter().zip(&big).zip(&grid) {
        let (ds, db) = (s.start_tick - g.start_tick, b.start_tick - g.start_tick);
        assert!(ds.abs() <= 10 && db.abs() <= 40);
        if g.start_tick > 0 && ds != 0 {
            assert_eq!(db.signum(), ds.signum(), "a bigger amount pushes the same way");
        }
        assert!(s.start_tick >= 0 && s.end_tick() <= BAR);
    }
    assert!(small.iter().zip(&grid).any(|(s, g)| s.start_tick != g.start_tick), "nothing moved");
}

#[test]
fn select_by_narrows_a_target() {
    let mut notes = vec![n(36, 0, 10), n(42, 240, 10), n(36, 480, 10), n(42, 720, 10)];
    notes[1].velocity = 30;
    let picked = all(&notes);
    assert_eq!(select_by(&notes, &picked, SelectBy::Pitch(36)), vec![0, 2]);
    assert_eq!(select_by(&notes, &picked, SelectBy::VelocityAtLeast(64)), vec![0, 2, 3]);
    assert_eq!(select_by(&notes, &picked, SelectBy::EveryNth { n: 2, from: 1 }), vec![1, 3]);
    assert_eq!(select_by(&notes, &[2, 3], SelectBy::Pitch(42)), vec![3], "only inside the target");
}
