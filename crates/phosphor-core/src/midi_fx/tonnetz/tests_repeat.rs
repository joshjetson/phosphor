//! The same hands, the same sound: what a key plays never hangs on the
//! block size, the sample rate or a few milliseconds of finger timing,
//! and with repeat on stay a key struck again plays what it played.

use super::lattice::Triad;
use super::tests::{BLOCK, SR};
use super::*;

/// A key or a knob at an absolute time in samples.
#[derive(Clone, Copy, Debug)]
pub(super) enum Cue {
    Key { on: bool, key: u8, velocity: u8 },
    Knob(usize, f32),
}

/// Everything played, at its sample, in order.
pub(super) type Score = Vec<(u64, Cue)>;

/// Every event the device sent: its sample, status, note and velocity.
pub(super) type Heard = Vec<(u64, u8, u8, u8)>;

/// How the transport runs under a score: stopped for its first `from`
/// samples, then playing, the loop going round every `lap`.
#[derive(Clone, Copy)]
pub(super) struct Transport {
    pub(super) from: u64,
    pub(super) lap: u64,
}

const STOPPED: Transport = Transport { from: u64::MAX, lap: u64::MAX };

/// `score` played through a fresh device in `mode`, `params` set, in
/// blocks of `block` at `sr`. A knob turns at the start of the block its
/// sample falls in, as the panel's turns do.
pub(super) fn play(mode: f32, params: &[(usize, f32)], score: &Score, block: u32, sr: f32, transport: Transport) -> Heard {
    let mut d = Tonnetz::new();
    d.init(f64::from(sr), block as usize);
    d.set_parameter(TONNETZ_MODE_PARAM, mode);
    for &(p, v) in params {
        d.set_parameter(p, v);
    }
    // Played to a whole number of the biggest block, so the flush lands at
    // one sample whatever the block size.
    let end = (score.iter().map(|c| c.0).max().unwrap_or(0) / 4096 + 2) * 4096;
    let mut heard = Vec::new();
    let mut out = Vec::with_capacity(1024);
    let mut input = Vec::with_capacity(256);
    let mut next = 0;
    let mut start = 0u64;
    while start < end {
        let stop = start + u64::from(block);
        input.clear();
        while let Some(&(at, cue)) = score.get(next).filter(|c| c.0 < stop) {
            next += 1;
            match cue {
                Cue::Knob(p, v) => d.set_parameter(p, v),
                Cue::Key { on, key, velocity } => input.push(MidiEvent {
                    sample_offset: (at - start) as u32,
                    status: if on { 0x90 } else { 0x80 },
                    data1: key,
                    data2: velocity,
                }),
            }
        }
        let mut ctx = MidiFxContext::bare(sr, block);
        ctx.playing = start >= transport.from;
        ctx.first_tick = (start % transport.lap) as i64;
        out.clear();
        d.process(&input, &mut out, &ctx);
        heard.extend(out.iter().map(|e| (start + u64::from(e.sample_offset), e.status & 0xF0, e.data1, e.data2)));
        start = stop;
    }
    out.clear();
    d.flush(&mut out);
    heard.extend(out.iter().map(|e| (start, e.status & 0xF0, e.data1, e.data2)));
    heard
}

/// What was heard, hashed: each event's sample within a block of
/// [`BLOCK`], its status, note and velocity — the record the old
/// performances were taken in.
pub(super) fn fingerprint(heard: &Heard) -> (u64, usize) {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &(at, status, note, velocity) in heard {
        let offset = (at % u64::from(BLOCK)) as u32;
        for byte in offset.to_le_bytes().into_iter().chain([status, note, velocity]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    (hash, heard.len())
}

/// A fixed performance, every note and knob turn from a seeded sequence:
/// 600 blocks' worth, a few events a block over `keys`, the chord, bass
/// and voicing knobs turned now and then. Played under
/// [`PERFORMANCE_TRANSPORT`].
pub(super) fn performance(keys: (u8, u8)) -> Score {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut score = Score::new();
    let mut held: Vec<u8> = Vec::new();
    let span = u64::from(keys.1 - keys.0 + 1);
    for block in 0..600u64 {
        let start = block * u64::from(BLOCK);
        let mut cues = Vec::new();
        for _ in 0..next(3) {
            let at = next(u64::from(BLOCK));
            match next(10) {
                0..=4 if held.len() < 6 => {
                    let key = keys.0 + next(span) as u8;
                    if !held.contains(&key) {
                        held.push(key);
                        cues.push((start + at, Cue::Key { on: true, key, velocity: 40 + next(80) as u8 }));
                    }
                }
                0..=7 if !held.is_empty() => {
                    let key = held.remove(next(held.len() as u64) as usize);
                    cues.push((start + at, Cue::Key { on: false, key, velocity: 0 }));
                }
                _ => {}
            }
        }
        cues.sort_by_key(|c| c.0);
        match next(40) {
            0 => score.push((start, Cue::Knob(TONNETZ_CHORD_PARAM, next(2) as f32))),
            1 => score.push((start, Cue::Knob(TONNETZ_BASS_PARAM, next(3) as f32))),
            2 => score.push((start, Cue::Knob(TONNETZ_VOICING_PARAM, next(2) as f32))),
            _ => {}
        }
        score.extend(cues);
    }
    let end = 600 * u64::from(BLOCK);
    score.extend(held.iter().map(|&key| (end, Cue::Key { on: false, key, velocity: 0 })));
    score
}

/// Stopped for 200 blocks of [`BLOCK`], then playing in laps of 64.
pub(super) const PERFORMANCE_TRANSPORT: Transport = Transport { from: 200 * BLOCK as u64, lap: 64 * BLOCK as u64 };

const WALK: (usize, f32) = (TONNETZ_REPEAT_PARAM, 0.0);
const STAY: (usize, f32) = (TONNETZ_REPEAT_PARAM, 1.0);

/// Knobs set, each a parameter and its value.
type Knobs = &'static [(usize, f32)];

/// Keys as (ms down, ms up, key).
type Notes = &'static [(f64, f64, u8)];

/// Every mode on both repeats, by name: mode, the keys played, knobs.
const MODES: [(&str, f32, (u8, u8), Knobs); 10] = [
    ("simple walk", 0.0, (36, 96), &[WALK]),
    ("simple stay", 0.0, (36, 96), &[STAY]),
    ("layers walk", 1.0, (21, 108), &[WALK]),
    ("layers stay", 1.0, (21, 108), &[STAY, (TONNETZ_CHORD_PARAM, 2.0)]),
    ("pads walk", 2.0, (11, 88), &[WALK, (TONNETZ_LATCH_PARAM, 1.0)]),
    ("pads stay", 2.0, (11, 88), &[STAY]),
    ("grid", 3.0, (24, 100), &[]),
    ("grid latch", 3.0, (24, 100), &[(TONNETZ_LATCH_PARAM, 1.0)]),
    ("stack", 3.0, (24, 100), &[(TONNETZ_KEYS_PARAM, 1.0)]),
    ("stack bass", 3.0, (24, 100), &[(TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_BASS_PARAM, 1.0)]),
];

/// The seeded performance — keys landing anywhere in a block, chords
/// rolled within a few milliseconds, knob turns, plays and laps — sounds
/// note for note and sample for sample the same in blocks of 1, 64, 128,
/// 256 and 512 samples, in every mode. Before, a chord rolled in the zone
/// was taken as one at the first key's moment when both keys fell in one
/// block, and key by key when an edge fell between them; and a lap's
/// restart waited for the block's first key, so a key let go after the
/// wrap in a big block was let go before it. Both now land at their own
/// moment.
#[test]
fn no_block_size_changes_a_note() {
    for (name, mode, keys, params) in MODES {
        let score = performance(keys);
        let finest = play(mode, params, &score, 1, SR, PERFORMANCE_TRANSPORT);
        for block in [64u32, 128, 256, 512] {
            let heard = play(mode, params, &score, block, SR, PERFORMANCE_TRANSPORT);
            let first = heard.iter().zip(&finest).position(|(a, b)| a != b);
            assert!(
                first.is_none() && heard.len() == finest.len(),
                "{name}, blocks of {block}: first apart at {first:?}: {:?}",
                first.map(|i| (heard[i], finest[i]))
            );
        }
    }
}

fn ms(sr: f32, ms: f64) -> u64 {
    (ms / 1000.0 * f64::from(sr)).round() as u64
}

/// Keys as (ms down, ms up, key), in time order.
fn gesture(sr: f32, notes: &[(f64, f64, u8)]) -> Score {
    let mut score: Score = notes
        .iter()
        .flat_map(|&(down, up, key)| {
            [
                (ms(sr, down), Cue::Key { on: true, key, velocity: 100 }),
                (ms(sr, up), Cue::Key { on: false, key, velocity: 0 }),
            ]
        })
        .collect();
    // Ups before downs at one sample, as a hand lifting and striking.
    score.sort_by_key(|c| (c.0, matches!(c.1, Cue::Key { on: true, .. })));
    score
}

/// What sounds just before each of `times`.
fn sounding_at(heard: &Heard, times: &[u64]) -> Vec<Vec<u8>> {
    times
        .iter()
        .map(|&t| {
            let mut held = [false; 128];
            for &(_, status, note, _) in heard.iter().filter(|e| e.0 < t) {
                held[usize::from(note)] = status == 0x90;
            }
            (0..128u8).filter(|&n| held[usize::from(n)]).collect()
        })
        .collect()
}

/// What sounds at each moment of `notes` that something changes, a hair
/// before the next — the chord each press left.
fn chords(mode: f32, params: &[(usize, f32)], notes: &[(f64, f64, u8)], block: u32, sr: f32) -> Vec<Vec<u8>> {
    let score = gesture(sr, notes);
    let heard = play(mode, params, &score, block, sr, STOPPED);
    let mut times: Vec<u64> = score.iter().map(|c| c.0).collect();
    times.push(times.last().copied().unwrap_or(0) + ms(sr, 100.0));
    times.dedup();
    sounding_at(&heard, &times[1..])
}

/// Hands a player makes, in each mode: chords rolled into the zone a few
/// milliseconds apart, a key tapped fast over another held, a move under
/// a held one, pads rolled into a triad — each sounds the same chords at
/// 44.1, 48 and 96 kHz in blocks of 64 to 1024.
#[test]
fn no_rate_or_block_changes_a_chord() {
    let gestures: [(&str, f32, Notes); 9] = [
        ("simple: A2 C3 rolled in 10 ms", 0.0, &[(10.0, 300.0, 45), (20.0, 300.0, 48)]),
        ("simple: A2 C3 E3 rolled", 0.0, &[(10.0, 300.0, 45), (15.0, 300.0, 48), (22.0, 300.0, 52)]),
        ("layers: A2 C2 E2 rolled", 1.0, &[(10.0, 300.0, 45), (15.0, 300.0, 36), (22.0, 300.0, 40)]),
        ("layers: C2 tapped twice over E2", 1.0, &[(10.0, 400.0, 40), (15.0, 18.0, 36), (25.0, 28.0, 36)]),
        ("layers: a move 5 ms after C2", 1.0, &[(10.0, 100.0, 36), (15.0, 100.0, 55)]),
        ("layers: E3 twice under G3", 1.0, &[(10.0, 400.0, 55), (50.0, 80.0, 52), (100.0, 130.0, 52)]),
        ("pads: a triad rolled", 2.0, &[(10.0, 300.0, 11), (18.0, 300.0, 12), (26.0, 300.0, 21)]),
        ("pads: up the rows and back", 2.0, &[(10.0, 50.0, 11), (60.0, 100.0, 21), (110.0, 150.0, 31), (160.0, 200.0, 11)]),
        ("grid: legato over a held key", 3.0, &[(10.0, 300.0, 65), (20.0, 200.0, 67), (40.0, 60.0, 64)]),
    ];
    for (name, mode, notes) in gestures {
        for repeat in [WALK, STAY] {
            let want = chords(mode, &[repeat], notes, 64, 48_000.0);
            for sr in [44_100.0f32, 48_000.0, 96_000.0] {
                for block in [64u32, 128, 512, 1024] {
                    let got = chords(mode, &[repeat], notes, block, sr);
                    assert_eq!(got, want, "{name}, repeat {}, {sr} Hz, blocks of {block}", repeat.1);
                }
            }
        }
    }
}

/// `key` tapped `n` times `gap` ms apart, each held half the gap, after
/// `under` went down and stayed.
fn taps(key: u8, n: usize, gap: f64, under: Option<u8>) -> Vec<(f64, f64, u8)> {
    let first = 200.0;
    let mut notes: Vec<(f64, f64, u8)> = under.map(|k| (10.0, first + gap * n as f64 + 50.0, k)).into_iter().collect();
    notes.extend((0..n).map(|i| {
        let down = first + gap * i as f64;
        (down, down + (gap / 2.0).max(0.5), key)
    }));
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    notes
}

/// The sweep: every kind of key in every mode tapped four times at gaps
/// from 1 ms to half a second, alone and over another key held, in blocks
/// of 64 to 1024 — the chords the taps play are the same at every gap and
/// every block, so no tap is ever merged into the one before by timing;
/// only a lone start key let go inside its catch is shorter, its root and
/// fifth without the third still to come. On stay every tap of a key
/// plays the same notes.
#[test]
fn a_key_tapped_again_is_its_own_press_at_any_gap() {
    // (mode, key, a key held under it, what the key is)
    let keys: [(f32, u8, Option<u8>, &str); 14] = [
        (0.0, 48, None, "a simple zone key"),
        (0.0, 48, Some(45), "a simple zone key over another"),
        (0.0, 64, None, "a simple move: L"),
        (0.0, 67, None, "a simple move: up a 5th"),
        (0.0, 67, Some(45), "a simple move over a zone key"),
        (1.0, 36, None, "a layers zone key"),
        (1.0, 36, Some(40), "a layers zone key over another"),
        (1.0, 55, None, "a single move"),
        (1.0, 61, None, "a two-step move"),
        (1.0, 79, Some(36), "a V7 over a zone key"),
        (1.0, 91, None, "a coloured move"),
        (2.0, 11, None, "a pad"),
        (2.0, 21, Some(12), "a pad over another"),
        (3.0, 65, None, "a grid key"),
    ];
    for (mode, key, under, what) in keys {
        for repeat in [WALK, STAY] {
            let want = chords(mode, &[repeat], &taps(key, 4, 500.0, under), 512, SR);
            let presses: Vec<&Vec<u8>> = want.iter().skip(usize::from(under.is_some())).step_by(2).take(4).collect();
            if repeat == STAY || mode == 3.0 {
                assert!(presses.windows(2).all(|w| w[0] == w[1]), "{what}: every tap the same on stay: {presses:?}");
            }
            for gap in [1.0, 10.0, 29.0, 31.0, 100.0] {
                for block in [64u32, 128, 512, 1024] {
                    let got = chords(mode, &[repeat], &taps(key, 4, gap, under), block, SR);
                    let say = format!("{what}, repeat {}, {gap} ms apart, blocks of {block}: {got:?} {want:?}", repeat.1);
                    if gap / 2.0 > crate::midi_fx::CATCH_MS {
                        assert_eq!(got, want, "{say}");
                    } else {
                        // A lone zone key let go before its catch ran out
                        // never heard its third: what it sounded is still
                        // the chord's, and nothing else.
                        assert_eq!(got.len(), want.len(), "{say}");
                        assert!(got.iter().zip(&want).all(|(g, w)| g.iter().all(|n| w.contains(n))), "{say}");
                    }
                }
            }
        }
    }
}

/// The notes sounding after each of `keys` is tapped in turn.
fn tapped(mode: f32, params: &[(usize, f32)], keys: &[u8]) -> Vec<Vec<u8>> {
    let notes: Vec<(f64, f64, u8)> =
        keys.iter().enumerate().map(|(i, &k)| (10.0 + 100.0 * i as f64, 60.0 + 100.0 * i as f64, k)).collect();
    chords(mode, params, &notes, BLOCK, SR).into_iter().step_by(2).collect()
}

fn pcs(notes: &[u8]) -> u16 {
    super::tests::pcs(notes)
}

/// Stay: a move struck again plays the chord it took you to, the same
/// notes struck again — in the simple layout from any octave, since every
/// octave plays the same moves; only another key moves on. Walk goes on
/// from there, the way the keys always went.
#[test]
fn stay_plays_the_same_move_again() {
    // Up a fifth, four times: G G G G on stay, G D A E on walk.
    let stay = tapped(0.0, &[STAY], &[67, 67, 79, 67]);
    assert!(stay.iter().all(|c| *c == stay[0]), "{stay:?}");
    assert_eq!(pcs(&stay[0]), Triad::new(7, false).mask());
    let walk = tapped(0.0, &[WALK], &[67, 67, 79, 67]);
    let roots: Vec<u16> = [7, 2, 9, 4].map(|r| Triad::new(r, false).mask()).to_vec();
    assert_eq!(walk.iter().map(|c| pcs(c)).collect::<Vec<_>>(), roots, "walk keeps going");
    // Another key moves on, and the first again moves from there.
    let moved = tapped(0.0, &[STAY], &[67, 64, 67]);
    assert_eq!(moved.iter().map(|c| pcs(c)).collect::<Vec<_>>(), [Triad::new(7, false), Triad::new(11, true), Triad::new(6, true)].map(|t| t.mask()));
    // Struck again: every note of it, at the new key's velocity.
    let mut d = Tonnetz::new();
    d.init(f64::from(SR), BLOCK as usize);
    d.set_parameter(TONNETZ_MODE_PARAM, 1.0);
    let mut out = Vec::with_capacity(64);
    let ctx = MidiFxContext::bare(SR, BLOCK);
    let ev = |status: u8, velocity: u8| MidiEvent { sample_offset: 0, status, data1: 55, data2: velocity };
    d.process(&[ev(0x90, 100), ev(0x80, 0)], &mut out, &ctx);
    out.clear();
    d.process(&[ev(0x90, 33)], &mut out, &ctx);
    let ons: Vec<u8> = out.iter().filter(|e| e.status & 0xF0 == 0x90).map(|e| e.data2).collect();
    assert_eq!(ons, [33, 33, 33], "the G struck again, softer");
}

/// On stay the voicing keys change how the chord sounds, not where it is:
/// a move struck again after an octave up plays its chord an octave up.
/// Back still steps further back and the cycles still go round, since
/// that is what they are for. A play or a lap starts from the start chord,
/// so the first move moves from there.
#[test]
fn stay_keeps_what_each_key_is_for() {
    const G3: u8 = 55;
    const OCTAVE_UP: u8 = 98;
    const BACK: u8 = 105;
    const OCT: u8 = 78;
    let up = tapped(1.0, &[STAY], &[G3, OCTAVE_UP, G3]);
    assert_eq!(up[2].iter().map(|n| n - 12).collect::<Vec<_>>(), up[0], "G again, an octave up");
    let back = tapped(1.0, &[STAY], &[G3, 52, 57, BACK, BACK]);
    assert_eq!(pcs(&back[4]), Triad::new(7, false).mask(), "back twice: from D past Bm to G");
    let round = tapped(1.0, &[STAY], &[OCT, OCT]);
    assert_ne!(round[0], round[1], "the octatonic key goes on round");
    // A lap between two Gs: the second walks from the start chord again.
    let score = gesture(SR, &[(10.0, 50.0, G3), (110.0, 150.0, 52), (210.0, 250.0, 52)]);
    let lap = Transport { from: 0, lap: ms(SR, 200.0) / u64::from(BLOCK) * u64::from(BLOCK) };
    let heard = play(1.0, &[STAY], &score, BLOCK, SR, lap);
    let after = sounding_at(&heard, &[ms(SR, 240.0)]);
    assert_eq!(pcs(&after[0]), Triad::new(4, true).mask(), "after the lap E3 is L from C: Em, not Bm again");
}

/// A pad struck with every pad up is the same note every time on stay —
/// the octave from middle C — wherever the pads played before. On walk it
/// is led from the hand, as it always was: after climbing the rows, C is
/// the C an octave up.
#[test]
fn a_pad_struck_fresh_is_always_the_same_note() {
    let climb = [11, 21, 31, 41, 11];
    let stay = tapped(2.0, &[STAY], &climb);
    assert_eq!(stay[0], [60]);
    assert_eq!(stay[4], [60], "C is middle C again: {stay:?}");
    assert_eq!([stay[1][0], stay[2][0], stay[3][0]], [64, 68, 60], "each fresh pad from middle C");
    let walk = tapped(2.0, &[WALK], &climb);
    assert_eq!(walk[4], [72], "walk leads from the hand: {walk:?}");
    // Pads added while one is held are still led from it.
    let roll = chords(2.0, &[STAY], &[(10.0, 300.0, 11), (50.0, 300.0, 12), (90.0, 300.0, 21)], BLOCK, SR);
    assert_eq!(roll[1], [55, 60], "G joins under the C");
    assert_eq!(pcs(&roll[2]), Triad::C.mask());
}

/// A device saved before the repeat knob — with ten knobs, twelve or
/// thirteen — opens walking, with every knob it lacked at its default; a
/// device saved with the knob keeps it.
#[test]
fn a_session_from_before_the_knob_walks() {
    for saved in [10, 12, 13] {
        let mut params: Vec<f32> = TONNETZ_PARAMS[..saved].iter().map(|p| p.default).collect();
        params[TONNETZ_START_PARAM] = 7.0;
        complete_saved(&mut params);
        assert_eq!(params.len(), TONNETZ_PARAMS.len());
        assert_eq!(params[TONNETZ_REPEAT_PARAM], 0.0, "{saved} knobs: walk");
        assert_eq!(params[TONNETZ_START_PARAM], 7.0, "what was saved stays");
        for i in saved..TONNETZ_REPEAT_PARAM {
            assert_eq!(params[i], TONNETZ_PARAMS[i].default);
        }
    }
    let mut now: Vec<f32> = TONNETZ_PARAMS.iter().map(|p| p.default).collect();
    complete_saved(&mut now);
    assert_eq!(now[TONNETZ_REPEAT_PARAM], 1.0, "a new device stays");
}

/// The pitches struck in `heard`, and what sounds once it is over.
fn struck_and_left(heard: &Heard) -> (Vec<u8>, Vec<u8>) {
    let struck = heard.iter().filter(|e| e.1 == 0x90).map(|e| e.2).collect();
    let end = heard.iter().map(|e| e.0).max().unwrap_or(0) + 1;
    (struck, sounding_at(heard, &[end]).remove(0))
}

/// A minor chord rolled into the start zone — its keys 1 to 29 ms apart,
/// at any block size, the chord knob on triad or 7th — never sounds a note
/// that is not in the chord it ends on: the first key's root and fifth
/// sound at once, the third waits for the second key. Nothing hangs.
#[test]
fn a_rolled_chord_never_sounds_a_wrong_note() {
    // (mode, the keys rolled, lowest first in time)
    let rolls: [(f32, &[u8]); 4] =
        [(0.0, &[45, 48]), (0.0, &[45, 48, 52]), (1.0, &[45, 36]), (1.0, &[45, 36, 40])];
    for (mode, keys) in rolls {
        for chord in [0.0, 1.0] {
            for gap in [1.0, 5.0, 10.0, 19.0, 29.0] {
                for block in [64u32, 128, 256, 512, 1024] {
                    let notes: Vec<(f64, f64, u8)> =
                        keys.iter().enumerate().map(|(i, &k)| (10.1 + gap * i as f64, 300.0, k)).collect();
                    let score = gesture(SR, &notes);
                    let knobs = [(TONNETZ_CHORD_PARAM, chord)];
                    let heard = play(mode, &knobs, &score, block, SR, STOPPED);
                    let at_rest = sounding_at(&heard, &[ms(SR, 200.0)]).remove(0);
                    let (struck, left) = struck_and_left(&heard);
                    let say = format!("mode {mode} {keys:?} {gap} ms, chord {chord}, blocks of {block}");
                    assert!(struck.iter().all(|n| at_rest.contains(n)), "{say}: struck {struck:?}, chord {at_rest:?}");
                    assert_eq!(pcs(&at_rest) & 1 << 1, 0, "{say}: no C# of A major: {at_rest:?}");
                    assert!(left.is_empty(), "{say}: left hanging {left:?}");
                }
            }
        }
    }
}

/// A lone start key's major third lands exactly the catch after the key,
/// whatever the block size: at its own sample, inside the block that
/// holds it. With latch on and the key let go first, it still comes, and
/// the chord rings on.
#[test]
fn a_lone_key_s_third_lands_at_the_end_of_the_catch() {
    let catch = catch_samples(f64::from(SR));
    for block in [64u32, 100, 128, 512, 1024] {
        for at in [480u64, 1000, 4093] {
            let score: Score = vec![
                (at, Cue::Key { on: true, key: 36, velocity: 90 }),
                (at + 9000, Cue::Key { on: false, key: 36, velocity: 0 }),
            ];
            let heard = play(1.0, &[], &score, block, SR, STOPPED);
            let thirds: Vec<u64> = heard.iter().filter(|e| e.1 == 0x90 && e.2 % 12 == 4).map(|e| e.0).collect();
            assert_eq!(thirds, [at + catch], "blocks of {block}, key at {at}");
            let first: Vec<u8> = heard.iter().filter(|e| e.1 == 0x90 && e.0 == at).map(|e| e.2 % 12).collect();
            assert_eq!(pcs_of(&first), 1 << 0 | 1 << 7, "the root and fifth at once");
        }
        let score: Score =
            vec![(500, Cue::Key { on: true, key: 36, velocity: 90 }), (700, Cue::Key { on: false, key: 36, velocity: 0 })];
        let heard = play(1.0, &[(TONNETZ_LATCH_PARAM, 1.0)], &score, block, SR, STOPPED);
        let rings = sounding_at(&heard, &[3000]).remove(0);
        assert_eq!(pcs(&rings), Triad::C.mask(), "latched, the third still comes: {rings:?}");
    }
    // A lap going round inside the catch: nothing hangs, the walk starts
    // again from the start chord.
    let score: Score = vec![
        (500, Cue::Key { on: true, key: 40, velocity: 90 }),
        (5000, Cue::Key { on: false, key: 40, velocity: 0 }),
    ];
    for block in [64u32, 512] {
        let heard = play(1.0, &[], &score, block, SR, Transport { from: 0, lap: 1024 });
        let (struck, left) = struck_and_left(&heard);
        assert!(left.is_empty(), "blocks of {block}: {left:?}");
        assert!(struck.iter().all(|n| [4, 7, 11, 0].contains(&(n % 12))), "only E's and C's notes: {struck:?}");
    }
}

fn pcs_of(classes: &[u8]) -> u16 {
    classes.iter().fold(0, |m, &pc| m | 1 << pc)
}
