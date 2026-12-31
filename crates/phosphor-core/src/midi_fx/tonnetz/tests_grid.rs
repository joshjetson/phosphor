//! The grid: the map from keys to chords, the register each key plays in,
//! one chord at a time and stacked, and that no path leaves a note on.

use super::grid::{band, cell_of, chord_of, key_of, strip_place, Keys, ANCHOR};
use super::lattice::Triad;
use super::tests::{off, on, pcs, Rig, BLOCK, SR};
use super::*;

const F4: u8 = 65;

fn grid(keys: Keys) -> Rig {
    Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, f32::from(u8::from(keys == Keys::Stack)))])
}

fn t(root: u8, minor: bool) -> Triad {
    Triad::new(root, minor)
}

/// The notes of `chord` that `other` shares.
fn shared(a: Triad, b: Triad) -> u32 {
    (a.mask() & b.mask()).count_ones()
}

/// Every two keys side by side in an octave share two notes, majors and
/// minors in turn; the octave up is the chord a major third up; F4 plays
/// the start chord, whichever it is; the C4 octave from C reads the way
/// the table in `docs/chords-and-scales.md` does; and an 88's keys hold all 24.
#[test]
fn the_keys_lie_along_the_lattice() {
    for s in 0..24u8 {
        let start = Triad::from_index(s);
        assert_eq!(chord_of(F4, start), start, "F4 plays the start chord {start:?}");
        for key in 0..128u8 {
            assert_eq!(key_of(cell_of(key, start), start), Some(key), "the key and its triangle round-trip");
            if key % 12 < 11 && key < 127 {
                let (a, b) = (chord_of(key, start), chord_of(key + 1, start));
                assert_eq!(shared(a, b), 2, "keys {key} and {} share two notes", key + 1);
                assert_ne!(a.minor, b.minor, "majors and minors take turns");
            }
            if key < 116 {
                let (low, up) = (chord_of(key, start), chord_of(key + 12, start));
                assert_eq!(up, low.transposed(4), "an octave up is a major third up");
            }
        }
        let reached: u32 = (21..=108u8).fold(0u32, |m, k| m | 1 << chord_of(k, start).index());
        assert_eq!(reached, (1 << 24) - 1, "an 88 from {start:?} reaches every triad");
    }
    let row: Vec<Triad> = (60..72).map(|k| chord_of(k, Triad::C)).collect();
    let want = [t(7, true), t(10, false), t(2, true), t(5, false), t(9, true), Triad::C, t(4, true), t(7, false), t(11, true), t(2, false), t(6, true), t(9, false)];
    assert_eq!(row, want);
    assert_eq!(chord_of(77, Triad::C), t(4, false), "F5 plays E");
    assert_eq!(chord_of(53, Triad::C), t(8, false), "F3 plays Ab");
    assert_eq!(chord_of(29, Triad::C), Triad::C, "three octaves down it comes back");
    assert_eq!(strip_place(Triad::C) + 1, strip_place(t(4, true)), "Em comes after C");
    assert_eq!(ANCHOR, 5);
}

/// A key's chord sounds in its own octave: struck fresh, its root is in
/// the key's octave and the rest stacked above it, so C1's keys are low
/// and C7's high — the velocity the key's.
#[test]
fn the_register_is_the_key_s() {
    for keys in [Keys::One, Keys::Stack] {
        for key in [24u8, 30, 47, 60, 65, 71, 96, 101, 108, 120, 127] {
            let mut rig = grid(keys);
            let out = rig.block(&[MidiEvent { data2: 77, ..on(0, key) }]);
            let chord = rig.ears.sounding();
            let triad = chord_of(key, Triad::C);
            assert_eq!(pcs(&chord), triad.mask(), "{keys:?} key {key}");
            let base = key - key % 12;
            let root = base + triad.root;
            if root + 7 <= CEILING {
                assert_eq!(chord[0], root, "{keys:?} key {key}: the root at the bottom, in its octave");
                assert!(chord.iter().all(|&n| n < base + 24), "{keys:?} key {key}: {chord:?}");
            } else {
                // Up against C8: what would pass it drops an octave.
                assert!(chord.iter().all(|&n| n <= CEILING), "under C8: {chord:?}");
            }
            assert!(out.iter().filter(|e| is_on(e)).all(|e| e.data2 == 77), "the key's velocity");
        }
    }
}

/// One: the newest key sounds, voice-led from the last while the keys
/// overlap — the notes they share held, not struck again — and lifting it
/// goes back to the newest key still down, whatever order they went down
/// in. The last key up stops it; struck fresh, a chord is in root
/// position.
#[test]
fn one_plays_legato_and_the_last_key_wins() {
    let mut rig = grid(Keys::One);
    assert_eq!(rig.press(F4), vec![60, 64, 67], "C in root position");
    let out = rig.block(&[on(0, F4 + 1)]);
    assert_eq!(rig.ears.sounding(), vec![59, 64, 67], "Em: C down to B, E and G held");
    assert_eq!(out.iter().filter(|e| is_on(e)).count(), 1, "one voice moved: {out:?}");
    rig.press(F4 - 1);
    assert_eq!(pcs(&rig.ears.sounding()), t(9, true).mask(), "Am, the newest");
    // Up goes the one in the middle: nothing changes.
    let out = rig.release(F4 + 1);
    assert_eq!(pcs(&out), t(9, true).mask());
    // Up goes the newest: back to F4's C, the one still down.
    let back = rig.release(F4 - 1);
    assert_eq!(pcs(&back), Triad::C.mask(), "back to C");
    assert!(rig.release(F4).is_empty(), "the last key up stops it");
    // Struck fresh three octaves up, C again, in root position there.
    assert_eq!(rig.press(F4 + 36), vec![96, 100, 103]);
    // An octave apart and overlapping: still led, inside the new key's band.
    rig.press(F4 + 12);
    let (low, high) = band(F4 + 12);
    assert!(rig.ears.sounding().iter().all(|&n| (low..=high).contains(&n)), "{:?}", rig.ears.sounding());
    assert_eq!(pcs(&rig.ears.sounding()), t(4, false).mask(), "F5 plays E");
}

/// Latch in one: the last chord rings after the keys come up, the same
/// key again changes nothing, the next key moves it, and latch off lets it
/// go. On a stack latch does nothing.
#[test]
fn latch_keeps_the_last_chord_in_one() {
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_LATCH_PARAM, 1.0)]);
    rig.tap(F4);
    assert_eq!(rig.ears.sounding(), vec![60, 64, 67], "latched");
    let out = rig.block(&[on(0, F4)]);
    assert!(out.is_empty(), "the same key again: {out:?}");
    rig.release(F4);
    rig.tap(F4 + 1);
    assert_eq!(rig.ears.sounding(), vec![59, 64, 67], "the next key moves it");
    rig.d.set_parameter(TONNETZ_LATCH_PARAM, 0.0);
    rig.block(&[]);
    assert!(rig.ears.sounding().is_empty(), "latch off lets it go");
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_LATCH_PARAM, 1.0)]);
    rig.tap(F4);
    assert!(rig.ears.sounding().is_empty(), "a stack does not latch");
}

/// Stack: every key held sounds its own chord; a pitch two chords share
/// is struck once and stays while any key holding it is down — whatever
/// order the keys come up in — and the last key up leaves nothing.
#[test]
fn a_stack_counts_every_shared_note() {
    let keys = [F4, F4 + 1, F4 + 2, F4 + 13];
    let chord = |k: u8| {
        let mut r = grid(Keys::Stack);
        r.press(k)
    };
    let lifts: [[usize; 4]; 6] = [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2], [2, 0, 3, 1], [0, 2, 1, 3], [3, 0, 2, 1]];
    for order in lifts {
        let mut rig = grid(Keys::Stack);
        let mut down: Vec<u8> = Vec::new();
        for &k in &keys {
            rig.press(k);
            down.push(k);
            let want: std::collections::BTreeSet<u8> = down.iter().flat_map(|&k| chord(k)).collect();
            assert_eq!(rig.ears.sounding(), want.into_iter().collect::<Vec<_>>(), "held {down:?}");
        }
        for &i in &order {
            rig.release(keys[i]);
            down.retain(|&k| k != keys[i]);
            let want: std::collections::BTreeSet<u8> = down.iter().flat_map(|&k| chord(k)).collect();
            assert_eq!(rig.ears.sounding(), want.into_iter().collect::<Vec<_>>(), "lifting {order:?}, {down:?} left");
        }
        assert!(rig.ears.sounding().is_empty());
    }
    // C and Em held, C let go first: E and G stay, only C stops.
    let mut rig = grid(Keys::Stack);
    rig.press(F4);
    rig.press(F4 + 1);
    let out = rig.release(F4);
    assert_eq!(out, vec![64, 67, 71], "nothing Em needs was cut");
    // The knobs that shape a chord voice every key held again.
    rig.press(F4);
    rig.d.set_parameter(TONNETZ_CHORD_PARAM, 1.0);
    rig.block(&[]);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::C.mask() | t(4, true).mask() | 1 << 11 | 1 << 2, "Cmaj7 and Em7");
    rig.release(F4);
    rig.release(F4 + 1);
    assert!(rig.ears.sounding().is_empty());
}

/// The bass and the 7ths in one: the bass under the key's octave, the
/// seventh in the chord.
#[test]
fn sevenths_and_bass_apply() {
    for keys in [0.0, 1.0] {
        let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, keys), (TONNETZ_BASS_PARAM, 1.0), (TONNETZ_CHORD_PARAM, 1.0)]);
        let chord = rig.press(F4);
        assert_eq!(chord[0], 48, "keys {keys}: the bass C3 under C4's chord: {chord:?}");
        assert_eq!(pcs(&chord[1..]), Triad::C.mask() | 1 << 11, "Cmaj7");
    }
}

/// Nothing is led under C1 from the C1 octave, and a bass that would fall
/// under C1 is left out rather than sounding mud — one and stacked.
#[test]
fn nothing_sounds_under_c1_from_c1_up() {
    for keys in [0.0, 1.0] {
        let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, keys), (TONNETZ_BASS_PARAM, 1.0)]);
        assert_eq!(rig.press(29), vec![24, 28, 31], "keys {keys}: F1's C with no bass under C1");
        rig.release(29);
        // Overlapping keys across the C1 octave: every voice stays up.
        for k in 24..36u8 {
            rig.press(k);
            assert!(rig.ears.sounding().iter().all(|&n| n >= 24), "keys {keys}, key {k}: {:?}", rig.ears.sounding());
            if k > 24 {
                rig.release(k - 1);
            }
        }
        rig.release(35);
        assert!(rig.ears.sounding().is_empty());
    }
    assert_eq!(band(29).0, 24, "the C1 band stops at C1");
    assert_eq!(band(41).0, 31, "C2's reaches a fourth under");
}

/// No path leaves a note hanging, one or stacked, latched or not: the keys
/// up in any order, a flush, the panel's stop and home, the mode or the
/// keys knob turned under held keys, latch off; and a play, a wrap or a
/// clip with a latched chord and no key down lets it go, while keys held
/// there ring on.
#[test]
fn no_path_leaves_a_grid_note_on() {
    let held = [F4, F4 + 1, F4 - 12, F4 + 26];
    for (keys, latch) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0)] {
        let paths: [&dyn Fn(&mut Rig); 7] = [
            &|r| {
                for &k in held.iter().rev() {
                    r.release(k);
                }
                if r.d.latched() {
                    r.cue(MidiFxCue::Silence);
                }
            },
            &|r| r.flush(),
            &|r| r.cue(MidiFxCue::Silence),
            &|r| r.cue(MidiFxCue::Home),
            &|r| {
                r.d.set_parameter(TONNETZ_MODE_PARAM, 1.0);
                r.block(&[]);
            },
            &|r| {
                r.d.set_parameter(TONNETZ_KEYS_PARAM, 1.0 - r.d.get_parameter(TONNETZ_KEYS_PARAM));
                r.block(&[]);
            },
            &|r| {
                r.d.set_parameter(TONNETZ_LATCH_PARAM, 0.0);
                for &k in &held {
                    r.release(k);
                }
            },
        ];
        for (i, path) in paths.iter().enumerate() {
            let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_KEYS_PARAM, keys), (TONNETZ_LATCH_PARAM, latch), (TONNETZ_BASS_PARAM, 1.0)]);
            for &k in &held {
                rig.press(k);
            }
            for (p, v) in [(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_VOICING_PARAM, 1.0), (TONNETZ_START_PARAM, 19.0)] {
                rig.d.set_parameter(p, v);
                rig.block(&[]);
            }
            assert!(!rig.ears.sounding().is_empty());
            path(&mut rig);
            assert!(rig.ears.sounding().is_empty(), "path {i}, keys {keys}, latch {latch}: {:?} hangs", rig.ears.sounding());
            let offs: Vec<MidiEvent> = held.iter().map(|&k| off(0, k)).collect();
            rig.block(&offs);
            assert!(rig.ears.sounding().is_empty(), "path {i}: the keys' own offs struck something");
        }
    }
    for at in ["play", "wrap", "clip"] {
        let mut ctx = MidiFxContext::bare(SR, BLOCK);
        let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 3.0), (TONNETZ_LATCH_PARAM, 1.0)]);
        if at != "play" {
            ctx.playing = true;
            ctx.first_tick = 960;
            rig.block_in(&[], &ctx);
        }
        rig.block_in(&[on(0, F4), off(1, F4), on(2, F4 + 12)], &ctx);
        let ringing = rig.ears.sounding();
        match at {
            "play" => ctx.playing = true,
            "wrap" => ctx.first_tick = 0,
            _ => {
                ctx.first_tick = 1200;
                ctx.clip_start = Some(10);
            }
        }
        rig.block_in(&[], &ctx);
        assert_eq!(rig.ears.sounding(), ringing, "{at}: a key held rings on");
        rig.block_in(&[off(0, F4 + 12)], &MidiFxContext { clip_start: None, ..ctx });
        assert!(!rig.ears.sounding().is_empty(), "{at}: latch keeps it after the key");
        let next = match at {
            "play" | "wrap" => MidiFxContext { first_tick: 0, clip_start: None, playing: true, ..ctx },
            _ => MidiFxContext { first_tick: 1300, clip_start: Some(4), ..ctx },
        };
        if at == "play" {
            // Stop, then play again: the start of a play.
            rig.block_in(&[], &MidiFxContext { playing: false, ..ctx });
        } else if at == "wrap" {
            rig.block_in(&[], &MidiFxContext { first_tick: 2000, ..next });
        }
        rig.block_in(&[], &next);
        assert!(rig.ears.sounding().is_empty(), "{at}: the latched chord with no key down hangs: {:?}", rig.ears.sounding());
    }
}

/// Nothing the grid does on the audio thread reaches the allocator.
#[test]
fn the_grid_never_allocates() {
    for keys in [0.0, 1.0] {
        let mut d = Tonnetz::new();
        d.set_parameter(TONNETZ_MODE_PARAM, 3.0);
        d.set_parameter(TONNETZ_KEYS_PARAM, keys);
        d.set_parameter(TONNETZ_LATCH_PARAM, 1.0);
        let mut out = Vec::with_capacity(256);
        let ctx = MidiFxContext::bare(SR, BLOCK);
        let blocks: [&[MidiEvent]; 4] = [
            &[on(0, 65), on(1, 66), on(2, 30), on(3, 101)],
            &[off(0, 66), on(1, 77), off(2, 30), on(3, 127), on(4, 0)],
            &[off(0, 65), off(0, 77), off(0, 101), off(1, 127), off(1, 0)],
            &[on(0, 60), off(9, 60)],
        ];
        let n = crate::alloc_count::allocations_during(|| {
            for block in blocks {
                out.clear();
                d.process(block, &mut out, &ctx);
                d.set_parameter(TONNETZ_CHORD_PARAM, 1.0);
                let _ = (d.walk_word(), d.hand_keys());
            }
            d.flush(&mut out);
        });
        assert_eq!(n, 0, "keys {keys} reached the allocator");
    }
}

/// The grid's knobs read back as set, and a device saved before the grid —
/// no keys knob — plays one chord at a time.
#[test]
fn the_knobs_read_back() {
    let mut d = Tonnetz::new();
    assert_eq!(d.parameter_count(), 14);
    assert_eq!(d.get_parameter(TONNETZ_KEYS_PARAM), 0.0, "one by default");
    assert_eq!(d.get_parameter(TONNETZ_REPEAT_PARAM), 1.0, "a new device stays");
    d.set_parameter(TONNETZ_MODE_PARAM, 3.0);
    d.set_parameter(TONNETZ_KEYS_PARAM, 1.0);
    assert_eq!((d.get_parameter(TONNETZ_MODE_PARAM), d.get_parameter(TONNETZ_KEYS_PARAM)), (3.0, 1.0));
    for (value, mode) in [(0.0, Mode::Simple), (1.0, Mode::Layers), (2.0, Mode::Pads), (3.0, Mode::Grid)] {
        assert_eq!(Mode::from_index(value as u8), mode, "a saved mode {value} reads as it always did");
    }
}
