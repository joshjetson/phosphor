use super::*;

const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const DORIAN: [u8; 7] = [0, 2, 3, 5, 7, 9, 10];
const BAR: i64 = 1920;

fn on(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x90, data1: note, data2: 100 }
}
fn off(at: u32, note: u8) -> MidiEvent {
    MidiEvent { sample_offset: at, status: 0x80, data1: note, data2: 0 }
}

/// C major for a bar, then F major, then no chord: the progression every
/// test below plays over. One sample is one tick, so offsets read as ticks.
fn c_then_f() -> ChordMap {
    let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
    let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
    ChordMap::new(vec![(0, Some(c)), (BAR, Some(f)), (2 * BAR, None)])
}

fn run(f: &mut Follower, mode: Follow, map: &ChordMap, input: &[MidiEvent]) -> Vec<(u8, u8)> {
    let mut out = Vec::with_capacity(64);
    f.process(mode, map, input, i64::from, &mut out);
    out.iter().map(|e| (e.status & 0xF0, e.data1)).collect()
}

#[test]
fn chords_snaps_each_note_to_the_nearest_chord_tone() {
    let map = c_then_f();
    let mut f = Follower::new();
    // Under C: D is a tie between C and E and goes down; F goes to E.
    let got = run(&mut f, Follow::Chords, &map, &[on(0, 62), on(0, 65), on(0, 67)]);
    assert_eq!(got, vec![(0x90, 60), (0x90, 64), (0x90, 67)]);
    // Under F: the same E goes to F.
    let mut f = Follower::new();
    let got = run(&mut f, Follow::Chords, &map, &[on(2000, 64)]);
    assert_eq!(got, vec![(0x90, 65)]);
}

#[test]
fn scale_keeps_scale_tones_and_moves_the_rest() {
    let cm7 = ChordTones::new(0, 0, &[0, 3, 7, 10], &DORIAN);
    let map = ChordMap::new(vec![(0, Some(cm7))]);
    let mut f = Follower::new();
    // D and A are in C dorian and stay; E goes down to Eb; F# is a tie
    // between F and G and goes down.
    let got = run(&mut f, Follow::Scale, &map, &[on(0, 62), on(0, 69), on(0, 64), on(0, 66)]);
    assert_eq!(got, vec![(0x90, 62), (0x90, 69), (0x90, 63), (0x90, 65)]);
}

#[test]
fn voicing_moves_a_struck_chord_the_least_way() {
    let map = c_then_f();
    let bar = BAR as u32;
    let mut f = Follower::new();
    // A C major triad struck under F: the bass takes F, the voices above
    // take the nearest fresh tones — F A C, each a step or two away.
    let got = run(&mut f, Follow::Voicing, &map, &[on(bar, 48), on(bar, 52), on(bar, 55)]);
    assert_eq!(got, vec![(0x90, 53), (0x90, 57), (0x90, 60)]);
    // Struck in any order, the same voicing.
    let mut f = Follower::new();
    let got = run(&mut f, Follow::Voicing, &map, &[on(bar, 55), on(bar, 48), on(bar, 52)]);
    let mut pitches: Vec<u8> = got.iter().map(|&(_, p)| p).collect();
    pitches.sort_unstable();
    assert_eq!(pitches, vec![53, 57, 60]);
    // A lone note follows as in chords.
    let mut f = Follower::new();
    assert_eq!(run(&mut f, Follow::Voicing, &map, &[on(0, 62)]), vec![(0x90, 60)]);
}

#[test]
fn an_off_closes_the_pitch_its_on_opened_across_a_chord_change() {
    let map = c_then_f();
    let mut f = Follower::new();
    // E under C stays E, and is still held when F arrives…
    assert_eq!(run(&mut f, Follow::Chords, &map, &[on(100, 64)]), vec![(0x90, 64)]);
    // …so its off closes E, not the F the same key would open now.
    assert_eq!(run(&mut f, Follow::Chords, &map, &[off(2000, 64)]), vec![(0x80, 64)]);
    // Struck again under F, it is F.
    assert_eq!(run(&mut f, Follow::Chords, &map, &[on(2100, 64)]), vec![(0x90, 65)]);
    assert_eq!(run(&mut f, Follow::Chords, &map, &[off(2200, 64)]), vec![(0x80, 65)]);
    assert!(f.is_idle());
}

#[test]
fn two_keys_on_one_pitch_sound_it_once_and_close_it_once() {
    let map = c_then_f();
    let mut f = Follower::new();
    // C# and D both land on C under a C chord.
    let got = run(&mut f, Follow::Chords, &map, &[on(0, 61), on(0, 62)]);
    assert_eq!(got, vec![(0x90, 60)], "one pitch, one on");
    assert!(run(&mut f, Follow::Chords, &map, &[off(10, 61)]).is_empty(), "D still holds C");
    assert_eq!(run(&mut f, Follow::Chords, &map, &[off(20, 62)]), vec![(0x80, 60)]);
}

#[test]
fn no_chord_and_off_pass_notes_through() {
    let map = c_then_f();
    let mut f = Follower::new();
    let at = (2 * BAR + 10) as u32;
    assert_eq!(run(&mut f, Follow::Chords, &map, &[on(at, 63), off(at + 1, 63)]), vec![(0x90, 63), (0x80, 63)]);
    assert_eq!(run(&mut f, Follow::Chords, &ChordMap::default(), &[on(0, 63)]), vec![(0x90, 63)]);
    let mut f = Follower::new();
    assert_eq!(run(&mut f, Follow::Off, &map, &[on(0, 63)]), vec![(0x90, 63)]);
}

#[test]
fn a_mode_change_under_a_held_key_still_closes_it() {
    let map = c_then_f();
    let mut f = Follower::new();
    assert_eq!(run(&mut f, Follow::Chords, &map, &[on(0, 65)]), vec![(0x90, 64)]);
    // Follow switched off while the key is down: the off still closes E.
    assert_eq!(run(&mut f, Follow::Off, &map, &[off(10, 65)]), vec![(0x80, 64)]);
}

#[test]
fn controllers_pass_and_flush_closes_everything() {
    let map = c_then_f();
    let mut f = Follower::new();
    let wheel = MidiEvent { sample_offset: 0, status: 0xB0, data1: 1, data2: 64 };
    let got = run(&mut f, Follow::Chords, &map, &[wheel, on(0, 62), on(0, 65)]);
    assert_eq!(got, vec![(0xB0, 1), (0x90, 60), (0x90, 64)]);
    let mut out = Vec::with_capacity(8);
    f.flush(&mut out);
    let mut closed: Vec<u8> = out.iter().map(|e| e.data1).collect();
    closed.sort_unstable();
    assert_eq!(closed, vec![60, 64]);
    assert!(out.iter().all(|e| e.status == 0x80));
    assert!(f.is_idle());
}

#[test]
fn following_never_allocates() {
    let map = c_then_f();
    let mut f = Follower::new();
    let mut out = Vec::with_capacity(64);
    let bar = BAR as u32;
    let input = [on(bar, 48), on(bar, 52), on(bar, 55), off(bar + 5, 52)];
    let n = crate::alloc_count::allocations_during(|| {
        for mode in Follow::ALL {
            out.clear();
            f.process(mode, &map, &input, i64::from, &mut out);
        }
        out.clear();
        f.flush(&mut out);
    });
    assert_eq!(n, 0, "the follow stage reached the allocator");
}

#[test]
fn a_mode_round_trips_through_its_byte() {
    for mode in Follow::ALL {
        assert_eq!(Follow::from_u8(mode.to_u8()), mode);
    }
    assert_eq!(Follow::from_u8(200), Follow::Off);
}

/// A note added to a held voicing joins it on a chord tone it does not
/// have yet; one added under everything held takes the bass.
#[test]
fn a_note_added_to_a_held_voicing_joins_it() {
    let f7 = ChordTones::new(5, 5, &[0, 4, 7, 10], &[0, 2, 4, 5, 7, 9, 10]);
    let map = ChordMap::new(vec![(0, Some(f7))]);
    let mut f = Follower::new();
    // C E G under F7: F A C.
    let got = run(&mut f, Follow::Voicing, &map, &[on(0, 48), on(0, 52), on(0, 55)]);
    assert_eq!(got, vec![(0x90, 53), (0x90, 57), (0x90, 60)]);
    // E a bar later, above the held hand: the fresh tone is Eb, above C.
    assert_eq!(run(&mut f, Follow::Voicing, &map, &[on(1920, 64)]), vec![(0x90, 63)]);
    // A low D under everything: the bass.
    assert_eq!(run(&mut f, Follow::Voicing, &map, &[on(1930, 38)]), vec![(0x90, 41)]);
}

/// A roll a few ticks wide is still one chord.
#[test]
fn a_rolled_chord_is_voiced_as_one() {
    let map = c_then_f();
    let bar = BAR as u32;
    let mut f = Follower::new();
    let got = run(&mut f, Follow::Voicing, &map, &[on(bar, 48), on(bar + 10, 52), on(bar + 20, 55)]);
    let pitches: Vec<u8> = got.iter().map(|&(_, p)| p).collect();
    assert_eq!(pitches, vec![53, 57, 60], "a roll was voiced note by note");
}

/// The same key twice in one struck group gives its first pitch back, so
/// its one off closes everything and nothing hangs.
#[test]
fn a_doubled_key_in_a_group_hangs_nothing() {
    let map = c_then_f();
    let mut f = Follower::new();
    let mut sounding: Vec<u8> = Vec::new();
    let first = run(&mut f, Follow::Voicing, &map, &[on(0, 60), on(0, 60), on(0, 64)]);
    let second = run(&mut f, Follow::Voicing, &map, &[off(10, 60), off(10, 64)]);
    for (status, pitch) in first.into_iter().chain(second) {
        if status == 0x90 {
            sounding.push(pitch);
        } else if let Some(i) = sounding.iter().position(|&p| p == pitch) {
            sounding.remove(i);
        }
    }
    assert!(sounding.is_empty(), "left hanging: {sounding:?}");
    assert!(f.is_idle());
}

/// The song's key as a pitch-class mask: C major.
const C_MAJOR_KEY: u16 = crate::chord_vocab::scale_mask(0, &IONIAN);

#[test]
fn with_no_chords_scale_snaps_to_the_key() {
    let map = ChordMap::EMPTY.with_key(Some(C_MAJOR_KEY));
    let mut f = Follower::new();
    // C# is between C and D, and a tie goes down.
    assert_eq!(run(&mut f, Follow::Scale, &map, &[on(0, 61), off(1, 61)]), vec![(0x90, 60), (0x80, 60)]);
    // The key is no chord: chord follow still has nothing to follow.
    let mut f = Follower::new();
    assert_eq!(run(&mut f, Follow::Chords, &map, &[on(0, 61)]), vec![(0x90, 61)]);
}

#[test]
fn a_chord_overrides_the_key_and_no_chord_falls_back_to_it() {
    // C major key; C dorian over bar 2, then no chord.
    let cm7 = ChordTones::new(0, 0, &[0, 3, 7, 10], &DORIAN);
    let map = ChordMap::new(vec![(BAR, Some(cm7)), (2 * BAR, None)]).with_key(Some(C_MAJOR_KEY));
    let bar = BAR as u32;
    let mut f = Follower::new();
    // Before the first chord, E is in the key and stays.
    assert_eq!(run(&mut f, Follow::Scale, &map, &[on(0, 64), off(1, 64)]), vec![(0x90, 64), (0x80, 64)]);
    // Under Cm7 the chord's scale wins: E goes down to Eb.
    assert_eq!(run(&mut f, Follow::Scale, &map, &[on(bar, 64), off(bar + 1, 64)]), vec![(0x90, 63), (0x80, 63)]);
    // Under N.C. the key is back: Eb goes to the nearer D (a tie, down).
    assert_eq!(run(&mut f, Follow::Scale, &map, &[on(2 * bar, 63)]), vec![(0x90, 62)]);
}
