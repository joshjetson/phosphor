use super::*;
use crate::chord_vocab::by_suffix;

const SR: f64 = 48_000.0;
const BLOCK: u32 = 512;

fn on(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x90, data1: note, data2: 100 }
}
fn off(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x80, data1: note, data2: 0 }
}

fn device() -> Chordulator {
    let mut d = Chordulator::new();
    d.init(SR, BLOCK as usize);
    d
}

/// One block through the device: what came out, as (status, pitch, offset).
fn run(d: &mut Chordulator, input: &[MidiEvent]) -> Vec<(u8, u8, u32)> {
    let mut out = Vec::with_capacity(64);
    d.process(input, &mut out, &MidiFxContext::bare(SR as f32, BLOCK));
    out.iter().map(|e| (e.status & 0xF0, e.data1, e.sample_offset)).collect()
}

/// Just the pitches the right hand sounded in a block.
fn ons(d: &mut Chordulator, input: &[MidiEvent]) -> Vec<u8> {
    run(d, input).into_iter().filter(|&(s, p, _)| s == 0x90 && p >= 60).map(|(_, p, _)| p).collect()
}

fn named(notes: &[u8]) -> (u8, u8, Option<&'static str>) {
    let mut d = device();
    let input: Vec<MidiEvent> = notes.iter().map(|&n| on(0, n)).collect();
    run(&mut d, &input);
    let h = d.heard().expect("no chord heard");
    (h.root, h.bass, h.quality.map(|q| QUALITIES[q].suffix))
}

#[test]
fn the_vocabulary_indices_the_device_leans_on_are_where_it_thinks() {
    assert_eq!(by_suffix(""), Some(MAJOR));
    assert_eq!(by_suffix("m"), Some(MINOR));
}

#[test]
fn triads_and_sevenths_are_named_in_any_inversion() {
    assert_eq!(named(&[48, 52, 55]), (0, 0, Some("")), "C");
    assert_eq!(named(&[45, 48, 52]), (9, 9, Some("m")), "Am");
    assert_eq!(named(&[45, 48, 52, 55]), (9, 9, Some("m7")), "Am7");
    assert_eq!(named(&[43, 47, 50, 53]), (7, 7, Some("7")), "G7");
    assert_eq!(named(&[40, 43, 48]), (0, 4, Some("")), "C/E: first inversion, E the bass");
    assert_eq!(named(&[40, 43, 46, 48]), (0, 4, Some("7")), "C7/E");
    assert_eq!(named(&[36, 40, 45]), (9, 0, Some("m")), "Am/C: a sixth chord never drops its fifth");
    // A seventh with its fifth dropped, as hands play it.
    assert_eq!(named(&[48, 52, 58]), (0, 0, Some("7")), "C7 no 5");
}

#[test]
fn one_key_is_its_major_triad_and_two_keys_their_triad() {
    let mut d = device();
    run(&mut d, &[on(0, 50)]);
    let h = d.heard().unwrap();
    assert_eq!((h.root, h.quality), (2, Some(MAJOR)), "one key: D major");
    assert_eq!(h.tones, 1 << 2 | 1 << 6 | 1 << 9);
    assert_eq!(named(&[48, 51]), (0, 0, Some("m")), "a minor third: Cm");
    assert_eq!(named(&[48, 52]), (0, 0, Some("")), "a major third: C");
    assert_eq!(named(&[48, 57]), (9, 0, Some("m")), "a major sixth is a minor third turned over: Am/C");
    assert_eq!(named(&[48, 56]), (8, 0, Some("")), "a minor sixth: Ab/C");
    assert_eq!(named(&[48, 55]), (0, 0, Some("5")), "a fifth: the power chord");
    assert_eq!(named(&[48, 53]), (5, 0, Some("5")), "a fourth: the power chord turned over");
}

#[test]
fn a_shape_with_no_name_is_its_own_notes() {
    let mut d = device();
    run(&mut d, &[on(0, 48), on(0, 49), on(0, 50)]);
    let h = d.heard().unwrap();
    assert_eq!(h.quality, None);
    assert_eq!(h.tones, 0b111);
    assert_eq!(h.scale, h.tones, "no scale implied: fit to its own notes");
    // A minor second is no third: nameless too.
    let mut d = device();
    run(&mut d, &[on(0, 48), on(0, 49)]);
    assert_eq!(d.heard().unwrap().quality, None);
}

#[test]
fn nothing_held_yet_the_right_hand_plays_as_it_came() {
    let mut d = device();
    assert_eq!(ons(&mut d, &[on(0, 61), on(0, 66)]), vec![61, 66]);
    assert_eq!(d.left_hand(), 0, "no chord to name");
}

#[test]
fn fit_scale_keeps_scale_tones_and_moves_the_rest() {
    let mut d = device();
    // Am7 implies A dorian: A B C D E F# G.
    run(&mut d, &[on(0, 45), on(0, 48), on(0, 52), on(0, 55)]);
    // D and F# stay; F goes down to E (tie F#/E? F is one from both: down);
    // C# goes down to C.
    assert_eq!(ons(&mut d, &[on(10, 62), on(10, 66), on(10, 65), on(10, 61)]), vec![62, 66, 64, 60]);
}

#[test]
fn fit_chords_moves_every_note_to_the_nearest_chord_tone() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55)]);
    // Under C: D is a tie between C and E and goes down; F goes to E; A to G.
    assert_eq!(ons(&mut d, &[on(10, 62), on(10, 65), on(10, 69)]), vec![60, 64, 67]);
}

/// A note moved onto the chord keeps its pressure: the key's pressure
/// goes to the pitch the key is sounding.
#[test]
fn a_fitted_note_takes_its_keys_pressure_with_it() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55)]);
    assert_eq!(ons(&mut d, &[on(0, 65)]), vec![64], "F under C did not fit to E");
    let press = MidiEvent { sample_offset: 5, status: 0xA0, data1: 65, data2: 90 };
    assert_eq!(run(&mut d, &[press]), vec![(0xA0, 64, 5)], "the pressure stayed on the key, not the note");
}

#[test]
fn a_held_note_keeps_its_pitch_and_closes_it_across_a_chord_change() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55)]);
    // E under C stays E…
    assert_eq!(ons(&mut d, &[on(0, 64)]), vec![64]);
    // …blocks later the left hand moves to F…
    for _ in 0..10 {
        run(&mut d, &[]);
    }
    let changed = run(&mut d, &[off(0, 48), off(0, 52), off(0, 55), on(5, 53), on(5, 57), on(5, 60)]);
    assert!(changed.iter().all(|&(_, p, _)| p != 64), "a held note was re-struck: {changed:?}");
    // …and its off closes E, not the F the same key would open now.
    assert_eq!(run(&mut d, &[off(0, 64)]), vec![(0x80, 64, 0)]);
    // Struck again under F, it is F.
    assert_eq!(ons(&mut d, &[on(0, 64)]), vec![65]);
}

#[test]
fn two_keys_on_one_pitch_sound_it_once_and_close_it_once() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55)]);
    // D and C both land on C.
    assert_eq!(run(&mut d, &[on(0, 62), on(1, 60)]), vec![(0x90, 60, 0)]);
    assert_eq!(run(&mut d, &[off(0, 62)]), vec![], "C still held by its own key");
    assert_eq!(run(&mut d, &[off(0, 60)]), vec![(0x80, 60, 0)]);
}

#[test]
fn the_left_hand_sounds_or_only_names() {
    let mut d = device();
    assert_eq!(run(&mut d, &[on(0, 48), off(9, 48)]), vec![(0x90, 48, 0), (0x80, 48, 9)]);
    let mut d = device();
    d.set_parameter(P_LEFT, 1.0);
    assert_eq!(run(&mut d, &[on(0, 48)]), vec![], "silent: the left hand names, it does not sound");
    assert!(d.heard().is_some());
    // A key's off goes where its on went, even with the knob turned
    // between them.
    d.set_parameter(P_LEFT, 0.0);
    assert_eq!(run(&mut d, &[off(0, 48)]), vec![], "an off owed to nothing");
    let mut d = device();
    run(&mut d, &[on(0, 48)]);
    d.set_parameter(P_LEFT, 1.0);
    assert_eq!(run(&mut d, &[off(0, 48)]), vec![(0x80, 48, 0)], "the sounding key still closes");
}

#[test]
fn the_split_decides_the_hand_and_a_key_keeps_its_side() {
    let mut d = device();
    d.set_parameter(P_SPLIT, 48.0);
    d.set_parameter(P_FIT, 1.0);
    // B2 is the left hand below C3; C3 and up the right.
    run(&mut d, &[on(0, 47)]);
    assert_eq!(d.heard().unwrap().root, 11);
    // C3 is the right hand: under B major (B D# F#) it goes down to B2 —
    // which the left hand already sounds, so it sounds once…
    assert_eq!(run(&mut d, &[on(0, 48)]), vec![]);
    // …and the left hand letting go does not cut the right hand's note
    // off. The split moves under held
    // keys meanwhile — B2 is still the left hand's, its off still says so.
    d.set_parameter(P_SPLIT, 40.0);
    assert_eq!(run(&mut d, &[off(0, 47)]), vec![]);
    assert_eq!(run(&mut d, &[off(1, 48)]), vec![(0x80, 47, 1)]);
    assert_eq!(d.left, 0, "B2 left the left hand");
}

#[test]
fn hold_keeps_the_chord_after_release_and_off_lets_it_go() {
    let mut d = device();
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55), off(9, 48), off(9, 52), off(9, 55)]);
    let (heard, lifted) = Heard::from_bits(d.left_hand()).unwrap();
    assert_eq!((heard.root, heard.quality, lifted), (0, Some(MAJOR), true), "held after release");

    let mut d = device();
    d.set_parameter(P_HOLD, 0.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55)]);
    // Lifting one finger never renames the chord.
    run(&mut d, &[off(0, 55)]);
    assert_eq!(d.heard().unwrap().quality, Some(MAJOR));
    run(&mut d, &[off(0, 48), off(0, 52)]);
    assert_eq!(d.heard(), None, "hold off: the chord goes with the hand");
    assert_eq!(ons(&mut d, &[on(0, 61)]), vec![61], "and the right hand plays as it came");

    // Hold turned off with the hand already up lets the chord go now.
    let mut d = device();
    run(&mut d, &[on(0, 48), off(5, 48)]);
    d.set_parameter(P_HOLD, 0.0);
    assert_eq!(d.heard(), None);
}

/// The panel's keys: the voicing that named the chord stays with the held
/// chord after the hand is up, the keys down are both hands', and the right
/// hand's keys show where the fit put them.
#[test]
fn the_panel_sees_the_voicing_the_keys_and_the_fit() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    assert!(d.hand_keys().is_empty(), "nothing played, nothing shown");
    // Am over the split, then B4 in the right hand — not in A C E, so it
    // moves to the nearest chord tone, C5.
    run(&mut d, &[on(0, 45), on(0, 48), on(0, 52), on(0, 71)]);
    let keys = d.hand_keys();
    assert_eq!(keys.chord, 1 << 45 | 1 << 48 | 1 << 52);
    assert_eq!(keys.pressed, 1 << 45 | 1 << 48 | 1 << 52 | 1 << 71);
    assert_eq!(keys.fitted, 1 << 72);
    // The left hand lets go: hold keeps the chord, and its voicing with it.
    run(&mut d, &[off(0, 45), off(0, 48), off(0, 52), off(0, 71)]);
    let keys = d.hand_keys();
    assert_eq!(keys.chord, 1 << 45 | 1 << 48 | 1 << 52, "the held chord keeps its keys");
    assert_eq!((keys.pressed, keys.fitted), (0, 0));
    // Hold off with the hand up: no chord, so no voicing either.
    d.set_parameter(P_HOLD, 0.0);
    assert!(d.hand_keys().is_empty());
}

#[test]
fn both_hands_in_one_block_fit_the_new_chord_whatever_their_order() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55), off(9, 48), off(9, 52), off(9, 55)]);
    // The right hand's E lands first, the left hand's F chord a few
    // samples later: the E sounds as F from the start, never as E.
    let got = run(&mut d, &[on(100, 64), on(104, 53), on(104, 57), on(104, 60)]);
    assert!(!got.iter().any(|&(_, p, _)| p == 64), "the old chord's pitch sounded: {got:?}");
    assert!(got.contains(&(0x90, 65, 100)), "{got:?}");
}

#[test]
fn a_change_a_block_later_refits_a_note_struck_just_before() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55), off(9, 48), off(9, 52), off(9, 55)]);
    // E struck near the end of a block, F major at the start of the next:
    // well inside the catch window, so E becomes F there and then.
    assert_eq!(ons(&mut d, &[on(500, 64)]), vec![64]);
    let got = run(&mut d, &[on(20, 53), on(20, 57), on(20, 60)]);
    assert!(got.contains(&(0x80, 64, 20)) && got.contains(&(0x90, 65, 20)), "{got:?}");
    // Its off closes the new pitch.
    assert_eq!(run(&mut d, &[off(0, 64)]), vec![(0x80, 65, 0)]);
}

#[test]
fn a_note_struck_well_before_the_change_is_left_alone() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55), off(9, 48), off(9, 52), off(9, 55)]);
    run(&mut d, &[on(0, 64)]);
    // Three blocks on — 32 ms — the change is a new chord under a held
    // note, not two hands together.
    run(&mut d, &[]);
    run(&mut d, &[]);
    let got = run(&mut d, &[on(0, 53), on(0, 57), on(0, 60)]);
    assert!(!got.iter().any(|&(_, p, _)| p == 64 || p == 65), "{got:?}");
}

/// What an instrument fed `out` is left sounding: every on opens its pitch,
/// every off closes it. Panics on an on for a pitch already sounding or an
/// off for one that is not — the book's promise, seen from outside.
fn sound(sounding: &mut [bool; 128], out: &[MidiEvent]) {
    for e in out {
        let p = usize::from(e.data1);
        match e.status & 0xF0 {
            0x90 if e.data2 > 0 => {
                assert!(!sounding[p], "pitch {p} struck twice");
                sounding[p] = true;
            }
            0x80 | 0x90 => {
                assert!(sounding[p], "an off for pitch {p}, which is not sounding");
                sounding[p] = false;
            }
            _ => {}
        }
    }
}

/// One block through the device into `sounding`, sorted by offset as the
/// mixer sorts after the chain — stable, so order within an offset holds.
fn block(d: &mut Chordulator, sounding: &mut [bool; 128], input: &[MidiEvent]) {
    let mut out = Vec::with_capacity(256);
    d.process(input, &mut out, &MidiFxContext::bare(SR as f32, BLOCK));
    out.sort_by_key(|e| e.sample_offset);
    sound(sounding, &out);
}

#[test]
fn a_right_hand_note_released_before_the_left_change_in_its_block_closes() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    let mut sounding = [false; 128];
    block(&mut d, &mut sounding, &[on(0, 48), on(0, 52), on(0, 55), off(9, 48), off(9, 52), off(9, 55)]);
    // Two right-hand notes, the first released, then the left hand's F —
    // all inside one block and one catch window.
    block(&mut d, &mut sounding, &[on(10, 64), on(12, 62), off(20, 64), on(30, 53), off(40, 53)]);
    block(&mut d, &mut sounding, &[off(0, 62)]);
    let left: Vec<usize> = (0..128).filter(|&p| sounding[p]).collect();
    assert!(left.is_empty(), "left sounding: {left:?}");
}

#[test]
fn no_order_of_events_leaves_a_note_sounding() {
    // A small fixed-seed generator: the same thousands of blocks every run.
    let mut seed = 0x2545_F491_u32;
    let mut next = move |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for run in 0..40 {
        let mut d = device();
        d.set_parameter(P_FIT, f32::from(u8::from(run % 2 == 1)));
        d.set_parameter(P_HOLD, f32::from(u8::from(run % 3 != 0)));
        d.set_parameter(P_LEFT, f32::from(u8::from(run % 5 == 0)));
        let mut sounding = [false; 128];
        let mut held = [false; 128];
        for b in 0..200 {
            if b % 50 == 25 {
                // The split moves under held keys now and then.
                d.set_parameter(P_SPLIT, 48.0 + next(25) as f32);
            }
            let mut input = Vec::new();
            let mut at = 0;
            for _ in 0..next(8) {
                at += next(120);
                let key = 40 + next(40) as u8;
                input.push(if held[usize::from(key)] { off(at, key) } else { on(at, key) });
                held[usize::from(key)] = !held[usize::from(key)];
            }
            block(&mut d, &mut sounding, &input);
        }
        let ups: Vec<MidiEvent> = (0..128u8).filter(|&k| held[usize::from(k)]).map(|k| off(0, k)).collect();
        block(&mut d, &mut sounding, &ups);
        let left: Vec<usize> = (0..128).filter(|&p| sounding[p]).collect();
        assert!(left.is_empty(), "run {run}: left sounding {left:?}");
    }
}

#[test]
fn flush_closes_the_fitted_notes_and_forgets_the_chord() {
    let mut d = device();
    d.set_parameter(P_FIT, 1.0);
    run(&mut d, &[on(0, 48), on(0, 52), on(0, 55), on(0, 62), on(0, 65)]);
    let mut out = Vec::with_capacity(16);
    d.flush(&mut out);
    let mut closed: Vec<u8> = out.iter().map(|e| e.data1).collect();
    closed.sort_unstable();
    assert_eq!(closed, vec![48, 52, 55, 60, 64], "both hands, the right hand's as fitted");
    assert!(out.iter().all(|e| e.status == 0x80));
    assert_eq!(d.heard(), None);
}

#[test]
fn controllers_pass_through() {
    let mut d = device();
    let cc = MidiEvent { sample_offset: 3, status: 0xB0, data1: 64, data2: 127 };
    let mut out = Vec::with_capacity(4);
    d.process(&[cc], &mut out, &MidiFxContext::bare(SR as f32, BLOCK));
    assert_eq!(out.iter().map(|e| (e.sample_offset, e.status, e.data1, e.data2)).collect::<Vec<_>>(), vec![(3, 0xB0, 64, 127)]);
}

#[test]
fn the_panel_word_carries_the_chord() {
    let heard = Heard::recognise(1 | 1 << 4 | 1 << 7 | 1 << 10, 4);
    let (back, lifted) = Heard::from_bits(heard.to_bits(false)).unwrap();
    assert_eq!((back.root, back.bass, back.quality, back.tones, lifted), (0, 4, heard.quality, heard.tones, false));
    assert_eq!(back, heard, "the scale comes back too");
    let nameless = Heard::recognise(0b111, 0);
    assert_eq!(Heard::from_bits(nameless.to_bits(true)).unwrap().0.quality, None);
    assert_eq!(Heard::from_bits(0), None);
}

#[test]
fn the_device_never_allocates() {
    let mut d = device();
    let mut out = Vec::with_capacity(64);
    let ctx = MidiFxContext::bare(SR as f32, BLOCK);
    let blocks: [&[MidiEvent]; 4] = [
        &[on(0, 45), on(0, 48), on(0, 52), on(0, 55), on(2, 62), on(3, 61)],
        &[on(4, 53), on(4, 57), on(5, 60), off(9, 45)],
        &[off(0, 62), off(0, 61), on(0, 49), on(0, 50)],
        &[off(0, 48), off(0, 52), off(0, 55), off(0, 53), off(0, 57), off(0, 60), off(0, 49), off(0, 50)],
    ];
    let n = crate::alloc_count::allocations_during(|| {
        for fit in [0.0, 1.0] {
            d.set_parameter(P_FIT, fit);
            for block in blocks {
                out.clear();
                d.process(block, &mut out, &ctx);
                let _ = d.left_hand();
            }
        }
        out.clear();
        d.flush(&mut out);
    });
    assert_eq!(n, 0, "the chordulator reached the allocator");
}

#[test]
fn the_table_matches_the_device() {
    assert_eq!(Chordulator::new().parameter_count(), CHORDULATOR_PARAMS.len());
    let d = Chordulator::new();
    for (i, info) in CHORDULATOR_PARAMS.iter().enumerate() {
        assert_eq!(d.get_parameter(i), info.default, "default {i} diverged");
    }
}
