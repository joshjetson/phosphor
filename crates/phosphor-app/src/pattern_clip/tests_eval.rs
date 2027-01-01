//! The evaluator against Strudel's own answers: each pattern's onsets and
//! lengths, cycle by cycle, as Strudel's REPL plays them.

use super::rat::Rat;
use super::*;

const GM: Voice = Voice::Drums(None);

fn frac(r: Rat) -> String {
    match r.parts() {
        (n, 1) => n.to_string(),
        (n, d) => format!("{n}/{d}"),
    }
}

/// The events struck in cycle `c` of `text`, as `begin-end:note`.
fn cycle(text: &str, c: i64) -> Vec<String> {
    let pattern = Pattern::read(text, &GM).unwrap_or_else(|e| panic!("{text}: {}", e.words()));
    pattern
        .events(Rat::int(c + 1))
        .unwrap()
        .into_iter()
        .filter(|h| h.whole.0.floor() == c)
        .map(|h| format!("{}-{}:{}", frac(h.whole.0), frac(h.whole.1), h.note))
        .collect()
}

#[test]
fn sequences_subdivide_the_bar() {
    let table: &[(&str, &[&str])] = &[
        ("bd sn", &["0-1/2:36", "1/2-1:38"]),
        ("bd*2 sn", &["0-1/4:36", "1/4-1/2:36", "1/2-1:38"]),
        ("bd [sn cp]", &["0-1/2:36", "1/2-3/4:38", "3/4-1:39"]),
        ("bd ~ sn ~", &["0-1/4:36", "1/2-3/4:38"]),
        ("bd - sn -", &["0-1/4:36", "1/2-3/4:38"]),
        ("bd!3 sn", &["0-1/4:36", "1/4-1/2:36", "1/2-3/4:36", "3/4-1:38"]),
        ("bd ! sn", &["0-1/3:36", "1/3-2/3:36", "2/3-1:38"]),
        ("bd@3 sn", &["0-3/4:36", "3/4-1:38"]),
        ("bd _ _ sn", &["0-3/4:36", "3/4-1:38"]),
        ("bd . hh hh", &["0-1/2:36", "1/2-3/4:42", "3/4-1:42"]),
        ("[bd, hh*2]", &["0-1:36", "0-1/2:42", "1/2-1:42"]),
        ("bd sn, hh hh hh", &["0-1/2:36", "0-1/3:42", "1/3-2/3:42", "1/2-1:38", "2/3-1:42"]),
        ("[bd sn]*1.5", &["0-1/3:36", "1/3-2/3:38", "2/3-1:36"]),
        ("[[bd sn] hh]", &["0-1/4:36", "1/4-1/2:38", "1/2-1:42"]),
        ("bd*3", &["0-1/3:36", "1/3-2/3:36", "2/3-1:36"]),
        ("bd sn:1", &["0-1/2:36", "1/2-1:40"]),
    ];
    for (text, want) in table {
        assert_eq!(cycle(text, 0), *want, "{text}");
    }
}

#[test]
fn angle_brackets_take_one_step_a_cycle() {
    let cycles = |text: &str, n: i64| (0..n).map(|c| cycle(text, c).join(" ")).collect::<Vec<_>>();
    assert_eq!(cycles("<bd sn>", 3), ["0-1:36", "1-2:38", "2-3:36"]);
    assert_eq!(cycles("<bd <sn cp>>", 4), ["0-1:36", "1-2:38", "2-3:36", "3-4:39"]);
    assert_eq!(cycles("[<bd sn> hh]", 2), ["0-1/2:36 1/2-1:42", "1-3/2:38 3/2-2:42"]);
    assert_eq!(cycles("<bd sn>*2", 2), ["0-1/2:36 1/2-1:38", "1-3/2:36 3/2-2:38"]);
    assert_eq!(cycles("<bd sn cp>*2", 3), ["0-1/2:36 1/2-1:38", "1-3/2:39 3/2-2:36", "2-5/2:38 5/2-3:39"]);
    assert_eq!(cycles("<bd@3 sn>", 4), ["0-3:36", "", "", "3-4:38"]);
    // Chords of sequences in angles, each at its own pace.
    assert_eq!(cycles("<bd sn, hh oh cp>", 2), ["0-1:36 0-1:42", "1-2:38 1-2:46"]);
}

#[test]
fn slowing_spans_cycles_and_strikes_once() {
    assert_eq!(cycle("bd/2", 0), ["0-2:36"]);
    assert!(cycle("bd/2", 1).is_empty(), "struck where it starts, not again");
    assert_eq!(cycle("[bd sn]/2", 1), ["1-2:38"]);
    assert_eq!(cycle("[bd/2 sn]", 0), ["0-1:36", "1/2-1:38"]);
    assert_eq!(cycle("[bd/2 sn]", 1), ["3/2-2:38"]);
}

#[test]
fn euclid_rhythms_match_the_known_table() {
    let lit = |text: &str, steps: i64| -> String {
        let hits = cycle(text, 0);
        (0..steps)
            .map(|j| {
                let at = frac(Rat::new(i128::from(j), i128::from(steps)).unwrap());
                if hits.iter().any(|h| h.starts_with(&format!("{at}-"))) { 'x' } else { '.' }
            })
            .collect()
    };
    for (hits, steps, want) in [
        (3, 8, "x..x..x."),
        (5, 8, "x.xx.xx."),
        (7, 16, "x..x.x.x..x.x.x."),
        (2, 5, "x.x.."),
        // Strudel's, not Toussaint's x.xx the step sequencer draws.
        (3, 4, "xxx."),
        (5, 12, "x..x.x..x.x."),
        (9, 16, "x.xx.x.x.xx.x.x."),
    ] {
        assert_eq!(lit(&format!("bd({hits},{steps})"), steps), want, "({hits},{steps})");
    }
    // Strudel's own example: rim(3,8,1) is `- rim - - rim - - rim`.
    assert_eq!(lit("bd(3,8,1)", 8), ".x..x..x");
    // Negative hits play the gaps, as Strudel's do.
    assert_eq!(lit("bd(-3,8)", 8), ".xx.xx.x");
    assert_eq!(lit("bd(7,8)", 8), "xxxxxxx.");
    assert_eq!(cycle("bd(3,8)", 0)[0], "0-1/8:36", "a hit lasts its step");
    // A group takes the value it has while each hit sounds: `struct`.
    assert_eq!(cycle("[bd sn](3,8)", 0), ["0-1/8:36", "3/8-1/2:36", "3/4-7/8:38"]);
    assert_eq!(cycle("<bd sn>(3,8)", 1), ["1-9/8:38", "11/8-3/2:38", "7/4-15/8:38"]);
    assert!(cycle("bd(0,8)", 0).is_empty());
}

#[test]
fn a_random_drop_is_the_same_every_reading_and_varies_by_bar() {
    let bars = |text: &str| (0..RANDOM_BARS).map(|c| cycle(text, c)).collect::<Vec<_>>();
    let first = bars("hh*16?");
    assert_eq!(first, bars("hh*16?"), "seeded: the same every time");
    let kept: usize = first.iter().map(Vec::len).sum();
    assert!(kept > 16 && kept < 48, "about half of 64 kept, got {kept}");
    assert!(first.windows(2).any(|w| w[0].len() != w[1].len() || w[0] != w[1]), "the bars differ");
    assert_eq!(cycle("hh*8?0", 0).len(), 8, "?0 drops nothing");
    assert!(cycle("hh*8?1", 0).is_empty(), "?1 drops everything");
    // Two `?`s are two coins.
    let two = cycle("[hh*16?, sn*16?]", 0);
    let hats: Vec<_> = two.iter().filter(|e| e.ends_with(":42")).map(|e| e.split(':').next().unwrap().to_string()).collect();
    let snares: Vec<_> = two.iter().filter(|e| e.ends_with(":38")).map(|e| e.split(':').next().unwrap().to_string()).collect();
    assert_ne!(hats, snares, "each ? has its own seed");
    assert_eq!(Pattern::read("hh*8?", &GM).unwrap().period, RANDOM_BARS);
}

#[test]
fn the_period_is_how_long_the_pattern_takes_to_come_round() {
    let period = |text: &str| Pattern::read(text, &GM).unwrap().period;
    assert_eq!(period("bd sn"), 1);
    assert_eq!(period("<bd sn cp>"), 3);
    assert_eq!(period("<bd sn> <hh oh cp>"), 6);
    assert_eq!(period("bd/2"), 2);
    assert_eq!(period("[bd sn]/3"), 3);
    assert_eq!(period("<bd sn>*2"), 1);
    assert_eq!(period("<bd sn cp>*2"), 3);
    assert_eq!(period("bd*1.5"), 2);
    assert_eq!(period("<bd sn cp oh>"), 4);
    assert_eq!(period("<bd sn cp oh hh> <bd sn cp oh hh lt mt ht rd cr cy ride crash>/3"), MAX_PERIOD);
    // The period is honest: a pattern read one period later plays the same.
    for text in ["<bd sn cp>*2", "bd*1.5 <hh oh>", "[bd sn]/3", "<bd <sn cp>> <hh oh>(3,8,1)"] {
        let p = Pattern::read(text, &GM).unwrap();
        let all = p.events(Rat::int(2 * p.period)).unwrap();
        let shift = Rat::int(p.period);
        let (a, b): (Vec<eval::Hap>, Vec<eval::Hap>) = all.into_iter().partition(|h| h.whole.0 < shift);
        let moved: Vec<_> = b.iter().map(|h| (h.whole.0.sub(shift).unwrap(), h.note)).collect();
        assert_eq!(a.iter().map(|h| (h.whole.0, h.note)).collect::<Vec<_>>(), moved, "{text}");
    }
}

#[test]
fn notes_land_on_ticks_and_loop_one_time_round() {
    let bar = 3840;
    let p = Pattern::read("bd*2 [~ sn] hh*4", &GM).unwrap();
    let (notes, looped) = p.notes(bar, 4 * bar).unwrap();
    assert_eq!(looped, Some(bar));
    let got: Vec<_> = notes.iter().map(|n| (n.start_tick, n.duration_ticks, n.note)).collect();
    assert_eq!(
        got,
        [(0, 640, 36), (640, 640, 36), (1920, 640, 38), (2560, 320, 42), (2880, 320, 42), (3200, 320, 42), (3520, 320, 42)]
    );
    assert!(notes.iter().all(|n| n.velocity == VELOCITY));
    // Thirds round to the nearest tick.
    let (notes, _) = Pattern::read("bd*3", &GM).unwrap().notes(bar, bar).unwrap();
    assert_eq!(notes.iter().map(|n| n.start_tick).collect::<Vec<_>>(), [0, 1280, 2560]);
    // A clip shorter than one time round plays what it holds, unlooped.
    let (notes, looped) = Pattern::read("<bd sn cp>", &GM).unwrap().notes(bar, 2 * bar).unwrap();
    assert_eq!(looped, None);
    assert_eq!(notes.iter().map(|n| n.note).collect::<Vec<_>>(), [36, 38]);
    // Two of one drum struck together are one note.
    let (notes, _) = Pattern::read("[bd, bd]", &GM).unwrap().notes(bar, bar).unwrap();
    assert_eq!(notes.len(), 1);
    // A new clip is whole times round and at least four bars.
    assert_eq!(Pattern::read("bd", &GM).unwrap().new_clip_bars(), 4);
    assert_eq!(Pattern::read("<bd sn cp>", &GM).unwrap().new_clip_bars(), 6);
    assert_eq!(Pattern::read("bd/8", &GM).unwrap().new_clip_bars(), 8);
}
