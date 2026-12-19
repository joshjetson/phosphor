use super::*;

fn name_of(text: &str) -> String {
    parse(text).unwrap_or_else(|e| panic!("{text}: {e}")).map_or_else(|| "N.C.".into(), |c| c.name())
}

fn pcs(chord: &Chord) -> Vec<u8> {
    let t = chord.tones().tones;
    (0..12).filter(|p| t & 1 << p != 0).collect()
}

#[test]
fn names_read_and_come_back_the_way_they_were_typed() {
    for (typed, written) in [
        ("C", "C"),
        ("Cm7", "Cm7"),
        ("F#maj9", "F#maj9"),
        ("Bb7b9", "Bb7b9"),
        ("Dsus4", "Dsus4"),
        ("C/E", "C/E"),
        ("Ebm7/Db", "Ebm7/Db"),
        ("C6/9", "C6/9"),
        ("Am", "Am"),
        ("G13", "G13"),
        ("Bm7b5", "Bm7b5"),
        ("Cdim7", "Cdim7"),
    ] {
        assert_eq!(name_of(typed), written, "{typed}");
        // And the written name reads back as itself.
        assert_eq!(name_of(written), written, "{written} did not round trip");
    }
}

#[test]
fn other_spellings_land_on_one_name() {
    for (typed, written) in [
        ("CM7", "Cmaj7"),
        ("C\u{0394}", "Cmaj7"),
        ("C\u{0394}9", "Cmaj9"),
        ("Cmaj7(#11)", "Cmaj7#11"),
        ("CMAJ7", "Cmaj7"),
        ("C-7", "Cm7"),
        ("Cmin7", "Cm7"),
        ("C\u{00f8}", "Cm7b5"),
        ("C\u{00b0}7", "Cdim7"),
        ("C+", "Caug"),
        ("Csus", "Csus4"),
        ("CmM7", "CmMaj7"),
        ("cm7", "Cm7"),
        ("C\u{266F}m", "C#m"),
        ("Db", "Db"),
        ("C69", "C6/9"),
        ("c / e", "C/E"),
        ("C/C", "C"),
    ] {
        assert_eq!(name_of(typed), written, "{typed}");
    }
}

#[test]
fn no_chord_has_its_own_names() {
    for typed in ["N.C.", "NC", "n.c", "x"] {
        assert_eq!(parse(typed), Ok(None), "{typed}");
    }
}

#[test]
fn what_cannot_be_read_is_refused_in_words() {
    assert_eq!(parse("Hx"), Err("can't read 'Hx' \u{00b7} try Cm7 or F#maj9".to_string()));
    assert!(parse("Cfoo").is_err());
    assert!(parse("C/H").is_err(), "a bass that is not a note");
    assert!(parse("").unwrap_err().contains("type a chord name"));
}

#[test]
fn a_chord_is_its_tones_and_its_scale() {
    let cm7 = parse("Cm7").unwrap().unwrap();
    assert_eq!(pcs(&cm7), vec![0, 3, 7, 10]);
    let tones = cm7.tones();
    assert_eq!(tones.scale_steps(), vocab::scales::DORIAN, "a minor seventh implies dorian");
    let f_e = parse("F/E").unwrap().unwrap();
    assert_eq!(f_e.tones().bass, 4);
    assert_eq!(parse("G7").unwrap().unwrap().tones().scale_steps(), vocab::scales::MIXOLYDIAN);
    assert_eq!(parse("Bm7b5").unwrap().unwrap().tones().scale_steps(), vocab::scales::LOCRIAN);
    assert_eq!(parse("Cdim7").unwrap().unwrap().tones().scale_steps().len(), 8);
}

#[test]
fn every_quality_names_itself_and_suffixes_are_unique() {
    for (i, q) in QUALITIES.iter().enumerate() {
        let chord = Chord { root: 2, quality: i, bass: None, flats: false, bass_flats: false };
        assert_eq!(parse(&chord.name()).unwrap(), Some(chord), "{}", q.suffix);
        assert_eq!(vocab::by_suffix(q.suffix), Some(i), "two qualities share '{}'", q.suffix);
        assert_eq!(q.scale[0], 0);
        assert!(q.scale.windows(2).all(|w| w[0] < w[1]), "{}'s scale does not rise", q.suffix);
    }
}

#[test]
fn played_notes_are_named() {
    let name = |notes: &[u8]| identify(notes).map(|c| c.name());
    assert_eq!(name(&[60, 63, 67, 70]).as_deref(), Some("Cm7"));
    assert_eq!(name(&[64, 67, 72]).as_deref(), Some("C/E"), "first inversion is a slash chord");
    assert_eq!(name(&[57, 60, 64, 67]).as_deref(), Some("Am7"), "the bass decides C6 from Am7");
    assert_eq!(name(&[60, 64, 67, 69]).as_deref(), Some("C6"));
    assert_eq!(name(&[55, 59, 65, 69, 76]).as_deref(), Some("G13"), "a fifthless 13 is still a 13");
    assert_eq!(name(&[58, 62, 65, 69]).as_deref(), Some("Bbmaj7"), "flats where a lead sheet has them");
    assert_eq!(name(&[48, 52, 57]).as_deref(), Some("Am/C"), "every note a chord tone beats a dropped fifth");
    assert_eq!(name(&[60, 61]), None, "two notes a semitone apart are no chord");
    assert_eq!(name(&[]), None);
}

#[test]
fn every_progression_chord_has_a_name() {
    // The device's dictionary…
    for (i, (suffix, _)) in DEVICE_QUALITIES.iter().enumerate() {
        let chord = Chord::from_user(&UserChord::pick(0, i as u8, -1), 0)
            .unwrap_or_else(|| panic!("device quality {suffix} has no name"));
        assert_eq!(chord.root, 0, "{suffix} named on the wrong root: {}", chord.name());
        assert_eq!(QUALITIES[chord.quality].suffix, *suffix, "{suffix} named as {}", chord.name());
    }
    // …and every factory progression, slash chords included.
    let mut index = 0;
    while let Some(prog) = phosphor_core::midi_fx::factory_progression(index) {
        for chord in &prog {
            assert!(Chord::from_user(chord, 0).is_some(), "factory progression {index} has an unnamed chord");
        }
        index += 1;
    }
    assert!(index >= 8);
    let two_five_one: Vec<String> = phosphor_core::midi_fx::factory_progression(0)
        .unwrap()
        .iter()
        .map(|c| Chord::from_user(c, 0).unwrap().name())
        .collect();
    assert_eq!(two_five_one, vec!["Dm9", "G13", "Cmaj9"]);
    let church = phosphor_core::midi_fx::factory_progression(3).unwrap();
    assert_eq!(Chord::from_user(&church[2], 0).unwrap().name(), "Cmaj7/E");
    // Transposed up a tone.
    assert_eq!(Chord::from_user(&church[2], 2).unwrap().name(), "Dmaj7/F#");
}

#[test]
fn the_track_keeps_order_and_finds_the_chord_in_force() {
    let c = parse("C").unwrap();
    let f = parse("F").unwrap();
    let track = ChordTrack::new(vec![
        ChordPoint { tick: 1920, chord: f },
        ChordPoint { tick: 0, chord: c },
        ChordPoint { tick: 3840, chord: None },
    ]);
    assert_eq!(track.points().len(), 3);
    assert_eq!(track.chord_at(0), c);
    assert_eq!(track.chord_at(1919), c);
    assert_eq!(track.chord_at(1920), f);
    assert_eq!(track.chord_at(5000), None);
    let map = track.to_engine();
    assert_eq!(map.at(1920).map(|t| t.root), Some(5));
    assert!(map.at(4000).is_none());
}

#[test]
fn the_session_form_round_trips_and_keeps_its_places() {
    let track = ChordTrack::new(vec![
        ChordPoint { tick: 0, chord: parse("Cm7").unwrap() },
        ChordPoint { tick: 1920, chord: parse("F7").unwrap() },
        ChordPoint { tick: 3840, chord: parse("Bbmaj7").unwrap() },
        ChordPoint { tick: 5760, chord: None },
    ]);
    let saved = track.to_session();
    let json = serde_json::to_string(&saved).unwrap();
    assert!(json.contains("\"Bbmaj7\""), "a lead sheet in the file: {json}");
    let back: Vec<SessionChord> = serde_json::from_str(&json).unwrap();
    assert_eq!(ChordTrack::from_session(&back), track);
    // A name this build cannot read keeps its place as no chord.
    let odd = vec![SessionChord { tick: 960, chord: "Cfuture".into() }];
    assert_eq!(ChordTrack::from_session(&odd).points(), &[ChordPoint { tick: 960, chord: None }]);
}

#[test]
fn a_slash_bass_keeps_its_own_spelling_and_minor_keys_use_sharps() {
    assert_eq!(name_of("C/Bb"), "C/Bb", "the bass took the root's sharps");
    assert_eq!(name_of("C/A#"), "C/A#");
    assert_eq!(name_of("Bb/D"), "Bb/D");
    let name = |notes: &[u8]| identify(notes).map(|c| c.name());
    assert_eq!(name(&[61, 64, 68]).as_deref(), Some("C#m"), "a minor chord on C# reads as C#m");
    assert_eq!(name(&[56, 59, 63]).as_deref(), Some("G#m"));
    assert_eq!(name(&[61, 65, 68]).as_deref(), Some("Db"), "a major one reads as Db");
    assert_eq!(name(&[58, 62, 65, 72]).as_deref(), Some("Bbadd9"));
    assert_eq!(name(&[46, 60, 64, 67]).as_deref(), Some("C7/Bb"), "an untyped bass is spelled on its own");
}

#[test]
fn a_chord_moved_into_a_key_takes_the_keys_spelling() {
    let cm7 = parse("Cm7").unwrap().unwrap();
    assert_eq!(cm7.in_key(10, 10).name(), "Bbm7");
    assert_eq!(cm7.in_key(1, 1).name(), "Dbm7", "Db major is written in flats");
    assert_eq!(cm7.in_key(6, 6).name(), "F#m7");
    assert_eq!(key_name(10), "Bb");
    assert_eq!(key_name(6), "F#");
}

#[test]
fn a_power_chord_implies_no_third() {
    let five = parse("C5").unwrap().unwrap().tones();
    assert_eq!(five.scale_mask & (1 << 3 | 1 << 4), 0, "a power chord picked a third");
}

/// A chord's scale is spelled from the key it implies: Fm7's F dorian is
/// E♭ major's notes, so flats; E7's E mixolydian is A major's, so sharps;
/// C major's own scale keeps the chord's spelling.
#[test]
fn a_scale_is_spelled_from_the_key_it_implies() {
    let scale = |name: &str| parse(name).unwrap().unwrap().tones().scale_mask;
    let m7 = phosphor_core::chord_vocab::by_suffix("m7");
    assert!(scale_uses_flats(scale("Fm7"), 5, m7), "F dorian is flats");
    assert!(!scale_uses_flats(scale("E7"), 4, phosphor_core::chord_vocab::by_suffix("7")), "E mixolydian is sharps");
    assert!(!scale_uses_flats(scale("C"), 0, Some(0)), "C ionian has no flats");
}
