//! The chord knob: what each setting spells, how the bigger chords are
//! voiced, and that a session saved with the old 7ths knob plays exactly as
//! it did.

use super::colour::Colour;
use super::grid::chord_of;
use super::lattice::Triad;
use super::tests::{all_voicings, off, on, pcs, Rig, BLOCK, SR};
use super::voice::{lead, lead_fitted, movement, Spread, Voicing};
use super::*;

/// Knobs set, each a parameter and its value.
type Knobs = &'static [(usize, f32)];

/// A fixed performance in `mode`, every note and knob turn from a seeded
/// sequence, played through a fresh device: every event it sends, hashed.
/// Each knob the old 7ths knob touched — the knob itself, its voicing key,
/// a turn while keys are down — is in it, and plays and laps go by.
fn performance(mode: f32, keys: (u8, u8), params: &[(usize, f32)]) -> (u64, usize) {
    let mut d = Tonnetz::new();
    d.init(f64::from(SR), BLOCK as usize);
    d.set_parameter(TONNETZ_MODE_PARAM, mode);
    for &(p, v) in params {
        d.set_parameter(p, v);
    }
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut count = 0;
    let mut mix = |out: &[MidiEvent]| {
        count += out.len();
        for ev in out {
            for byte in ev.sample_offset.to_le_bytes().into_iter().chain([ev.status, ev.data1, ev.data2]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    };
    let mut held: Vec<u8> = Vec::new();
    let mut out = Vec::with_capacity(512);
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    let span = u64::from(keys.1 - keys.0 + 1);
    for block in 0..600 {
        let mut input = Vec::new();
        for _ in 0..next(3) {
            let at = next(u64::from(BLOCK)) as u32;
            match next(10) {
                0..=4 if held.len() < 6 => {
                    let key = keys.0 + next(span) as u8;
                    if !held.contains(&key) {
                        held.push(key);
                        input.push(MidiEvent { data2: 40 + next(80) as u8, ..on(at, key) });
                    }
                }
                0..=7 if !held.is_empty() => {
                    let key = held.remove(next(held.len() as u64) as usize);
                    input.push(off(at, key));
                }
                _ => {}
            }
        }
        input.sort_by_key(|e| e.sample_offset);
        match next(40) {
            0 => d.set_parameter(TONNETZ_CHORD_PARAM, next(2) as f32),
            1 => d.set_parameter(TONNETZ_BASS_PARAM, next(3) as f32),
            2 => d.set_parameter(TONNETZ_VOICING_PARAM, next(2) as f32),
            _ => {}
        }
        // Stopped for a while, then playing in laps of 64 blocks.
        ctx.playing = block >= 200;
        ctx.first_tick = i64::from((block % 64) * 100);
        out.clear();
        d.process(&input, &mut out, &ctx);
        mix(&out);
    }
    out.clear();
    let input: Vec<MidiEvent> = held.iter().map(|&k| off(0, k)).collect();
    d.process(&input, &mut out, &ctx);
    d.flush(&mut out);
    mix(&out);
    (hash, count)
}

/// Every mode, 7ths off and on, played with the knobs around it: the
/// events are the ones the device sent before the chord knob came, so a
/// session saved with 7ths off or on plays note for note as it did.
#[test]
fn the_old_sevenths_play_as_they_always_did() {
    let cases: [(&str, f32, (u8, u8), Knobs); 14] = [
        ("simple", 0.0, (36, 96), &[]),
        ("simple 7ths", 0.0, (36, 96), &[(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_BASS_PARAM, 1.0)]),
        ("layers", 1.0, (21, 108), &[]),
        ("layers 7ths", 1.0, (21, 108), &[(TONNETZ_CHORD_PARAM, 1.0)]),
        ("pads", 2.0, (11, 88), &[]),
        ("pads 7ths", 2.0, (11, 88), &[(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_LATCH_PARAM, 1.0)]),
        ("grid", 3.0, (36, 96), &[]),
        ("grid 7ths", 3.0, (36, 96), &[(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_BASS_PARAM, 2.0)]),
        ("stack", 3.0, (36, 96), &[(TONNETZ_KEYS_PARAM, 1.0)]),
        ("stack 7ths", 3.0, (36, 96), &[(TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_CHORD_PARAM, 1.0)]),
        // The grid's keys up to F5, whose chords never reached C8, drop2
        // and all: these four play as they did before the ceiling came.
        ("low grid", 3.0, (36, 77), &[]),
        ("low grid 7ths", 3.0, (36, 77), &[(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_BASS_PARAM, 2.0)]),
        ("low stack", 3.0, (36, 77), &[(TONNETZ_KEYS_PARAM, 1.0)]),
        ("low stack 7ths", 3.0, (36, 77), &[(TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_CHORD_PARAM, 1.0)]),
    ];
    let heard: Vec<String> =
        cases.iter().map(|(name, mode, keys, params)| {
            let (hash, count) = performance(*mode, *keys, params);
            format!("{name}: {count} {hash:016x}")
        }).collect();
    let want = [
        "simple: 1239 4da3b4f6202c111d",
        "simple 7ths: 1305 14f5f5c07e49cb40",
        "layers: 1190 131b334f3c6a45e3",
        "layers 7ths: 1196 e8708568bd23803a",
        "pads: 688 be1573a51bed2a63",
        "pads 7ths: 696 4aa97d2f91fbb6b4",
        // The grid's top keys reach C7, whose chords went over C8 before
        // the ceiling: those notes drop an octave now, so these four were
        // taken again with it.
        "grid: 2073 f55dec61e18887f4",
        "grid 7ths: 2151 e0d08cb58efd2037",
        "stack: 1605 07160d0c15e61413",
        "stack 7ths: 1611 991fe1580607131d",
        // Taken on the code before the ceiling.
        "low grid: 1924 ad73a05ab88ce688",
        "low grid 7ths: 1988 cb188abf2131cfbc",
        "low stack: 1448 46ef4505d5b3891c",
        "low stack 7ths: 1452 35832bc41324a503",
    ];
    assert_eq!(heard, want, "\n{}", heard.join("\n"));
}

const C: Triad = Triad::C;
const AM: Triad = Triad::new(9, true);

fn mask(pcs: &[u8]) -> u16 {
    pcs.iter().fold(0, |m, &p| m | 1 << (p % 12))
}

fn tones_mask(colour: Colour, t: Triad, home: Triad) -> u16 {
    let (tones, n) = colour.tones(t, home);
    mask(&tones[..n])
}

/// Every setting of the knob, from a major and a minor chord: its notes
/// and its name, the root always the chord's own.
#[test]
fn each_colour_spells_its_chord_on_c_and_on_am() {
    // A colour, its notes and name on C, its notes and name on Am.
    type Row = (Colour, &'static [u8], &'static str, &'static [u8], &'static str);
    let table: [Row; 15] = [
        (Colour::Plain, &[0, 4, 7], "", &[9, 0, 4], "m"),
        (Colour::Seventh, &[0, 4, 7, 11], "maj7", &[9, 0, 4, 7], "m7"),
        (Colour::InKey, &[0, 4, 7, 11], "maj7", &[9, 0, 4, 7], "m7"),
        (Colour::Ninth, &[0, 4, 7, 11, 2], "maj9", &[9, 0, 4, 7, 11], "m9"),
        (Colour::Eleventh, &[0, 4, 11, 2, 6], "maj9#11", &[9, 0, 4, 7, 11, 2], "m11"),
        (Colour::Thirteenth, &[0, 4, 11, 2, 9], "maj13", &[9, 0, 7, 11, 6], "m13"),
        (Colour::Sixth, &[0, 4, 7, 9], "6", &[9, 0, 4, 6], "m6"),
        (Colour::Add9, &[0, 4, 7, 2], "add9", &[9, 0, 4, 11], "madd9"),
        (Colour::Dom7, &[0, 4, 7, 10], "7", &[9, 1, 4, 7], "7"),
        (Colour::Sus2, &[0, 2, 7], "sus2", &[9, 11, 4], "sus2"),
        (Colour::Sus4, &[0, 5, 7], "sus4", &[9, 2, 4], "sus4"),
        (Colour::Dim, &[0, 3, 6], "dim", &[9, 0, 3], "dim"),
        (Colour::Dim7, &[0, 3, 6, 9], "dim7", &[9, 0, 3, 6], "dim7"),
        (Colour::HalfDim, &[0, 3, 6, 10], "m7b5", &[9, 0, 3, 7], "m7b5"),
        (Colour::Aug, &[0, 4, 8], "aug", &[9, 1, 5], "aug"),
    ];
    for (i, (colour, on_c, c_name, on_am, am_name)) in table.into_iter().enumerate() {
        assert_eq!(Colour::KNOB[i], colour, "the knob's order");
        assert_eq!(colour.knob(), i as u8);
        for (t, want, name) in [(C, on_c, c_name), (AM, on_am, am_name)] {
            let (tones, n) = colour.tones(t, C);
            assert_eq!(tones[0], t.root, "{colour:?} on {t:?}: root first");
            assert_eq!(n, want.len(), "{colour:?} on {t:?}: no tone twice");
            assert_eq!(mask(&tones[..n]), mask(want), "{colour:?} on {t:?}");
            assert_eq!(colour.suffix(t, C), name, "{colour:?} on {t:?}");
        }
    }
    // Past the end, a session from a later build: the triad.
    assert_eq!(Colour::from_knob(99), Colour::Plain);
}

/// Every name the knob gives is one the vocabulary has, and holds the
/// chord's notes — the thinned ones less only their fifth and eleventh.
#[test]
fn every_colour_is_named_by_the_vocabulary() {
    use crate::chord_vocab::{by_suffix, mask_of, rotate12, QUALITIES};
    for colour in Colour::KNOB {
        for t in (0..24).map(Triad::from_index) {
            let suffix = colour.suffix(t, C);
            let q = by_suffix(suffix).unwrap_or_else(|| panic!("{suffix} is not in the vocabulary"));
            let named = mask_of(QUALITIES[q].intervals);
            let played = rotate12(tones_mask(colour, t, C), t.root);
            assert_eq!(played & !named, 0, "{colour:?} on {t:?} plays a note {suffix} does not name");
            assert_eq!(named & !played & !(1 << 7 | 1 << 5), 0, "{colour:?} on {t:?} leaves out more than its fifth or 11th");
        }
    }
    // The marks a glance reads, each one an alias the chord track parses.
    for (suffix, mark) in [("dim", "\u{00b0}"), ("dim7", "\u{00b0}7"), ("m7b5", "\u{00f8}7"), ("aug", "+"), ("maj9", "maj9")] {
        assert_eq!(crate::chord_vocab::symbol(suffix), mark);
        let q = by_suffix(suffix).unwrap();
        assert!(mark == suffix || QUALITIES[q].aliases.contains(&mark), "{mark} does not type back");
    }
}

/// "In key": every minor chord its m7, a major chord a dominant 7 when
/// the start key holds its flat seventh — in C and in two other keys.
#[test]
fn in_key_gives_each_chord_the_seventh_of_the_start_key() {
    let suffix = |t: Triad, home: Triad| Colour::InKey.suffix(t, home);
    let t = Triad::new;
    // C major: the six chords of the key, the secondary dominants, the
    // borrowed chords and the tritone substitute.
    for (chord, want) in [
        (t(0, false), "maj7"),
        (t(2, true), "m7"),
        (t(4, true), "m7"),
        (t(5, false), "maj7"),
        (t(7, false), "7"),
        (t(9, true), "m7"),
        (t(11, true), "m7"),
        (t(2, false), "7"),
        (t(4, false), "7"),
        (t(9, false), "7"),
        (t(11, false), "7"),
        (t(8, false), "maj7"),
        (t(3, false), "maj7"),
        (t(10, false), "maj7"),
        (t(1, false), "7"),
    ] {
        assert_eq!(suffix(chord, C), want, "{chord:?} in C");
    }
    // A minor, natural: the V comes out a dominant without a rule of its own.
    for (chord, want) in
        [(AM, "m7"), (t(2, true), "m7"), (t(4, true), "m7"), (t(0, false), "maj7"), (t(5, false), "maj7"), (t(7, false), "7"), (t(4, false), "7")]
    {
        assert_eq!(suffix(chord, AM), want, "{chord:?} in Am");
    }
    // Eb major.
    let eb = t(3, false);
    for (chord, want) in [(eb, "maj7"), (t(8, false), "maj7"), (t(10, false), "7"), (t(0, true), "m7"), (t(5, true), "m7")] {
        assert_eq!(suffix(chord, eb), want, "{chord:?} in Eb");
    }
    // The device plays it so, from the start knob: G in C sounds G7.
    let mut rig = Rig::with(&[(TONNETZ_CHORD_PARAM, f32::from(Colour::InKey.knob()))]);
    rig.press(48);
    rig.release(48);
    assert_eq!(pcs(&rig.press(67)), mask(&[7, 11, 2, 5]), "up a fifth from C, in C: G7");
}

/// The bigger chords lead as the triads do: inside the range, every tone
/// there, and moving no more than the best close voicing would — from
/// every chord to every chord.
#[test]
fn extended_chords_lead_least_inside_the_range() {
    let (low, high) = (53, 77);
    let mut steps = Vec::new();
    for colour in [Colour::Ninth, Colour::Eleventh, Colour::Thirteenth, Colour::Sixth] {
        for from in (0..24).map(Triad::from_index) {
            let (a, an) = colour.tones(from, C);
            let start = lead_fitted(&Voicing::default(), &a[..an], Spread::Close, low, high, false);
            for to in (0..24).map(Triad::from_index) {
                let (b, bn) = colour.tones(to, C);
                let got = lead_fitted(&start, &b[..bn], Spread::Close, low, high, false);
                assert!(got.notes().iter().all(|n| (low..=high).contains(n)), "{colour:?} {to:?} left the range: {got:?}");
                assert_eq!(pcs(got.notes()), mask(&b[..bn]), "{colour:?} {to:?}: a tone went missing");
                let best = all_voicings(&b[..bn], low, high)
                    .into_iter()
                    .filter(|v| v.notes()[bn - 1] - v.notes()[0] < 12)
                    .map(|v| movement(&start, &v))
                    .min()
                    .unwrap();
                let moved = movement(&start, &got);
                assert!(moved <= best, "{colour:?} {from:?} to {to:?}: moved {moved}, a close voicing moves {best}");
                // And a single move — one triangle over — moves the hand
                // as a pianist would: an octave in all at the very most,
                // spread over the voices, and most of them far less.
                if [from.p(), from.l(), from.r()].contains(&to) {
                    assert!(moved <= 12, "{colour:?} {from:?} to {to:?}: moved {moved}: {start:?} to {got:?}");
                    steps.push(moved);
                }
            }
        }
    }
    let mean = steps.iter().sum::<i32>() as f64 / steps.len() as f64;
    assert!(mean < 7.0, "a single move moves {mean:.1} semitones on average");
}

/// A big chord in a tight range sheds its fifth, then its root when the
/// bass plays it, then a drop2 closes up — never its third, its seventh or
/// its colour. A chord of four is voiced whole, as it always was.
#[test]
fn a_big_chord_thins_to_fit_the_way_a_pianist_plays_it() {
    let (am11, n) = Colour::Eleventh.tones(AM, C);
    let essential = mask(&[0, 7, 11, 2]);
    for (low, high, spread, root_in_bass) in
        [(60, 79, Spread::Open, false), (60, 79, Spread::Open, true), (60, 70, Spread::Close, true), (60, 68, Spread::Open, true)]
    {
        let v = lead_fitted(&Voicing::default(), &am11[..n], spread, low, high, root_in_bass);
        let got = pcs(v.notes());
        assert_eq!(got & essential, essential, "{low}-{high} {spread:?}: kept b3 b7 9 11: {v:?}");
        assert_eq!(got & !mask(&am11[..n]), 0, "nothing foreign: {v:?}");
        if got & 1 << 9 == 0 {
            assert!(root_in_bass, "the root only goes to a bass that plays it: {v:?}");
            assert_eq!(got & 1 << 4, 0, "the fifth goes before the root: {v:?}");
        }
    }
    // Wide enough, it is voiced whole.
    let whole = lead_fitted(&Voicing::default(), &am11[..n], Spread::Close, 53, 77, true);
    assert_eq!(pcs(whole.notes()), mask(&am11[..n]));
    // A seventh in a range too tight for it keeps all four notes.
    let (cmaj7, m) = Colour::Seventh.tones(C, C);
    let tight = lead_fitted(&Voicing::default(), &cmaj7[..m], Spread::Open, 60, 70, true);
    assert_eq!(tight, lead(&Voicing::default(), &cmaj7[..m], Spread::Open, 60, 70), "as it always was");
}

/// Never more than six notes, the bass among them: an eleventh over a bass
/// leaves its fifth out, in every mode.
#[test]
fn a_chord_never_sounds_more_than_six_notes() {
    let eleventh = f32::from(Colour::Eleventh.knob());
    for (mode, keys) in [(0.0, [36u8, 39, 50, 57]), (1.0, [33, 45, 52, 57]), (3.0, [60, 61, 62, 63])] {
        for bass in [0.0, 1.0, 2.0] {
            let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, mode), (TONNETZ_CHORD_PARAM, eleventh), (TONNETZ_BASS_PARAM, bass)]);
            for key in keys {
                let heard = rig.press(key);
                assert!(heard.len() <= 6, "mode {mode} bass {bass} key {key}: {} notes {heard:?}", heard.len());
            }
            for key in keys {
                rig.release(key);
            }
            assert!(rig.ears.sounding().is_empty(), "mode {mode} bass {bass}: {:?} hangs", rig.ears.sounding());
        }
    }
    // A minor eleventh with a root bass: five over the bass, the fifth gone.
    let mut rig = Rig::with(&[(TONNETZ_START_PARAM, 19.0), (TONNETZ_CHORD_PARAM, eleventh), (TONNETZ_BASS_PARAM, 1.0)]);
    rig.block(&[on(0, 45), on(0, 48)]);
    let heard = rig.ears.sounding();
    assert_eq!(heard.len(), 6, "{heard:?}");
    assert_eq!(pcs(&heard[1..]), mask(&[9, 0, 7, 11, 2]), "Am11 less its fifth over A: {heard:?}");
}

/// An eleventh with no bass sounds all six of its tones: in the range,
/// F3 to F5, close; and on the grid's top row, where the tones that would
/// pass C8 drop an octave under it.
#[test]
fn an_eleventh_sounds_all_six_tones() {
    let eleventh = f32::from(Colour::Eleventh.knob());
    let mut rig = Rig::with(&[(TONNETZ_START_PARAM, 19.0), (TONNETZ_CHORD_PARAM, eleventh)]);
    rig.block(&[on(0, 45), on(0, 48)]);
    assert_eq!(rig.ears.sounding(), vec![55, 59, 62, 69, 72, 76], "Am11 at F3-F5: G B D under A C E");
    let mut grid = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_CHORD_PARAM, eleventh)]);
    assert_eq!(grid.press(100), vec![98, 100, 103, 105, 107, 108], "the C7 row's Am11, under C8");
}

/// Nothing sounds over C8: the grid's top two octaves in every colour,
/// one key at a time, stacked and led from key to key; and the layers'
/// voicing keys taking the range up all three octaves.
#[test]
fn nothing_sounds_over_c8() {
    for colour in Colour::KNOB {
        let knob = f32::from(colour.knob());
        for keys in [0.0, 1.0] {
            for bass in [0.0, 1.0] {
                let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, keys), (TONNETZ_CHORD_PARAM, knob), (TONNETZ_BASS_PARAM, bass)]);
                for key in 96..128u8 {
                    let heard = rig.press(key);
                    assert!(heard.iter().all(|&n| n <= CEILING), "{colour:?} keys {keys} key {key}: {heard:?}");
                    if keys == 0.0 && bass == 0.0 {
                        let want = tones_mask(colour, chord_of(key, C), C);
                        assert_eq!(pcs(&heard), want, "{colour:?} key {key}: every tone kept");
                    }
                    // Held a while, so the next key leads from this one.
                    if key % 3 == 2 {
                        rig.release(key - 2);
                        rig.release(key - 1);
                        rig.release(key);
                    }
                }
                for key in 96..128u8 {
                    rig.release(key);
                }
                assert!(rig.ears.sounding().is_empty(), "{colour:?}: {:?} hangs", rig.ears.sounding());
            }
        }
    }
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0), (TONNETZ_HIGH_PARAM, 108.0), (TONNETZ_LOW_PARAM, 84.0), (TONNETZ_CHORD_PARAM, 5.0)]);
    rig.press(36);
    for _ in 0..3 {
        rig.tap(98);
        assert!(rig.ears.sounding().iter().all(|&n| n <= CEILING), "{:?}", rig.ears.sounding());
        rig.tap(99);
        assert!(rig.ears.sounding().iter().all(|&n| n <= CEILING), "{:?}", rig.ears.sounding());
    }
}

/// The knob turned through every setting while keys are held: each turn
/// re-voices what sounds, the notes two chords share held, nothing struck
/// twice and nothing left behind — in every mode — and letting go stops it.
#[test]
fn turning_the_knob_under_held_keys_leaves_nothing_hanging() {
    let cases: [(f32, &[u8], Knobs); 5] = [
        (0.0, &[36, 52], &[]),
        (1.0, &[30, 36, 40, 57], &[(TONNETZ_BASS_PARAM, 1.0)]),
        (2.0, &[11, 12, 21], &[(TONNETZ_PADS_PARAM, 3.0)]),
        (3.0, &[65, 66], &[(TONNETZ_VOICING_PARAM, 1.0)]),
        (3.0, &[65, 77], &[(TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_BASS_PARAM, 2.0)]),
    ];
    for (mode, keys, params) in cases {
        let mut set = vec![(TONNETZ_MODE_PARAM, mode)];
        set.extend_from_slice(params);
        let mut rig = Rig::with(&set);
        for &key in keys {
            rig.press(key);
        }
        for position in (0..Colour::KNOB.len()).chain([3, 0, 14, 1]) {
            rig.d.set_parameter(TONNETZ_CHORD_PARAM, position as f32);
            rig.block(&[]);
            let heard = rig.ears.sounding();
            let voiced: Vec<u8> = (0..128u8).filter(|&n| rig.d.hand_keys().chord & 1 << n != 0).collect();
            assert_eq!(heard, voiced, "mode {mode} at {position}: heard is not what is voiced");
            assert!(!heard.is_empty() && heard.len() <= 6 * if params.contains(&(TONNETZ_KEYS_PARAM, 1.0)) { keys.len() } else { 1 });
        }
        for &key in keys {
            rig.release(key);
        }
        assert!(rig.ears.sounding().is_empty(), "mode {mode}: {:?} hangs", rig.ears.sounding());
    }
    // A colour that keeps the chord's notes but one ties the rest: C to
    // Cmaj7 strikes only the B.
    let mut rig = Rig::with(&[]);
    rig.press(48);
    rig.d.set_parameter(TONNETZ_CHORD_PARAM, 1.0);
    let out = rig.block(&[]);
    assert!(out.iter().all(|e| e.status == 0x90 && e.data1 % 12 == 11), "only the seventh struck: {out:?}");
}

/// The voicing key G7 turns the knob's colour off and on again; on a
/// triad knob it turns the sevenths on, as the old key did.
#[test]
fn the_colour_key_turns_the_knob_off_and_on() {
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0), (TONNETZ_CHORD_PARAM, f32::from(Colour::Ninth.knob()))]);
    assert_eq!(pcs(&rig.press(36)), mask(&[0, 4, 7, 11, 2]), "Cmaj9");
    rig.tap(103);
    assert_eq!(pcs(&rig.ears.sounding()), C.mask(), "off: the triad");
    assert!(Played::from_word(rig.d.walk_word()).flip);
    rig.tap(103);
    assert_eq!(pcs(&rig.ears.sounding()), mask(&[0, 4, 7, 11, 2]), "on again");
    rig.release(36);
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0)]);
    rig.press(36);
    rig.tap(103);
    assert_eq!(pcs(&rig.ears.sounding()), mask(&[0, 4, 7, 11]), "a triad knob: sevenths on");
    // Keys with a colour of their own keep it: the colour layer's add9.
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0), (TONNETZ_CHORD_PARAM, f32::from(Colour::Thirteenth.knob()))]);
    rig.press(36);
    assert_eq!(pcs(&rig.press(84)), mask(&[0, 4, 7, 2]), "C6's own add9, not the knob's 13th");
}

/// A new start chord is a new key: a chord held "in key" takes the
/// seventh the new key gives it.
#[test]
fn a_new_start_rekeys_a_chord_held_in_key() {
    let mut rig = Rig::with(&[(TONNETZ_CHORD_PARAM, f32::from(Colour::InKey.knob()))]);
    rig.block(&[on(0, 43)]);
    assert_eq!(pcs(&rig.ears.sounding()), mask(&[7, 11, 2, 5]), "G in C: G7");
    rig.d.set_parameter(TONNETZ_START_PARAM, 14.0);
    rig.block(&[]);
    assert_eq!(pcs(&rig.ears.sounding()), mask(&[7, 11, 2, 6]), "G in G: Gmaj7");
    rig.block(&[off(0, 43)]);
    assert!(rig.ears.sounding().is_empty());
}

/// Every colour, on the audio thread: nothing reaches the allocator.
#[test]
fn the_chord_knob_never_allocates() {
    let ctx = MidiFxContext::bare(SR, BLOCK);
    let mut devices: Vec<Tonnetz> = (0..4).map(|_| Tonnetz::new()).collect();
    let mut out = Vec::with_capacity(512);
    let n = crate::alloc_count::allocations_during(|| {
        for (mode, d) in devices.iter_mut().enumerate() {
            d.set_parameter(TONNETZ_MODE_PARAM, mode as f32);
            d.set_parameter(TONNETZ_BASS_PARAM, 1.0);
            for position in 0..Colour::KNOB.len() {
                d.set_parameter(TONNETZ_CHORD_PARAM, position as f32);
                d.set_parameter(TONNETZ_VOICING_PARAM, (position % 2) as f32);
                for block in [&[on(0, 36), on(0, 40), on(1, 65)][..], &[on(2, 67), off(3, 65)], &[off(0, 36), off(0, 40), off(0, 67)]] {
                    out.clear();
                    d.process(block, &mut out, &ctx);
                    let _ = (d.walk_word(), d.hand_keys());
                }
            }
            d.flush(&mut out);
        }
    });
    assert_eq!(n, 0, "the chord knob reached the allocator");
}
