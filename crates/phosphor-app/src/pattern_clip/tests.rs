//! Reading patterns: every operator, the refusals at their columns, the
//! words each instrument reads, random text that must never panic, and a
//! pattern on a clip.

use phosphor_dsp::drum_rack::DrumKit;

use super::*;
use crate::state::Clip;

const GM: Voice = Voice::Drums(None);
const BAR: i64 = 3840;

fn refusal(text: &str, voice: &Voice) -> String {
    match Pattern::read(text, voice) {
        Ok(_) => panic!("{text} read"),
        Err(e) => e.words(),
    }
}

fn notes(text: &str, voice: &Voice) -> Vec<u8> {
    let p = Pattern::read(text, voice).unwrap_or_else(|e| panic!("{text}: {}", e.words()));
    p.notes(BAR, BAR * p.period).unwrap().0.into_iter().map(|n| n.note).collect()
}

#[test]
fn every_operator_reads() {
    for text in [
        "bd", "bd sn", "bd*2", "bd/2", "bd!3", "bd !", "bd@3 sn", "bd _ sn", "bd?", "bd?0.3", "bd(3,8)",
        "bd(3,8,2)", "[bd sn]", "<bd sn>", "[bd, sn]", "bd . sn sn", "~ - bd", "bd*1.5", "[bd <sn cp>]*2",
        "<[bd sn] [hh hh hh]>/2", "bd:1", "  bd  sn  ", "[bd sn](3,8)", "bd [~ sn] hh*8",
    ] {
        assert!(Pattern::read(text, &GM).is_ok(), "{text}: {}", refusal(text, &GM));
    }
}

#[test]
fn refusals_say_what_and_where() {
    let table = [
        ("bd sn ]", "`]` without `[` at col 7"),
        ("bd [sn cp", "`[` is never closed at col 4 \u{b7} add a ]"),
        ("<bd sn", "`<` is never closed at col 1 \u{b7} add a >"),
        ("bd >", "`>` without `<` at col 4"),
        ("bd*", "`*` needs a number after it at col 3 \u{b7} like hh*4"),
        ("bd*0", "`*0` would play nothing at col 3 \u{b7} like hh*4"),
        ("bd*500", "`*500` is past 128 at col 3 \u{b7} like hh*4"),
        ("kik sn", "no drum called 'kik' at col 1 \u{b7} try bd sn hh oh cp rim lt"),
        ("bd sn zz", "no drum called 'zz' at col 7 \u{b7} try bd sn hh oh cp rim lt"),
        ("bd(3)", "`(` needs two or three numbers at col 5 \u{b7} like bd(3,8) or bd(3,8,2)"),
        ("bd(9,8)", "9 hits won't fit in 8 steps at col 3 \u{b7} like bd(3,8) or bd(3,8,2)"),
        ("bd(3,65)", "a rhythm has 1 to 64 steps at col 3 \u{b7} like bd(3,8) or bd(3,8,2)"),
        ("bd(3,8", "`(` is never closed at col 3 \u{b7} like bd(3,8) or bd(3,8,2)"),
        ("_ bd", "`_` holds the step before it at col 1 \u{b7} there is none here"),
        ("bd?2", "`?2` is not a chance at col 4 \u{b7} from 0 to 1, like ?0.3"),
        ("{bd sn}", "`{}` polymeter isn't read yet at col 1 \u{b7} use [ ] and < >"),
        ("bd | sn", "`|` random choice isn't read yet at col 4 \u{b7} try ? to drop notes"),
        ("0 .. 7", "`..` ranges aren't read yet at col 3 \u{b7} write the notes out"),
        ("200", "note 200 is past 127 at col 1"),
        ("", "type a rhythm at col 1 \u{b7} like bd*2 [~ sn] hh*4"),
        ("   ", "type a rhythm at col 4 \u{b7} like bd*2 [~ sn] hh*4"),
        ("hh:1:2", "`:` picks a drum's second sound at col 5 \u{b7} write bd:1 or sn:1 on a drum"),
        ("cp:1", "cp has one sound here at col 1 \u{b7} bd:1 sn:1 hh:1 have a second"),
        ("bd#", "no drum called 'bd#' at col 1 \u{b7} try bd sn hh oh cp rim lt"),
        ("bd*999999999999999999", "`*999999999999999999` is too fine at col 3 \u{b7} like hh*4"),
        ("s(\"bd sn\").fast(2)", ".fast and friends aren't read at col 11 \u{b7} only what's inside the quotes"),
        ("n(\"0 2 4\")", "n() is scale steps in Strudel at col 1 \u{b7} use note() or note names"),
        ("\"bd sn", "`\"` is never closed at col 1"),
        ("s(\"bd ]\")", "`]` without `[` at col 7"),
    ];
    for (text, want) in table {
        assert_eq!(refusal(text, &GM), want, "{text:?}");
    }
}

#[test]
fn the_field_says_how_a_pattern_plays_or_why_not() {
    assert_eq!(field_words("bd*2 [~ sn]", &GM, false), Ok("3 notes a bar".to_string()));
    assert_eq!(field_words("bd", &GM, false), Ok("1 note a bar".to_string()));
    assert_eq!(field_words("<bd sn> hh*2", &GM, false), Ok("3 notes a bar \u{b7} round every 2 bars".to_string()));
    assert_eq!(field_words("<bd [bd bd]>", &GM, false), Ok("1.5 notes a bar \u{b7} round every 2 bars".to_string()));
    assert_eq!(field_words("bd ]", &GM, true), Err("`]` without `[` at col 4".to_string()));
    assert_eq!(field_words("kik", &GM, true), Err("no drum called 'kik' at col 1".to_string()));
}

/// The work budget, not the clock, is what stops a runaway: these are
/// refused by counting steps, so the test needs no timing to prove it (a
/// wall-clock limit failed on a loaded machine with nothing wrong).
#[test]
fn runaway_patterns_are_refused_not_hung() {
    assert_eq!(refusal("[[[[bd*128]*128]*128]*128]", &GM), "too many notes at col 1 \u{b7} slow it down with / or fewer *");
    assert_eq!(refusal("[[[[~*128]*128]*128]*128]*128", &GM), "too many notes at col 1 \u{b7} slow it down with / or fewer *");
    assert!(Pattern::read("hh*128 hh*128", &GM).is_ok(), "256 a bar is a lot, not too many");
}

/// Brackets thousands deep would run the stack out — an abort that takes
/// the program down, not a panic. Refused at a column instead, whatever
/// the length, and long pastes are refused before they are read.
#[test]
fn deep_nesting_and_long_pastes_are_refused_not_a_crash() {
    let deep = |n: usize| format!("{}bd{}", "[".repeat(n), "]".repeat(n));
    assert!(Pattern::read(&deep(64), &GM).is_ok(), "64 deep still reads");
    assert_eq!(refusal(&deep(65), &GM), "too deeply nested at col 65 \u{b7} at most 64 brackets inside each other");
    assert_eq!(refusal(&format!("{}bd", "<".repeat(80)), &GM), "too deeply nested at col 65 \u{b7} at most 64 brackets inside each other");
    // Past the length cap too, the reader itself refuses in time.
    let err = parse::parse(&deep(20_000), 0, &GM).unwrap_err();
    assert_eq!(err.short(), "too deeply nested at col 65");
    // Operators nest the tree as deep as brackets do.
    let ops = format!("bd{}", "*1".repeat(300));
    assert_eq!(refusal(&ops, &GM), "too deeply nested at col 515 \u{b7} fewer operators on one step");
    let chain = format!("bd{}", "?".repeat(2000));
    assert!(parse::parse(&chain, 0, &GM).is_err());
    // Copies multiply: refused before millions of steps are made.
    assert_eq!(refusal("[[[bd!128]!128]!128]", &GM), "too many steps copied at col 16 \u{b7} fewer or smaller ! copies");
    // A paste past the cap is refused in words.
    let long = "bd ".repeat(400);
    assert_eq!(refusal(&long, &GM), "1200 characters is too long at col 1001 \u{b7} at most 1000");
    assert!(Pattern::read(&"bd ".repeat(333), &GM).is_ok());
}

#[test]
fn a_letter_straight_after_a_step_is_refused_not_read_as_a_note() {
    assert_eq!(refusal("60*1e9", &GM), "put a space before `e` at col 5 \u{b7} steps are apart, like bd sn");
    assert_eq!(refusal("bd(3,8)sn", &GM), "put a space before `s` at col 8 \u{b7} steps are apart, like bd sn");
    assert_eq!(refusal("[bd sn]hh", &GM), "put a space before `h` at col 8 \u{b7} steps are apart, like bd sn");
    assert_eq!(refusal("60c3", &Voice::Keys), "put a space before `c` at col 3 \u{b7} steps are apart, like bd sn");
}

#[test]
fn strudel_code_pasted_whole_reads_inside_its_quotes() {
    assert_eq!(notes("s(\"bd sn\")", &GM), notes("bd sn", &GM));
    assert_eq!(notes("sound('bd*2')", &GM), notes("bd*2", &GM));
    assert_eq!(notes("note(\"c3 e3\")", &Voice::Keys), [48, 52]);
    assert_eq!(notes("\"bd sn\"", &GM), notes("bd sn", &GM));
    assert_eq!(notes("`bd`", &GM), [36]);
}

#[test]
fn drums_read_by_the_kit_and_keys_by_name() {
    assert_eq!(notes("bd sn hh oh cp rim lt mt ht cr rd", &GM), [36, 38, 42, 46, 39, 37, 41, 45, 48, 49, 51]);
    assert_eq!(notes("kick snare sd ch ph tom cy ride crash clap rs", &GM), [36, 38, 38, 42, 44, 45, 49, 51, 49, 39, 37]);
    assert_eq!(notes("bd:1 sn:1 hh:1 bd:0", &GM), [35, 40, 44, 36]);
    assert_eq!(notes("cb tb rb 60", &GM), [56, 54, 53, 60]);
    assert_eq!(notes("BD Sn", &GM), [36, 38], "case does not matter");
    // A note name on a drum track is a note.
    assert_eq!(notes("c2 d2", &GM), [36, 38]);
    // A kit not laid out on General MIDI answers its own notes, and says
    // which sounds it lacks.
    let basement = Voice::Drums(Some(DrumKit::KitBasement));
    assert_eq!(notes("bd sn", &basement), [36, 38]);
    assert_eq!(refusal("lt", &basement), "this kit has no low tom at col 1 \u{b7} try bd sn hh oh cp rim cr");
    assert!(Pattern::read("cb", &basement).is_err(), "no cowbell off General MIDI");
    let platinum = Voice::Drums(Some(DrumKit::KitPlatinum));
    let kick = DrumKit::KitPlatinum.role_note(phosphor_dsp::drum_rack::DrumRole::Kick).unwrap();
    assert_eq!(notes("bd", &platinum), [kick]);
    // Keys: Strudel's octave 3 when none is written; # s b accidentals.
    let keys = Voice::Keys;
    assert_eq!(notes("c3 e3 g3 <b3 a3>", &keys)[..4], [48, 52, 55, 59]);
    assert_eq!(notes("c c4 c#4 cs4 db4 eb4 bb2 b#3 cb4 a0 g9", &keys), [48, 60, 61, 61, 61, 63, 46, 60, 59, 21, 127]);
    assert_eq!(notes("[c3,e3,g3]", &keys), [48, 52, 55], "a chord");
    assert_eq!(notes("60 64 67", &keys), [60, 64, 67]);
    assert_eq!(refusal("bd", &keys), "'bd' is a drum at col 1 \u{b7} this track plays notes, like c3 eb3 g3 or 60");
    assert_eq!(refusal("c3 h3", &keys), "'h3' is not a note at col 4 \u{b7} this track plays notes, like c3 eb3 g3 or 60");
    assert_eq!(refusal("a9", &keys), "'a9' is not a note at col 1 \u{b7} this track plays notes, like c3 eb3 g3 or 60");
    assert!(Pattern::read("c3:1", &keys).is_err());
}

/// A few thousand strings of the notation's own characters: each reads or
/// is refused at a column inside the text, and none panics.
#[test]
fn random_text_never_panics() {
    const PARTS: &[&str] = &[
        "bd", "sn", "hh", "c3", "eb4", "60", "~", "-", "_", "!", "[", "]", "<", ">", "(", ")", ",", ".", "*", "/", "@",
        "?", ":", "2", "3", "8", "0.5", " ", " ", " ", "|", "{", "}", "s(\"", "\")", "é", "\u{1F941}", "..", "#",
    ];
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut read = 0;
    for _ in 0..4000 {
        let len = (next() % 14) as usize;
        let text: String = (0..len).map(|_| PARTS[(next() % PARTS.len() as u64) as usize]).collect();
        for voice in [GM, Voice::Keys, Voice::Drums(Some(DrumKit::KitBasement))] {
            match Pattern::read(&text, &voice) {
                Ok(p) => {
                    read += 1;
                    let (notes, _) = p.notes(BAR, BAR * p.new_clip_bars()).unwrap();
                    assert!(notes.iter().all(|n| n.duration_ticks >= 1 && n.start_tick >= 0), "{text}");
                }
                Err(e) => assert!((1..=text.chars().count() + 1).contains(&e.col), "{text:?}: col {}", e.col),
            }
        }
    }
    assert!(read > 100, "the alphabet reads often enough to test the evaluator too ({read})");
}

#[test]
fn a_pattern_on_a_clip_holds_while_its_notes_are_its_own() {
    let p = Pattern::read("bd*2 [~ sn]", &GM).unwrap();
    let mut clip = Clip::of_pattern(BAR * 2, "bd*2 [~ sn]", &p, BAR).unwrap();
    assert_eq!((clip.start_tick, clip.length_ticks, clip.loop_ticks), (BAR * 2, BAR * 4, Some(BAR)));
    assert_eq!(clip.pattern_text(), Some("bd*2 [~ sn]"));
    // Reordered notes are the same notes.
    clip.notes.reverse();
    assert!(clip.is_pattern());
    // Stretching a looped clip plays more cycles, and keeps the pattern.
    clip.set_length(BAR * 8);
    assert!(clip.is_pattern());
    // A note changed any other way makes it an ordinary clip.
    let mut edited = clip.clone();
    edited.notes[0].velocity = 60;
    assert!(!edited.is_pattern());
    // Printing keeps the notes and drops the text.
    let mut printed = clip.clone();
    assert!(printed.print_pattern());
    assert_eq!(printed.notes, clip.notes);
    assert!(!printed.is_pattern() && !printed.print_pattern());
    // A new pattern replaces the notes, keeps the span and the place.
    let hats = Pattern::read("hh*4", &GM).unwrap();
    clip.set_pattern("hh*4", &hats, BAR).unwrap();
    assert_eq!((clip.start_tick, clip.length_ticks, clip.loop_ticks), (BAR * 2, BAR * 8, Some(BAR)));
    assert_eq!(clip.notes.len(), 4);
    assert_eq!(clip.tiled_notes().count(), 32);
}

#[test]
fn a_new_pattern_lands_on_the_bar_line() {
    let old = Clip::of_pattern(0, "bd*4", &Pattern::read("bd*4", &GM).unwrap(), BAR).unwrap();
    let mut new = old.clone();
    new.set_pattern("hh*2", &Pattern::read("hh*2", &GM).unwrap(), BAR).unwrap();
    // Playing in bar 2 (from zero, bar 1): the new one lands at bar 2.
    let seam = landing(&old, &new, 2 * BAR);
    let heard: Vec<_> = seam.tiled_notes().map(|n| (n.start_tick, n.note)).collect();
    let mut want: Vec<_> = (0..8).map(|i| (i * BAR / 4, 36)).collect();
    want.extend((4..8).map(|i| (i * BAR / 2, 42)));
    assert_eq!(heard, want);
    assert!(seam.loop_ticks.is_none() && seam.pattern.is_none());
    assert_eq!(seam.length_ticks, new.length_ticks);
    // An old note ringing over the seam stops at it.
    let long = Clip::of_pattern(0, "bd@3 sn", &Pattern::read("bd/2", &GM).unwrap(), BAR).unwrap();
    let seam = landing(&long, &new, BAR);
    assert_eq!(seam.notes[0].duration_ticks, BAR);
    // A seam past the clip's end is the old clip whole.
    let seam = landing(&old, &new, 10 * BAR);
    assert_eq!(seam.notes.len(), 16);
}
