use super::*;
use crate::chords::{parse, Chord};
use crate::timeline::TICKS_PER_BAR;

const BAR: i64 = TICKS_PER_BAR;

fn chord(name: &str) -> Option<Chord> {
    parse(name).unwrap()
}

/// Cm7 | F7 | Bbmaj7, a bar each from bar 1.
fn three() -> ChordTrack {
    let track = set_chord(&ChordTrack::default(), 0, chord("Cm7"));
    let track = set_chord(&track, BAR, chord("F7"));
    set_chord(&track, 2 * BAR, chord("Bbmaj7"))
}

fn names(track: &ChordTrack) -> Vec<(i64, String)> {
    track.points().iter().map(|p| (p.tick, p.name())).collect()
}

#[test]
fn a_chord_is_set_replaced_and_deleted_even_on_bar_one() {
    let track = three();
    assert_eq!(names(&track), vec![(0, "Cm7".into()), (BAR, "F7".into()), (2 * BAR, "Bbmaj7".into())]);
    let track = set_chord(&track, BAR, chord("F9"));
    assert_eq!(track.points().len(), 3, "a chord typed on a chord replaces it");
    assert_eq!(track.chord_at(BAR).unwrap().name(), "F9");
    // Unlike bar 1's tempo, bar 1's chord is the player's and can go.
    let track = delete_chord(&track, 0).unwrap();
    assert_eq!(track.points()[0].tick, BAR);
    assert_eq!(delete_chord(&track, 3 * BAR).unwrap_err(), "no chord here");
}

#[test]
fn a_held_chord_moves_but_never_past_its_neighbours() {
    let map = TempoMap::default();
    let track = three();
    let moved = move_chord(&track, &map, BAR, BAR + BAR / 2).unwrap();
    assert_eq!(moved.points()[1].tick, BAR + BAR / 2);
    assert_eq!(move_chord(&track, &map, BAR, 2 * BAR).unwrap_err(), "another chord at bar 3");
    // The first chord may move, and stops at the top of the song.
    let first = move_chord(&track, &map, 0, -BAR).unwrap();
    assert_eq!(first.points()[0].tick, 0);
}

#[test]
fn a_chords_end_moves_the_next_and_the_last_gets_a_rest() {
    let map = TempoMap::default();
    let track = three();
    // F7 to two bars: Bbmaj7 starts a bar later.
    let longer = set_chord_end(&track, &map, BAR, 3 * BAR).unwrap();
    assert_eq!(names(&longer), vec![(0, "Cm7".into()), (BAR, "F7".into()), (3 * BAR, "Bbmaj7".into())]);
    // Cm7 cannot be stretched over F7's own end.
    assert_eq!(set_chord_end(&track, &map, 0, 2 * BAR).unwrap_err(), "another chord at bar 3");
    assert!(set_chord_end(&track, &map, BAR, BAR).is_err(), "a chord of no length");
    // The last chord lasts to the end of the song until it is given an end.
    assert_eq!(chord_end(&track, 2 * BAR), None);
    let ended = set_chord_end(&track, &map, 2 * BAR, 3 * BAR).unwrap();
    assert_eq!(ended.points().last().unwrap(), &ChordPoint { tick: 3 * BAR, chord: None });
    assert_eq!(chord_end(&ended, 2 * BAR), Some(3 * BAR));
}

#[test]
fn chords_copy_and_paste_by_the_cursor_or_the_brace() {
    let track = three();
    let Some(RulerClip::Chords(one)) = copy_chords(&track, BAR, None) else { panic!("nothing copied") };
    assert_eq!(one.len(), 1);
    assert!(copy_chords(&track, BAR / 2, None).is_none(), "no chord under the cursor, no brace");
    let Some(RulerClip::Chords(all)) = copy_chords(&track, BAR / 2, Some((0, 3 * BAR))) else { panic!() };
    assert_eq!(all.len(), 3);
    assert_eq!(chords_replaced(&track, &all, 2 * BAR), 1, "Bbmaj7 sits where Cm7 would land");
    let pasted = paste_chords(&track, &all, 4 * BAR);
    assert_eq!(pasted.points().len(), 6);
    assert_eq!(pasted.chord_at(5 * BAR).unwrap().name(), "F7");
}

#[test]
fn a_progression_stamps_a_bar_each_and_gives_back_what_follows() {
    let map = TempoMap::default();
    let track = three();
    let two_five_one: Vec<Chord> = ["Dm9", "G13", "Cmaj9"].iter().map(|n| chord(n).unwrap()).collect();
    // Over F7 and Bbmaj7: both replaced, and Bbmaj7 — in force after the
    // stamp — comes back where the stamp ends.
    let (stamped, end, replaced) = stamp(&track, &map, &two_five_one, BAR);
    assert_eq!(end, 4 * BAR);
    assert_eq!(replaced, 2);
    assert_eq!(
        names(&stamped),
        vec![
            (0, "Cm7".into()),
            (BAR, "Dm9".into()),
            (2 * BAR, "G13".into()),
            (3 * BAR, "Cmaj9".into()),
            (4 * BAR, "Bbmaj7".into()),
        ]
    );
    // Onto an empty song: the chords alone.
    let (fresh, _, replaced) = stamp(&ChordTrack::default(), &map, &two_five_one, 0);
    assert_eq!(replaced, 0);
    assert_eq!(fresh.points().len(), 3);
    // The bank: the device's factory progressions, named.
    let bank = stampable(&[]);
    assert!(bank.len() >= 8);
    let mut pick = StampPick::new(bank, 0).unwrap();
    assert_eq!(pick.words(), "2-5-1 in C: Dm9 G13 Cmaj9");
    // In F the key's own flats: Gm9 C13 Fmaj9; in A its sharps.
    for _ in 0..5 {
        pick.step_key(true);
    }
    assert_eq!(pick.words(), "2-5-1 in F: Gm9 C13 Fmaj9");
    pick.step_key(true);
    assert_eq!(pick.words(), "2-5-1 in F#: G#m9 C#13 F#maj9");
    pick.step_key(false);
    pick.step_key(false);
    assert_eq!(pick.words(), "2-5-1 in E: F#m9 B13 Emaj9");
}

#[test]
fn learning_names_the_chord_the_hand_played() {
    let mut learn = ChordLearn::default();
    assert!(learn.is_empty());
    for n in [60, 63, 67, 70] {
        learn.note_on(n);
    }
    assert_eq!(learn.chord().unwrap().name(), "Cm7");
    // Lifted: the chord is still there to take.
    for n in [60, 63, 67, 70] {
        learn.note_off(n);
    }
    assert_eq!(learn.chord().unwrap().name(), "Cm7");
    // The next key down starts a new chord.
    learn.note_on(65);
    learn.note_on(69);
    learn.note_on(72);
    assert_eq!(learn.chord().unwrap().name(), "F");
}

#[test]
fn a_slab_of_chords_lifts_clears_and_lays() {
    let track = three();
    // Bars 2–3: F7 and Bbmaj7, and nothing in force before.
    let lifted = track.lift(BAR, 3 * BAR);
    assert_eq!(lifted.iter().map(|p| (p.tick, p.name())).collect::<Vec<_>>(), vec![(0, "F7".into()), (BAR, "Bbmaj7".into())]);
    // From halfway through bar 1: Cm7 leads the slab.
    let lifted = track.lift(BAR / 2, 2 * BAR);
    assert_eq!(lifted[0], ChordPoint { tick: 0, chord: chord("Cm7") });
    // Cleared: a rest over the span, Bbmaj7 still from bar 3 on.
    let mut cleared = track.clone();
    cleared.clear(BAR, 2 * BAR + BAR / 2);
    assert_eq!(
        names(&cleared),
        vec![(0, "Cm7".into()), (BAR, "N.C.".into()), (2 * BAR + BAR / 2, "Bbmaj7".into())]
    );
    let mut laid = cleared.clone();
    laid.lay(&track.lift(0, BAR), BAR);
    assert_eq!(laid.chord_at(BAR).unwrap().name(), "Cm7");
}
