//! The layers and the pads: what each octave does, the pad grid, and that
//! no key in either mode ever leaves a note hanging.

use super::lattice::Triad;
use super::layers::{key_to, Layer, SINGLE, TWO_STEP};
use super::pads::Grid;
use super::tests::{off, on, pcs, Rig, BLOCK, SR};
use super::*;

const START: u8 = 36;
const SINGLE_C: u8 = 48;
const TWO_C: u8 = 60;
const NAMED_C: u8 = 72;
const COLOUR_C: u8 = 84;
const VOICE_C: u8 = 96;

fn layers() -> Rig {
    Rig::with(&[(TONNETZ_MODE_PARAM, 1.0)])
}

fn pads(grid: Grid) -> Rig {
    Rig::with(&[(TONNETZ_MODE_PARAM, 2.0), (TONNETZ_PADS_PARAM, f32::from(grid.index()))])
}

fn t(root: u8, minor: bool) -> Triad {
    Triad::new(root, minor)
}

/// The single and two-step octaves together reach all 24 chords from
/// every chord, none twice, and every two-step flip lands back where it
/// came from when pressed again there.
#[test]
fn single_and_two_step_cover_every_chord() {
    for from in (0..24u8).map(Triad::from_index) {
        let mut reached: Vec<Triad> = SINGLE.iter().chain(&TWO_STEP).filter_map(|k| k.lands(from, Triad::C).map(|(t, _)| t)).collect();
        reached.sort_by_key(|t| t.index());
        reached.dedup();
        assert_eq!(reached.len(), 24, "from {from:?}");
        for k in &TWO_STEP {
            if let layers::Action::Go(mv @ walk::Move::Flip(_), _) = k.action {
                assert_eq!(mv.apply(mv.apply(from)), from, "{} from {from:?}", k.tag);
            }
        }
    }
}

/// Each octave of the layers plays its own job, by the table: from C and
/// from Am.
#[test]
fn each_layer_plays_its_table() {
    let cases: [(u8, Triad, Triad, &str); 12] = [
        (SINGLE_C + 4, t(0, false), t(4, true), "C3 octave E is L"),
        (SINGLE_C + 9, t(9, true), t(0, false), "R from Am"),
        (TWO_C + 2, t(0, false), t(2, false), "two-step D: up a whole step"),
        (TWO_C, t(0, false), t(6, true), "two-step C: the far flip"),
        (TWO_C + 9, t(9, true), t(7, false), "RLR from Am"),
        (NAMED_C + 7, t(9, true), t(4, false), "V7 of Am is E7"),
        (NAMED_C + 1, t(0, false), t(1, false), "the tritone sub of C"),
        (NAMED_C + 5, t(0, false), t(5, true), "the borrowed iv"),
        (NAMED_C + 10, t(0, false), t(10, false), "the backdoor bVII7"),
        (COLOUR_C + 7, t(0, true), t(7, false), "Cm to G7: the third made major"),
        (COLOUR_C + 4, t(0, false), t(4, true), "L with colour: Em7"),
        (NAMED_C + 8, t(9, true), t(5, true), "bVI of Am keeps minor: Fm"),
    ];
    for (key, from, to, why) in cases {
        let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0), (TONNETZ_START_PARAM, f32::from(from.index()))]);
        rig.press(key);
        assert_eq!(rig.d.walk().chord, to, "{why}");
        // The panel finds the key back from the move, for its words.
        let found = key_to(Layer::of_key(key), from, to, from).expect(why);
        assert!(found <= key % 12, "{why}: the first key that lands there");
    }
}

/// What the colours sound: G7 from Cm holds B and F; an add9 holds the
/// ninth; a sus4 holds the fourth and no third.
#[test]
fn colours_sound_their_notes() {
    let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, 1.0), (TONNETZ_START_PARAM, 1.0)]);
    let g7 = rig.press(COLOUR_C + 7);
    assert_eq!(pcs(&g7), 1 << 7 | 1 << 11 | 1 << 2 | 1 << 5, "G7: {g7:?}");
    rig.release(COLOUR_C + 7);
    let mut rig = layers();
    let add9 = rig.press(COLOUR_C);
    assert_eq!(pcs(&add9), Triad::C.mask() | 1 << 2, "Cadd9: {add9:?}");
    rig.release(COLOUR_C);
    let sus = rig.press(COLOUR_C + 10);
    // Up a major third: E, as Esus4 — E A B.
    assert_eq!(pcs(&sus), 1 << 4 | 1 << 9 | 1 << 11, "Esus4: {sus:?}");
    assert_eq!(rig.d.walk().chord, t(4, false), "the move after is walked from E");
}

/// The named cycles go all the way round: eight octatonic steps and six
/// hexatonic ones come home.
#[test]
fn the_named_cycles_come_round() {
    for (key, steps) in [(NAMED_C + 6, 8), (NAMED_C + 11, 6)] {
        let mut rig = layers();
        for _ in 0..steps {
            rig.tap(key);
        }
        assert_eq!(rig.d.walk().chord, Triad::C, "key {key}");
    }
}

/// A bass key alone sounds its note under the range; under a chord it is
/// the chord's bass, a slash chord; let go, the bass goes and the chord
/// stays.
#[test]
fn the_bass_layer_puts_a_note_under_the_chord() {
    let mut rig = layers();
    let alone = rig.press(28);
    assert_eq!(alone.len(), 1, "one note: {alone:?}");
    assert_eq!(alone[0] % 12, 4, "E under the range");
    assert!(alone[0] < 53);
    rig.press(SINGLE_C);
    let slash = rig.ears.sounding();
    assert_eq!(slash[0] % 12, 4, "C/E: {slash:?}");
    assert_eq!(pcs(&slash[1..]), Triad::C.mask());
    rig.release(28);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::C.mask(), "the chord stays");
    assert!(rig.ears.sounding().iter().all(|&n| n >= 53));
    rig.release(SINGLE_C);
    assert!(rig.ears.sounding().is_empty());
}

/// The voicing keys: up an octave moves the chord twelve up; an
/// inversion moves the bottom note to the top; back walks the trail
/// back; their offs are eaten; C8 lets everything go.
#[test]
fn the_voicing_keys_reshape_what_sounds() {
    let mut rig = layers();
    let c = rig.press(SINGLE_C);
    let up = rig.press(VOICE_C + 2);
    assert_eq!(up, c.iter().map(|n| n + 12).collect::<Vec<_>>(), "up an octave");
    assert!(rig.release(VOICE_C + 2) == up, "the voicing key's off is eaten");
    let inv = rig.press(VOICE_C + 3);
    assert_eq!(inv[inv.len() - 1], up[0] + 12, "the lowest went to the top: {inv:?}");
    rig.release(VOICE_C + 3);
    rig.release(SINGLE_C);
    rig.tap(SINGLE_C + 9);
    assert_eq!(rig.d.walk().chord, t(9, true));
    rig.press(VOICE_C + 9);
    assert_eq!(rig.d.walk().chord, Triad::C, "back to C");
    assert!(rig.d.walk().trail().is_empty(), "off the trail, not onto it");
    rig.press(108);
    assert!(rig.ears.sounding().is_empty(), "C8 lets everything go");
    // A play start puts the octave back.
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    ctx.playing = true;
    rig.block(&[off(0, VOICE_C + 9), off(0, 108)]);
    rig.block_in(&[on(0, SINGLE_C)], &ctx);
    assert_eq!(rig.ears.sounding(), c, "the octave reset where play began");
}

/// The panel is told the layer of moves the last move key was on; a bass,
/// start or voicing key leaves it where it was.
#[test]
fn only_move_keys_change_the_layer_shown() {
    let mut rig = layers();
    rig.tap(NAMED_C + 7);
    assert_eq!(Played::from_word(rig.d.walk_word()).layer, Layer::Named);
    for key in [28, START + 2, VOICE_C + 2] {
        rig.tap(key);
        assert_eq!(Played::from_word(rig.d.walk_word()).layer, Layer::Named, "key {key}");
    }
    rig.tap(TWO_C + 1);
    assert_eq!(Played::from_word(rig.d.walk_word()).layer, Layer::TwoStep);
}

/// Two bass keys held: the newest sounds, and letting it go brings back
/// the one still held, a mono synth's last-note rule.
#[test]
fn the_newest_bass_key_is_heard() {
    let mut rig = layers();
    rig.press(SINGLE_C);
    rig.press(28);
    rig.press(31);
    assert_eq!(rig.ears.sounding()[0] % 12, 7, "G, the newest: {:?}", rig.ears.sounding());
    rig.release(31);
    assert_eq!(rig.ears.sounding()[0] % 12, 4, "back to E: {:?}", rig.ears.sounding());
    rig.release(28);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::C.mask(), "the chord alone");
}

/// Words that hold from either quality: the two-step flips name a
/// distance, not a way; the named mediants and iv are numbered in the
/// chord's case.
#[test]
fn the_words_fit_the_chord() {
    use super::layers::key_words;
    assert_eq!(key_words(Layer::TwoStep, 3, t(0, true)).1, "a minor 3rd, flipped");
    assert_eq!(key_words(Layer::Named, 3, t(0, false)).0, "bIII");
    assert_eq!(key_words(Layer::Named, 3, t(0, true)).0, "biii");
    assert_eq!(key_words(Layer::Named, 9, t(0, true)).0, "vi");
    assert_eq!(key_words(Layer::Named, 5, t(0, true)).1, "the iv");
    assert_eq!(key_words(Layer::Named, 5, t(0, false)).1, "the borrowed iv");
}

/// Which note is which pad: the Launchpad's rows of ten from 11, rows of
/// four from the first note, and notes off the grid.
#[test]
fn notes_map_to_pads() {
    assert_eq!(Grid::Launchpad.pad_of(11, 36), Some((0, 0)));
    assert_eq!(Grid::Launchpad.pad_of(88, 36), Some((7, 7)));
    assert_eq!(Grid::Launchpad.pad_of(19, 36), None, "the side button");
    assert_eq!(Grid::Four.pad_of(41, 36), Some((1, 1)));
    assert_eq!(Grid::Four.pad_of(52, 36), None, "past the fourth row");
    assert_eq!(Grid::FourByEight.pad_of(36 + 8 * 3 + 7, 36), Some((7, 3)));
    for grid in [Grid::Four, Grid::FourByEight, Grid::Eight, Grid::Launchpad] {
        let (cols, rows) = grid.size();
        for r in 0..rows {
            for c in 0..cols {
                let note = grid.note_of((c, r), 36).unwrap();
                assert_eq!(grid.pad_of(note, 36), Some((c, r)), "{grid:?}");
            }
        }
    }
    assert_eq!(Grid::Eight.with_stride(10), Some(Grid::Launchpad));
    assert_eq!(Grid::FourByEight.with_stride(8), Some(Grid::FourByEight));
    assert_eq!(Grid::Four.with_stride(7), None);
}

/// Three pads that touch sound a triad and walk the lattice to it: the L
/// is major, the other half of the square minor; a pad let go takes only
/// its own note; a pad off the grid plays as itself.
#[test]
fn three_pads_make_a_triad() {
    let mut rig = pads(Grid::Launchpad);
    rig.press(11);
    rig.press(12);
    let c = rig.press(21);
    assert_eq!(pcs(&c), Triad::C.mask(), "C, G and E: {c:?}");
    assert_eq!(rig.d.walk().chord, Triad::C);
    let em = rig.press(22);
    rig.release(11);
    let after = rig.ears.sounding();
    assert_eq!(pcs(&after), t(4, true).mask(), "E B G: Em");
    assert!(after.iter().all(|n| em.contains(n)), "no voice moved when C let go: {em:?} {after:?}");
    assert_eq!(rig.d.walk().chord, t(4, true), "the pad that completed Em walked there");
    for k in [12, 21, 22] {
        rig.release(k);
    }
    assert!(rig.ears.sounding().is_empty());
    let out = rig.block(&[on(0, 100)]);
    assert!(out.iter().any(|e| e.data1 == 100), "a note off the grid passes");
}

/// The arrows scroll the grid, a fifth across and a major third up, and
/// a play start puts it back.
#[test]
fn the_arrows_scroll_the_grid() {
    let mut rig = pads(Grid::Launchpad);
    let cc = |n: u8| MidiEvent { sample_offset: 0, status: 0xB0, data1: n, data2: 127 };
    let out = rig.block(&[cc(94)]);
    assert!(out.is_empty(), "the arrow is taken");
    assert_eq!(pcs(&rig.tap(11)), 1 << 7, "right: the corner plays G");
    rig.block(&[cc(91)]);
    assert_eq!(pcs(&rig.tap(11)), 1 << 11, "and up: B");
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    ctx.playing = true;
    rig.block_in(&[on(0, 11)], &ctx);
    assert_eq!(pcs(&rig.ears.sounding()), 1, "back to C where play began");
    // On any other grid those numbers are the reverb and chorus sends.
    let mut rig = pads(Grid::Eight);
    let out = rig.block(&[cc(94)]);
    assert_eq!(out.len(), 1, "the send passes");
    assert_eq!(pcs(&rig.tap(36)), 1, "and the grid did not move");
}

/// No path leaves a note hanging, in the layers and on the pads: the
/// keys up, a flush, a cue, the mode switched under held keys, latch off,
/// and C8 — every pitch the instrument was given is closed, and the
/// keys' own offs arriving later close nothing new.
#[test]
fn no_path_leaves_a_note_on_in_either_mode() {
    let holds: [(f32, &[u8]); 3] = [(1.0, &[28, SINGLE_C, COLOUR_C + 7, VOICE_C + 2]), (1.0, &[START, START + 3, NAMED_C + 1]), (2.0, &[11, 12, 21, 22])];
    for latch in [0.0, 1.0] {
        for (mode, keys) in holds {
            let paths: [&dyn Fn(&mut Rig); 5] = [
                &|r| {
                    for &k in keys {
                        r.release(k);
                    }
                    if r.d.latched() {
                        r.cue(MidiFxCue::Silence);
                    }
                },
                &|r| r.flush(),
                &|r| r.cue(MidiFxCue::Home),
                &|r| {
                    r.d.set_parameter(TONNETZ_MODE_PARAM, if mode == 1.0 { 2.0 } else { 0.0 });
                    r.block(&[]);
                },
                &|r| {
                    r.d.set_parameter(TONNETZ_LATCH_PARAM, 0.0);
                    for &k in keys {
                        r.release(k);
                    }
                },
            ];
            for (i, path) in paths.iter().enumerate() {
                let mut rig = Rig::with(&[(TONNETZ_MODE_PARAM, mode), (TONNETZ_LATCH_PARAM, latch), (TONNETZ_BASS_PARAM, 1.0)]);
                for &k in keys {
                    rig.press(k);
                }
                for (p, v) in [(TONNETZ_LOW_PARAM, 45.0), (TONNETZ_SEVENTHS_PARAM, 1.0), (TONNETZ_VOICING_PARAM, 1.0)] {
                    rig.d.set_parameter(p, v);
                    rig.block(&[]);
                }
                assert!(!rig.ears.sounding().is_empty(), "mode {mode}: nothing sounded");
                path(&mut rig);
                assert!(rig.ears.sounding().is_empty(), "path {i}, mode {mode}, latch {latch}: {:?} hangs", rig.ears.sounding());
                let offs: Vec<MidiEvent> = keys.iter().map(|&k| off(0, k)).collect();
                rig.block(&offs);
                assert!(rig.ears.sounding().is_empty());
            }
        }
    }
    // A chord kept by the voicing keys' latch, with no key down, at a play
    // start, a loop's wrap and a clip's start: home puts that latch back,
    // so the chord goes rather than hanging.
    for at in ["play", "wrap", "clip"] {
        let mut rig = layers();
        let mut ctx = MidiFxContext::bare(SR, BLOCK);
        if at != "play" {
            ctx.playing = true;
            ctx.first_tick = 960;
            rig.block_in(&[], &ctx);
        }
        rig.block_in(&[on(0, VOICE_C + 8), off(1, VOICE_C + 8), on(2, SINGLE_C), off(3, SINGLE_C)], &ctx);
        assert!(!rig.ears.sounding().is_empty(), "{at}: the latch kept nothing");
        match at {
            "play" => ctx.playing = true,
            "wrap" => ctx.first_tick = 0,
            _ => {
                ctx.first_tick = 1200;
                ctx.clip_start = Some(10);
            }
        }
        rig.block_in(&[], &ctx);
        assert!(rig.ears.sounding().is_empty(), "{at}: {:?} hangs", rig.ears.sounding());
    }
    // C8 in the middle of everything.
    let mut rig = layers();
    for k in [28, SINGLE_C, TWO_C + 2] {
        rig.press(k);
    }
    rig.press(108);
    assert!(rig.ears.sounding().is_empty(), "C8 hangs {:?}", rig.ears.sounding());
}

/// Nothing the layers or the pads do on the audio thread reaches the
/// allocator.
#[test]
fn the_layers_and_pads_never_allocate() {
    for mode in [1.0, 2.0] {
        let mut d = Tonnetz::new();
        d.set_parameter(TONNETZ_MODE_PARAM, mode);
        let mut out = Vec::with_capacity(256);
        let ctx = MidiFxContext::bare(SR, BLOCK);
        let cc = MidiEvent { sample_offset: 3, status: 0xB0, data1: 94, data2: 127 };
        let blocks: [&[MidiEvent]; 4] = [
            &[on(0, 28), on(0, 11), on(1, 12), on(2, 21), on(3, 48)],
            &[cc, on(4, 84 + 7), on(4, 96 + 3), off(5, 28), on(6, 22)],
            &[off(0, 11), off(0, 48), on(0, 72 + 6), on(1, 105), on(2, 60)],
            &[off(0, 12), off(0, 21), off(0, 22), off(0, 91), off(0, 99), off(0, 78), off(0, 105), off(0, 60), on(0, 108)],
        ];
        let n = crate::alloc_count::allocations_during(|| {
            for block in blocks {
                out.clear();
                d.process(block, &mut out, &ctx);
                let _ = (d.walk_word(), d.hand_keys());
            }
            d.flush(&mut out);
        });
        assert_eq!(n, 0, "mode {mode} reached the allocator");
    }
}
