use super::lattice::{pitch_at, Cell, Triad};
use super::voice::{lead, movement, Spread, Voicing};
use super::walk::{key_between, Move, Walk, MAX_TRAIL, WALK_KEYS};
use super::*;

pub(super) const SR: f32 = 48_000.0;
pub(super) const BLOCK: u32 = 512;

pub(super) fn on(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x90, data1: note, data2: 100 }
}
pub(super) fn off(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x80, data1: note, data2: 0 }
}

/// What the instrument would be holding: every on and off the device has
/// sent, counted per pitch. A pitch is never struck twice without an off
/// between, so the count is 0 or 1.
pub(super) struct Ears {
    held: [i32; 128],
}

impl Default for Ears {
    fn default() -> Self {
        Self { held: [0; 128] }
    }
}

impl Ears {
    fn hear(&mut self, out: &[MidiEvent]) {
        for ev in out {
            let pitch = usize::from(ev.data1);
            if is_on(ev) {
                self.held[pitch] += 1;
                assert!(self.held[pitch] <= 1, "pitch {pitch} struck twice without an off");
            } else if is_off(ev) {
                self.held[pitch] = (self.held[pitch] - 1).max(0);
            }
        }
    }

    pub(super) fn sounding(&self) -> Vec<u8> {
        (0..128u8).filter(|&p| self.held[usize::from(p)] > 0).collect()
    }
}

pub(super) struct Rig {
    pub(super) d: Tonnetz,
    pub(super) ears: Ears,
    out: Vec<MidiEvent>,
}

impl Rig {
    fn new() -> Self {
        Self::with(&[])
    }

    pub(super) fn with(params: &[(usize, f32)]) -> Self {
        let mut d = Tonnetz::new();
        d.init(f64::from(SR), BLOCK as usize);
        // These are the simple layout's tests: new devices default to the
        // layers (see `tests_layers`).
        d.set_parameter(TONNETZ_MODE_PARAM, 0.0);
        for &(p, v) in params {
            d.set_parameter(p, v);
        }
        Self { d, ears: Ears::default(), out: Vec::with_capacity(256) }
    }

    pub(super) fn block(&mut self, input: &[MidiEvent]) -> Vec<MidiEvent> {
        self.block_in(input, &MidiFxContext::bare(SR, BLOCK))
    }

    pub(super) fn block_in(&mut self, input: &[MidiEvent], ctx: &MidiFxContext) -> Vec<MidiEvent> {
        self.out.clear();
        self.d.process(input, &mut self.out, ctx);
        self.ears.hear(&self.out);
        self.out.clone()
    }

    pub(super) fn flush(&mut self) {
        self.out.clear();
        self.d.flush(&mut self.out);
        self.ears.hear(&self.out);
    }

    /// A cue, acted on in the next block, its offs out through `process`.
    pub(super) fn cue(&mut self, cue: MidiFxCue) {
        self.d.cue(cue);
        self.block(&[]);
    }

    /// Press and keep `note`, returning the chord sounding once the catch
    /// has run out — a lone zone key's third comes at its end.
    pub(super) fn press(&mut self, note: u8) -> Vec<u8> {
        self.block(&[on(0, note)]);
        self.settle();
        self.ears.sounding()
    }

    /// Silent blocks past the catch, so whatever a lone zone key held back
    /// has sounded.
    pub(super) fn settle(&mut self) {
        for _ in 0..catch_samples(f64::from(SR)).div_ceil(u64::from(BLOCK)) {
            self.block(&[]);
        }
    }

    pub(super) fn release(&mut self, note: u8) -> Vec<u8> {
        self.block(&[off(0, note)]);
        self.ears.sounding()
    }

    /// Tap `note`: down and up, returning what sounded while it was down.
    pub(super) fn tap(&mut self, note: u8) -> Vec<u8> {
        let chord = self.press(note);
        self.release(note);
        chord
    }
}

pub(super) fn pcs(notes: &[u8]) -> u16 {
    notes.iter().fold(0, |m, n| m | 1 << (n % 12))
}

pub(super) fn every_triad() -> impl Iterator<Item = Triad> {
    (0..24u8).map(Triad::from_index)
}

// ── The lattice ──

/// Every triangle in a wide window holds the triad its corners spell: the
/// up ones major with the root at the first corner, the down ones minor.
#[test]
fn every_triangle_holds_the_triad_its_corners_spell() {
    for y in -6..6 {
        for x in -8..8 {
            for up in [true, false] {
                let cell = Cell { x, y, up };
                let corners = cell.corners().map(|(cx, cy)| pitch_at(cx, cy));
                let triad = cell.triad();
                let mask = corners.iter().fold(0u16, |m, &p| m | 1 << p);
                assert_eq!(mask, triad.mask(), "{cell:?}");
                assert_eq!(triad.minor, !up, "{cell:?}: up is major");
                assert_eq!(corners[0], triad.root, "{cell:?}: the root is the first corner");
            }
        }
    }
    // Fifths across, major thirds up: C G D along a row, C E G# up.
    assert_eq!([pitch_at(0, 0), pitch_at(1, 0), pitch_at(2, 0)], [0, 7, 2]);
    assert_eq!([pitch_at(0, 1), pitch_at(0, 2), pitch_at(0, 3)], [4, 8, 0], "three thirds up is home: a torus");
}

/// P, L and R each undo themselves, move exactly one note — P and L by a
/// semitone, R by a tone — and swap major for minor.
#[test]
fn p_l_and_r_are_involutions_that_move_one_note() {
    for t in every_triad() {
        for (name, op, step) in [("P", Triad::p as fn(Triad) -> Triad, 1), ("L", Triad::l, 1), ("R", Triad::r, 2)] {
            let to = op(t);
            assert_eq!(op(to), t, "{name}{name} of {t:?} is not the identity");
            assert_ne!(to.minor, t.minor, "{name} keeps the quality of {t:?}");
            let kept = (t.mask() & to.mask()).count_ones();
            assert_eq!(kept, 2, "{name} of {t:?} should keep two notes");
            let gone = (t.mask() & !to.mask()).trailing_zeros() as i32;
            let came = (to.mask() & !t.mask()).trailing_zeros() as i32;
            let d = (gone - came).rem_euclid(12).min((came - gone).rem_euclid(12));
            assert_eq!(d, step, "{name} of {t:?} moved a note by {d}");
        }
    }
    assert_eq!(Triad::C.p(), Triad::new(0, true), "C P = Cm");
    assert_eq!(Triad::C.r(), Triad::new(9, true), "C R = Am");
    assert_eq!(Triad::C.l(), Triad::new(4, true), "C L = Em");
}

/// The three triangles sharing an edge with any triangle are exactly its
/// P, L and R — the lattice and the moves are one thing.
#[test]
fn the_edge_neighbours_are_p_l_and_r() {
    for y in -3..3 {
        for x in -3..3 {
            for up in [true, false] {
                let cell = Cell { x, y, up };
                let corners = cell.corners();
                let mut found = Vec::new();
                for ny in y - 2..=y + 2 {
                    for nx in x - 2..=x + 2 {
                        for nup in [true, false] {
                            let n = Cell { x: nx, y: ny, up: nup };
                            let shared = n.corners().iter().filter(|c| corners.contains(c)).count();
                            if shared == 2 {
                                found.push(n.triad());
                            }
                        }
                    }
                }
                let t = cell.triad();
                found.sort_by_key(|t| t.index());
                let mut want = vec![t.p(), t.l(), t.r()];
                want.sort_by_key(|t| t.index());
                assert_eq!(found, want, "{cell:?}");
                // And the panel's placement finds each beside it.
                for n in [t.p(), t.l(), t.r()] {
                    let placed = cell.neighbour(n);
                    let shared = placed.corners().iter().filter(|c| corners.contains(c)).count();
                    assert_eq!(shared, 2, "{n:?} placed away from {cell:?}");
                }
            }
        }
    }
}

/// The nearest copy of a triad is that triad, and a triangle's own triad
/// asked for at its own centre is the triangle itself.
#[test]
fn the_nearest_copy_is_the_one_beside_you() {
    for t in every_triad() {
        for near in [(0.0, 0.0), (5.3, -2.1), (-7.5, 4.0)] {
            let c = Cell::nearest(t, near);
            assert_eq!(c.triad(), t);
            assert!(lattice::screen_distance(c.centre(), near) < 9.0, "{t:?} near {near:?} landed at {c:?}");
        }
    }
    let cell = Cell { x: 3, y: -2, up: false };
    assert_eq!(Cell::nearest(cell.triad(), cell.centre()), cell);
}

/// The sevenths are the lattice's: the neighbour that keeps the two upper
/// notes adds its own.
#[test]
fn sevenths_are_two_triangles() {
    for t in every_triad() {
        let partner = t.seventh_partner();
        assert_eq!((t.mask() | partner.mask()).count_ones(), 4);
        assert_eq!(t.mask() | partner.mask(), t.mask() | 1 << t.seventh());
    }
    assert_eq!(Triad::C.seventh(), 11, "Cmaj7");
    assert_eq!(Triad::new(9, true).seventh(), 7, "Am7");
}

// ── The walk ──

/// The key map, from C and from Am, as the manual's table prints it.
#[test]
fn the_keys_walk_where_the_table_says() {
    let c = Triad::C;
    let am = Triad::new(9, true);
    let t = |root: u8, minor: bool| Triad::new(root, minor);
    let from_c = [t(0, false), t(1, true), t(0, true), t(3, false), t(4, true), t(5, false), t(9, false), t(7, false), t(8, false), t(9, true), t(4, false), t(5, true)];
    let from_am = [t(9, true), t(8, false), t(9, false), t(0, true), t(5, false), t(2, true), t(6, true), t(4, true), t(5, true), t(0, false), t(1, true), t(4, false)];
    for key in 0..12u8 {
        assert_eq!(Move::of_key(key).apply(c), from_c[usize::from(key)], "key {key} from C");
        assert_eq!(Move::of_key(key + 60).apply(am), from_am[usize::from(key)], "key {key} from Am, any octave");
    }
    // Every slide keeps the quality; the flips change it; the mirrors undo.
    for t in every_triad() {
        for (k, mv) in WALK_KEYS.iter().enumerate() {
            let to = mv.apply(t);
            match mv {
                Move::Up(_) | Move::Stay => assert_eq!(to.minor, t.minor, "key {k}"),
                _ => assert_ne!(to.minor, t.minor, "key {k}"),
            }
        }
        for (a, b) in [(3, 6), (8, 10), (5, 7)] {
            assert_eq!(Move::of_key(b).apply(Move::of_key(a).apply(t)), t, "keys {a} and {b} mirror");
        }
    }
    assert_eq!(key_between(c, t(9, true)), Some(9), "R is the A key");
    assert_eq!(key_between(c, c), Some(0));
    assert_eq!(key_between(c, t(6, true)), None, "F#m is no one key from C");
}

/// The trail keeps the chords before, newest first, at most eight, and
/// crosses to the panel in one word.
#[test]
fn the_trail_remembers_and_travels() {
    let mut w = Walk::at(Triad::C);
    w.go(Triad::C);
    assert!(w.trail().is_empty(), "the same chord again is no step");
    for i in 1..=10u8 {
        w.go(Triad::from_index(i));
    }
    assert_eq!(w.trail().len(), MAX_TRAIL);
    assert_eq!(w.trail()[0], Triad::from_index(9));
    assert_eq!(w.chord, Triad::from_index(10));
    let (back, sounding) = Walk::from_bits(w.to_bits(true)).unwrap();
    assert_eq!(back, w);
    assert!(sounding);
    assert_eq!(Walk::from_bits(0), None);
}

// ── Voice leading ──

/// Every voicing of `tones` inside the range: the brute force the search
/// is checked against.
pub(super) fn all_voicings(tones: &[u8], low: u8, high: u8) -> Vec<Voicing> {
    let want: u16 = tones.iter().fold(0, |m, t| m | 1 << t);
    let mut found = Vec::new();
    let notes: Vec<u8> = (low..=high).filter(|n| want & 1 << (n % 12) != 0).collect();
    let n = tones.len();
    let mut pick = vec![0usize; n];
    fn walk(i: usize, from: usize, notes: &[u8], pick: &mut Vec<usize>, n: usize, want: u16, found: &mut Vec<Voicing>) {
        if i == n {
            let chosen: Vec<u8> = pick.iter().map(|&k| notes[k]).collect();
            if pcs(&chosen) == want {
                found.push(Voicing::of(&chosen));
            }
            return;
        }
        for k in from..notes.len() {
            pick[i] = k;
            walk(i + 1, k + 1, notes, pick, n, want, found);
        }
    }
    walk(0, 0, &notes, &mut pick, n, want, &mut found);
    found
}

/// From any close triad to every one of the 24, the voicing chosen moves
/// no more than the best close voicing inside the range does, and stays
/// inside it.
#[test]
fn voice_leading_moves_least_and_stays_in_range() {
    let (low, high) = (53, 77);
    for from in every_triad() {
        let start = lead(&Voicing::default(), &from.tones(), Spread::Close, low, high);
        for to in every_triad() {
            let got = lead(&start, &to.tones(), Spread::Close, low, high);
            assert!(got.notes().iter().all(|&n| (low..=high).contains(&n)), "{to:?} left the range: {got:?}");
            assert_eq!(pcs(got.notes()), to.mask(), "{to:?} voiced wrong");
            let best = all_voicings(&to.tones(), low, high)
                .into_iter()
                .filter(|v| v.notes()[2] - v.notes()[0] < 12)
                .map(|v| movement(&start, &v))
                .min()
                .unwrap();
            assert_eq!(movement(&start, &got), best, "{from:?} to {to:?}");
        }
    }
}

/// The neo-Riemannian moves are one voice moving one or two semitones.
#[test]
fn a_flip_moves_one_voice() {
    let c = Voicing::of(&[60, 64, 67]);
    for (to, notes, moved) in [
        (Triad::C.p(), [60, 63, 67], 1),
        (Triad::C.l(), [59, 64, 67], 1),
        (Triad::C.r(), [60, 64, 69], 2),
    ] {
        let got = lead(&c, &to.tones(), Spread::Close, 53, 77);
        assert_eq!(got.notes(), &notes, "{to:?}");
        assert_eq!(movement(&c, &got), moved);
    }
}

/// A long walk one way folds back inside the range instead of drifting off
/// the keyboard: twelve fifths up come home where they began.
#[test]
fn a_long_walk_stays_in_the_range() {
    let mut v = lead(&Voicing::default(), &Triad::C.tones(), Spread::Close, 53, 77);
    let first = v;
    let mut t = Triad::C;
    for _ in 0..48 {
        t = t.transposed(7);
        v = lead(&v, &t.tones(), Spread::Close, 53, 77);
        assert!(v.notes().iter().all(|&n| (53..=77).contains(&n)), "{v:?}");
    }
    assert_eq!(pcs(v.notes()), pcs(first.notes()));
}

/// Drop2 opens the chord past an octave; a seventh adds one voice.
#[test]
fn drop2_and_sevenths_shape_the_voicing() {
    let open = lead(&Voicing::default(), &Triad::C.tones(), Spread::Open, 48, 84);
    let n = open.notes();
    assert!(n[2] - n[0] > 12, "drop2 should open past an octave: {n:?}");
    let [r, t, f] = Triad::C.tones();
    let maj7 = lead(&Voicing::default(), &[r, t, f, Triad::C.seventh()], Spread::Open, 48, 84);
    assert_eq!(maj7.notes().len(), 4);
    assert_eq!(pcs(maj7.notes()), 1 | 1 << 4 | 1 << 7 | 1 << 11);
}

// ── The device ──

/// A walk through the keys: the zone names C, then D flips it to Cm, E (L)
/// takes Cm to Ab, G slides up a fifth to Eb, and so on — each voice-led,
/// each sounding only while its key is down.
#[test]
fn a_walk_through_the_keys_plays_the_chords_it_should() {
    let mut rig = Rig::new();
    assert_eq!(pcs(&rig.tap(48)), Triad::C.mask(), "C3 in the zone names C");
    assert!(rig.ears.sounding().is_empty(), "released with the key");
    let mut expect = Triad::C;
    for key in [62u8, 64, 67, 69, 70, 61, 72, 71, 65, 66, 68, 63] {
        expect = Move::of_key(key).apply(expect);
        let heard = rig.tap(key);
        assert_eq!(pcs(&heard), expect.mask(), "key {key} should sound {expect:?}: {heard:?}");
        assert!(heard.iter().all(|&n| (53..=77).contains(&n)), "{heard:?} left the range");
        assert_eq!(rig.d.walk().chord, expect);
    }
    assert!(rig.ears.sounding().is_empty());
}

/// Moving under a held chord ties what the chords share: C to Cm is one
/// off and one on. The stay key strikes everything again.
#[test]
fn shared_notes_are_tied_and_stay_strikes_again() {
    let mut rig = Rig::new();
    rig.press(48);
    let out = rig.block(&[on(10, 62)]);
    let offs: Vec<u8> = out.iter().filter(|e| is_off(e)).map(|e| e.data1 % 12).collect();
    let ons: Vec<u8> = out.iter().filter(|e| is_on(e)).map(|e| e.data1 % 12).collect();
    assert_eq!((offs, ons), (vec![4], vec![3]), "C to Cm moves E to Eb and nothing else");
    assert!(out.iter().all(|e| e.sample_offset == 10), "at the key's moment");
    let again = rig.block(&[on(0, 72)]);
    assert_eq!(again.iter().filter(|e| is_off(e)).count(), 3);
    assert_eq!(again.iter().filter(|e| is_on(e)).count(), 3);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::new(0, true).mask());
}

/// Velocity comes from the key that moved the chord.
#[test]
fn velocity_passes_through() {
    let mut rig = Rig::new();
    let out = rig.block(&[MidiEvent { data2: 37, ..on(0, 60) }]);
    assert!(out.iter().filter(|e| is_on(e)).all(|e| e.data2 == 37));
}

/// Two keys a minor third apart in the zone name the minor chord; a full
/// seventh chord is reduced to its triad.
#[test]
fn the_zone_names_minor_from_a_minor_third() {
    let mut rig = Rig::new();
    rig.block(&[on(0, 45), on(0, 48)]);
    assert_eq!(rig.d.walk().chord, Triad::new(9, true), "A and C name Am");
    rig.block(&[off(0, 45), off(0, 48)]);
    rig.block(&[on(0, 43), on(0, 47), on(0, 50), on(0, 53)]);
    assert_eq!(rig.d.walk().chord, Triad::new(7, false), "G7 is walked as G");
}

/// A triad struck in the zone is one step on the trail, whether its keys
/// land in one block or across two — never a major chord on the way to the
/// minor one — and is voiced from where the hand was.
#[test]
fn a_chord_struck_in_the_zone_is_one_step() {
    let mut rig = Rig::new();
    rig.tap(48);
    rig.block(&[on(10, 45), on(40, 48)]);
    assert_eq!(rig.d.walk().chord, Triad::new(9, true));
    assert_eq!(rig.d.walk().trail(), &[Triad::C], "one step, Am, no A on the way");
    rig.block(&[off(0, 45), off(0, 48)]);
    // Across a block edge: A at the end of one, C at the start of the next.
    let mut rig = Rig::new();
    rig.tap(48);
    let first = rig.block(&[on(BLOCK - 5, 45)]);
    let struck = pcs(&first.iter().filter(|e| is_on(e)).map(|e| e.data1).collect::<Vec<_>>());
    assert_eq!(struck, 1 << 9 | 1 << 4, "A alone: its root and fifth at once, the third held back");
    rig.block(&[on(20, 48)]);
    assert_eq!(rig.d.walk().chord, Triad::new(9, true));
    assert_eq!(rig.d.walk().trail(), &[Triad::C], "the late C amends A to Am");
    assert_eq!(pcs(&rig.ears.sounding()), Triad::new(9, true).mask(), "{:?}", rig.ears.sounding());
}

/// The keys a click on the lattice plays name exactly the triangle's
/// chord, at every split.
#[test]
fn a_click_plays_the_keys_that_name_its_chord() {
    for split in [24u8, 47, 60, 61, 96] {
        for t in every_triad() {
            let (root, third) = zone_keys(t, split);
            assert!(root < split && third.is_none_or(|k| k < split), "{t:?} at {split}");
            let mut rig = Rig::with(&[(TONNETZ_SPLIT_PARAM, f32::from(split))]);
            let keys: Vec<MidiEvent> = std::iter::once(root).chain(third).map(|k| on(0, k)).collect();
            rig.block(&keys);
            assert_eq!(rig.d.walk().chord, t, "split {split}");
        }
    }
}

/// Everything the device does not take passes through: the pedal, a bend.
#[test]
fn the_pedal_and_the_wheels_pass_through() {
    let mut rig = Rig::new();
    let pedal = MidiEvent { sample_offset: 3, status: 0xB0, data1: 64, data2: 127 };
    let bend = MidiEvent { sample_offset: 4, status: 0xE0, data1: 0, data2: 80 };
    let out = rig.block(&[pedal, bend]);
    let seen: Vec<(u32, u8, u8, u8)> = out.iter().map(|e| (e.sample_offset, e.status, e.data1, e.data2)).collect();
    assert_eq!(seen, vec![(3, 0xB0, 64, 127), (4, 0xE0, 0, 80)]);
}

/// Latch keeps the chord after the hand lifts; the next key moves it with
/// ties; latch off, a cue, or the next play stop it.
#[test]
fn latch_rings_until_something_stops_it() {
    let mut rig = Rig::with(&[(TONNETZ_LATCH_PARAM, 1.0)]);
    rig.tap(48);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::C.mask(), "latched");
    rig.tap(69);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::new(9, true).mask(), "moved by R, still ringing");
    rig.cue(MidiFxCue::Silence);
    assert!(rig.ears.sounding().is_empty(), "the cue stops it");
    rig.tap(64);
    rig.d.set_parameter(TONNETZ_LATCH_PARAM, 0.0);
    rig.block(&[]);
    assert!(rig.ears.sounding().is_empty(), "latch off lets go");
}

/// No path leaves a note hanging: the last key up, a flush (bypass,
/// removal, transport stop), a cue home, and knobs turned under a held
/// chord — every pitch the instrument was given is closed.
#[test]
fn no_release_path_leaves_a_note_on() {
    let knobs = [
        (TONNETZ_LOW_PARAM, 40.0),
        (TONNETZ_HIGH_PARAM, 60.0),
        (TONNETZ_VOICING_PARAM, 1.0),
        (TONNETZ_BASS_PARAM, 1.0),
        (TONNETZ_BASS_PARAM, 2.0),
        (TONNETZ_CHORD_PARAM, 1.0),
        (TONNETZ_SPLIT_PARAM, 72.0),
        (TONNETZ_START_PARAM, 9.0),
        (TONNETZ_TRAIL_PARAM, 0.0),
    ];
    for latch in [0.0, 1.0] {
        let paths: [&dyn Fn(&mut Rig); 4] = [
            &|r| {
                r.release(48);
                r.release(64);
                r.release(67);
                if r.d.latch {
                    r.cue(MidiFxCue::Silence);
                }
            },
            &|r| r.flush(),
            &|r| r.cue(MidiFxCue::Home),
            &|r| {
                // The transport stopping is a flush on the audio thread.
                let mut ctx = MidiFxContext::bare(SR, BLOCK);
                ctx.playing = true;
                r.block_in(&[], &ctx);
                r.flush();
            },
        ];
        for (i, path) in paths.iter().enumerate() {
            let mut rig = Rig::with(&[(TONNETZ_LATCH_PARAM, latch)]);
            rig.press(48);
            rig.press(64);
            for &(p, v) in &knobs {
                rig.d.set_parameter(p, v);
                rig.block(&[]);
            }
            rig.press(67);
            assert!(!rig.ears.sounding().is_empty());
            path(&mut rig);
            assert!(rig.ears.sounding().is_empty(), "path {i}, latch {latch}: {:?} hangs", rig.ears.sounding());
            // The keys' own offs arriving later close nothing new.
            rig.block(&[off(0, 48), off(0, 64), off(0, 67)]);
            assert!(rig.ears.sounding().is_empty());
        }
    }
}

/// A play starting, and every lap of a loop, begins again from the start
/// chord: the same clip plays the same chords each time.
#[test]
fn every_play_and_every_lap_starts_from_the_start_chord() {
    // Repeat on walk, so the same key twice goes two fifths.
    let mut rig = Rig::with(&[(TONNETZ_START_PARAM, 19.0), (TONNETZ_REPEAT_PARAM, 0.0)]);
    assert_eq!(rig.d.walk().chord, Triad::new(9, true), "an untouched walk moves with the knob");
    rig.tap(67);
    rig.tap(67);
    assert_eq!(rig.d.walk().chord, Triad::new(9 + 2, true).transposed(12), "two fifths up: Bm");
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    ctx.playing = true;
    ctx.first_tick = 960;
    let laps: Vec<Vec<u8>> = (0..3)
        .map(|_| {
            ctx.first_tick = 960;
            rig.block_in(&[on(0, 67)], &ctx);
            let heard = rig.ears.sounding();
            ctx.first_tick = 1200;
            rig.block_in(&[off(0, 67)], &ctx);
            heard
        })
        .collect();
    assert_eq!(pcs(&laps[0]), Triad::new(4, true).mask(), "Am up a fifth is Em, from the start");
    assert_eq!(laps[0], laps[1]);
    assert_eq!(laps[1], laps[2]);
    // Stopped, the walk goes on from wherever it is.
    rig.tap(67);
    assert_eq!(rig.d.walk().chord, Triad::new(11, true));
}

/// A clip beginning mid-block starts the walk again at its first sample:
/// the key before it walks from where the walk was, the key on it from the
/// start chord — what a print of that clip, from a fresh rack, would play.
#[test]
fn a_clip_start_restarts_the_walk_where_it_begins() {
    let mut rig = Rig::new();
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    ctx.playing = true;
    rig.block_in(&[], &ctx);
    rig.block_in(&[on(10, 67), off(20, 67)], &ctx);
    assert_eq!(rig.d.walk().chord, Triad::new(7, false), "C up a fifth");
    ctx.clip_start = Some(100);
    rig.block_in(&[on(50, 67), off(60, 67), on(100, 67), off(120, 67)], &ctx);
    assert_eq!(rig.d.walk().chord, Triad::new(7, false), "the clip's G walks from C, not from D");
    assert_eq!(rig.d.walk().trail(), &[Triad::C], "the walk began again at the clip");
}

/// A chord held or latched as a loop goes round rings on as the start
/// chord instead of falling silent.
#[test]
fn a_chord_ringing_at_a_wrap_rings_on_as_the_start_chord() {
    let mut rig = Rig::with(&[(TONNETZ_LATCH_PARAM, 1.0)]);
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    ctx.playing = true;
    ctx.first_tick = 960;
    rig.block_in(&[on(0, 69), off(10, 69)], &ctx);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::new(9, true).mask(), "Am latched");
    ctx.first_tick = 0;
    rig.block_in(&[], &ctx);
    assert_eq!(pcs(&rig.ears.sounding()), Triad::C.mask(), "the wrap brought the start chord, still ringing");
}

/// A zone key naming the chord already in force is no step; the key that
/// lands with it and changes the chord is one, and the chord before stays
/// on the trail.
#[test]
fn a_zone_chord_landing_on_the_chord_in_force_keeps_the_trail() {
    let mut rig = Rig::new();
    rig.tap(67);
    assert_eq!(rig.d.walk().trail(), &[Triad::C]);
    rig.block(&[on(BLOCK - 5, 43)]);
    assert_eq!(rig.d.walk().trail(), &[Triad::C], "G again is no step");
    rig.block(&[on(10, 46)]);
    assert_eq!(rig.d.walk().chord, Triad::new(7, true), "G and Bb name Gm");
    assert_eq!(rig.d.walk().trail(), &[Triad::new(7, false), Triad::C], "G was lost from the trail");
}

/// The bass: the root under the range, or the voicing's lowest note an
/// octave down.
#[test]
fn the_bass_sits_under_the_chord() {
    let mut rig = Rig::with(&[(TONNETZ_BASS_PARAM, 1.0)]);
    let c = rig.press(48);
    assert_eq!(c[0], 48, "C under F3: {c:?}");
    rig.release(48);
    let mut rig = Rig::with(&[(TONNETZ_BASS_PARAM, 2.0)]);
    let c = rig.press(48);
    assert_eq!(c[0] + 12, c[1], "the lowest voice doubled an octave down: {c:?}");
}

/// The table the panel reads is the device's own, defaults and all.
#[test]
fn the_table_matches_the_device() {
    let d = Tonnetz::new();
    assert_eq!(d.parameter_count(), TONNETZ_PARAMS.len());
    for (i, info) in TONNETZ_PARAMS.iter().enumerate() {
        assert_eq!(d.get_parameter(i), info.default, "default {i} diverged");
        assert_eq!(d.parameter_info(i), Some(*info));
    }
    for (i, name) in TRIAD_LABELS.iter().enumerate() {
        let t = Triad::from_index(i as u8);
        assert_eq!(name.ends_with('m'), t.minor, "{name}");
    }
}

/// Nothing the device does on the audio thread reaches the allocator.
#[test]
fn the_device_never_allocates() {
    let mut d = Tonnetz::new();
    let mut out = Vec::with_capacity(256);
    let ctx = MidiFxContext::bare(SR, BLOCK);
    let blocks: [&[MidiEvent]; 4] = [
        &[on(0, 45), on(0, 48), on(2, 62), on(3, 64)],
        &[on(4, 67), on(4, 70), off(5, 62), off(9, 45)],
        &[off(0, 48), off(0, 64), on(0, 72), on(1, 71)],
        &[off(0, 67), off(0, 70), off(0, 72), off(0, 71)],
    ];
    let n = crate::alloc_count::allocations_during(|| {
        for (p, v) in [(TONNETZ_CHORD_PARAM, 1.0), (TONNETZ_BASS_PARAM, 1.0), (TONNETZ_VOICING_PARAM, 1.0)] {
            d.set_parameter(p, v);
            for block in blocks {
                out.clear();
                d.process(block, &mut out, &ctx);
                let _ = (d.walk_word(), d.hand_keys());
            }
        }
        out.clear();
        d.cue(MidiFxCue::Home);
        d.process(&[], &mut out, &ctx);
        d.flush(&mut out);
    });
    assert_eq!(n, 0, "the Tonnetz reached the allocator");
}
