//! What the ruler says: what each row is for, what a typed value means,
//! and — after a change — which bars it changed and which it left alone.
//!
//! The rule every DAW shares is that the tempo and signature at bar 1 are
//! the song's own, and a point at a later bar changes things from there on.
//! A player who types 140 at bar 1 and hears the whole song speed up has
//! not been told that rule; so every change here is said with the bars it
//! reaches, and every row that holds nothing yet says what it is for.

use phosphor_core::tempo_map::{bpm_words, Signature, TempoMap};

use super::{at_words, point_at, ramp_words, short_bar_words, RulerRow};
use crate::chords::ChordTrack;

/// Most messages fit one line of the smallest terminal.
const LINE: usize = 60;

/// A signature as typed on the signature row: `3/4`, `3 4`, `3-4`, `3:4`
/// — or a bare `3`, which keeps the note value in force (`3` on a 4/4 is
/// 3/4, on a 6/8 is 3/8), as a player saying "three" means three beats.
pub fn read_signature(text: &str, in_force: Signature) -> Result<Signature, &'static str> {
    match text.trim().parse::<u8>() {
        Ok(num) => Signature::new(num, in_force.den).ok_or(Signature::SAY),
        Err(_) => Signature::parse(text),
    }
}

/// The modal's title for `a` on `row` at `tick`: whether the value is the
/// song's own or a change from a later bar, said before it is typed.
#[must_use]
pub fn value_title(map: &TempoMap, row: RulerRow, tick: i64) -> String {
    match row {
        RulerRow::Tempo if tick == 0 => " song tempo \u{00b7} from bar 1 ".to_string(),
        RulerRow::Tempo => format!(" tempo from {} ", at_words(map, tick)),
        RulerRow::Signature if tick == 0 => " time sig \u{00b7} from bar 1 ".to_string(),
        RulerRow::Signature => format!(" time sig from {} ", at_words(map, tick)),
        RulerRow::Chords => format!(" chord at {} ", at_words(map, tick)),
        RulerRow::Section => format!(" section at {} ", at_words(map, tick)),
    }
}

/// "until bar 17", when another point on the row follows the one at `tick`.
fn until(map: &TempoMap, next: Option<i64>) -> String {
    next.map(|t| format!(" until {}", at_words(map, t))).unwrap_or_default()
}

/// What stays as `value` from `from` up to the point at `to`, said by its
/// bars — "bars 1–8 stay 120", "bar 8 stays 120" — or, when either end is
/// in the middle of a bar, "120 before it".
fn kept_words(map: &TempoMap, from: i64, to: i64, value: &str) -> String {
    let first = map.bar_at(from) + 1;
    let last = map.bar_at(to - 1) + 1;
    match (map.is_bar_line(from) && map.is_bar_line(to), first == last) {
        (true, true) => format!("bar {first} stays {value}"),
        (true, false) => format!("bars {first}\u{2013}{last} stay {value}"),
        (false, _) => format!("{value} before it"),
    }
}

/// The longest of `choices` that fits a line, or the last (shortest).
#[must_use]
pub fn fitting(choices: Vec<String>) -> String {
    let last = choices.last().cloned().unwrap_or_default();
    choices.into_iter().find(|s| s.chars().count() <= LINE).unwrap_or(last)
}

/// What a tempo set at `tick` did, from the map after it: at bar 1 the
/// song's tempo — "song tempo now 140 · every bar" — and later a change
/// that leaves the bars before it alone — "tempo 140 from bar 9 · bars
/// 1–8 stay 120".
#[must_use]
pub fn tempo_set_words(map: &TempoMap, tick: i64) -> String {
    let tempos = map.tempos();
    let Some(index) = point_at(map, RulerRow::Tempo, tick) else { return String::new() };
    let bpm = bpm_words(tempos[index].centibpm);
    let next = tempos.get(index + 1).map(|p| p.tick);
    // A point that ramps is not held until the next: it is said the way
    // every ramp is said, "(ramps to 180)".
    let onward = match ramp_words(map, index) {
        ramp if ramp.is_empty() => until(map, next),
        ramp => ramp,
    };
    if index == 0 {
        return match next {
            None => format!("song tempo now {bpm} \u{00b7} every bar"),
            Some(_) => format!("song tempo now {bpm}{onward}"),
        };
    }
    let before = tempos[index - 1];
    let was = bpm_words(before.centibpm);
    let kept = if before.ramp {
        format!("ramps from {was} to it")
    } else {
        kept_words(map, before.tick, tick, &was)
    };
    let at = at_words(map, tick);
    fitting(vec![
        format!("tempo {bpm} from {at}{onward} \u{00b7} {kept}"),
        format!("tempo {bpm} from {at} \u{00b7} {kept}"),
        format!("tempo {bpm} from {at}"),
    ])
}

/// How a signature's bar is counted, in words: "3 beats a bar", "6
/// eighths a bar".
fn bar_words(sig: Signature) -> String {
    let unit = match sig.den {
        2 => "halves",
        8 => "eighths",
        16 => "sixteenths",
        _ => "beats",
    };
    format!("{} {unit} a bar", sig.num)
}

/// What a signature set at `tick` did, from the map after it: a bar cut
/// short first (never a surprise), else the bars it now counts and the
/// bars it left alone — "3/4 for the whole song · 3 beats a bar", "6/8
/// from bar 5 · bars 1–4 stay 4/4".
#[must_use]
pub fn signature_set_words(map: &TempoMap, tick: i64) -> String {
    if let Some(words) = short_bar_words(map) {
        return words;
    }
    let meters = map.meters();
    let Some(index) = point_at(map, RulerRow::Signature, tick) else { return String::new() };
    let sig = meters[index].sig;
    let next = meters.get(index + 1).map(|p| p.tick);
    if index == 0 {
        return match next {
            None => format!("{sig} for the whole song \u{00b7} {}", bar_words(sig)),
            Some(_) => format!("{sig} from bar 1{} \u{00b7} {}", until(map, next), bar_words(sig)),
        };
    }
    let kept = kept_words(map, meters[index - 1].tick, tick, &meters[index - 1].sig.to_string());
    let at = at_words(map, tick);
    fitting(vec![
        format!("{sig} from {at}{} \u{00b7} {kept}", until(map, next)),
        format!("{sig} from {at} \u{00b7} {kept}"),
        format!("{sig} from {at}"),
    ])
}

/// Whether `row` holds nothing of the player's yet: no sections, no
/// chords, or only bar 1's own tempo or signature. Such a row says what it
/// is for ([`row_help`]).
#[must_use]
pub fn row_is_bare(map: &TempoMap, chords: &ChordTrack, row: RulerRow) -> bool {
    match row {
        RulerRow::Section => map.sections().is_empty(),
        RulerRow::Tempo => map.tempos().len() <= 1,
        RulerRow::Signature => map.meters().len() <= 1,
        RulerRow::Chords => chords.is_empty(),
    }
}

/// What a bare row is for and the key that starts it, in one line written
/// after whatever the row shows — after the song's own `♩120` and `4/4`.
#[must_use]
pub fn row_help(row: RulerRow) -> &'static str {
    match row {
        RulerRow::Section => "name the song's parts \u{00b7} a names one from this bar",
        RulerRow::Tempo => "the whole song \u{00b7} l to a later bar, a changes it there",
        RulerRow::Signature => "the whole song \u{00b7} l to a later bar, a changes it there",
        RulerRow::Chords => "the song's chords \u{00b7} a writes one \u{00b7} f: this track follows",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ruler::{set_signature, set_tempo};

    const BAR: i64 = 4 * 960;

    #[test]
    fn a_tempo_at_bar_1_is_the_song_and_later_ones_say_what_stays() {
        let map = set_tempo(&TempoMap::default(), 0, 14_000);
        assert_eq!(tempo_set_words(&map, 0), "song tempo now 140 \u{00b7} every bar");
        let map = set_tempo(&TempoMap::default(), 8 * BAR, 14_000);
        assert_eq!(tempo_set_words(&map, 8 * BAR), "tempo 140 from bar 9 \u{00b7} bars 1\u{2013}8 stay 120");
        let map = set_tempo(&map, 16 * BAR, 9_000);
        assert_eq!(tempo_set_words(&map, 8 * BAR), "tempo 140 from bar 9 until bar 17 \u{00b7} bars 1\u{2013}8 stay 120");
        assert_eq!(tempo_set_words(&map, 0), "song tempo now 120 until bar 9");
        let map = set_tempo(&TempoMap::default(), BAR, 14_000);
        assert_eq!(tempo_set_words(&map, BAR), "tempo 140 from bar 2 \u{00b7} bar 1 stays 120");
        // A ramping point is said as a ramp, never as held.
        let map = set_tempo(&TempoMap::default(), 8 * BAR, 18_000);
        let (map, _) = crate::state::ruler::toggle_ramp(&map, 0).unwrap();
        assert_eq!(tempo_set_words(&map, 0), "song tempo now 120 (ramps to 180)");
        let map = set_tempo(&set_tempo(&map, 4 * BAR, 14_000), 12 * BAR, 9_000);
        let (map, _) = crate::state::ruler::toggle_ramp(&map, 8 * BAR).unwrap();
        assert_eq!(tempo_set_words(&map, 8 * BAR), "tempo 180 from bar 9 (ramps to 90) \u{00b7} bars 5\u{2013}8 stay 140");
        let map = set_tempo(&TempoMap::default(), BAR + 960, 14_000);
        assert_eq!(tempo_set_words(&map, BAR + 960), "tempo 140 from bar 2.2 \u{00b7} 120 before it");
    }

    #[test]
    fn a_signature_says_how_its_bars_count_and_what_stays() {
        let three = Signature::new(3, 4).unwrap();
        let map = set_signature(&TempoMap::default(), 0, three);
        assert_eq!(signature_set_words(&map, 0), "3/4 for the whole song \u{00b7} 3 beats a bar");
        let map = set_signature(&TempoMap::default(), 4 * BAR, Signature::new(6, 8).unwrap());
        assert_eq!(signature_set_words(&map, 4 * BAR), "6/8 from bar 5 \u{00b7} bars 1\u{2013}4 stay 4/4");
    }

    #[test]
    fn a_signature_is_read_however_it_is_typed() {
        let four = Signature::COMMON;
        for typed in ["3/4", "3 4", "3-4", "3:4", " 3 / 4 ", "3"] {
            assert_eq!(read_signature(typed, four), Ok(Signature::new(3, 4).unwrap()), "{typed:?}");
        }
        assert_eq!(read_signature("5", Signature::new(6, 8).unwrap()), Ok(Signature::new(5, 8).unwrap()));
        for bad in ["34", "3/5", "x", "", "0"] {
            assert!(read_signature(bad, four).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn every_word_fits_a_line() {
        for row in RulerRow::ALL {
            assert!(row_help(row).chars().count() <= LINE, "{row:?}'s help is too long");
        }
        let mut map = TempoMap::default();
        for bar in [129, 133] {
            map = set_tempo(&map, bar * BAR + 960 * 2 + 240, 12_825);
        }
        let words = tempo_set_words(&map, 129 * BAR + 960 * 2 + 240);
        assert!(words.chars().count() <= LINE, "{words}");
        assert!(format!("{} \u{00b7} a again", Signature::SAY).chars().count() <= LINE);
    }
}
