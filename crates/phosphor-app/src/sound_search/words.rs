//! The words a sound is found by, and how one typed word meets one of them.
//!
//! Every sound's words are cut and lower-cased once, when the library is
//! built, into one string per sound with the words' places beside it — so
//! a keystroke compares bytes and never cases, splits or allocates. Words
//! are runs of letters and digits: `E.PIANO 1` is `e`, `piano` and `1`,
//! and the whole run squashed, `epiano1`, is kept too, so `epiano` and
//! `juno106` find what a player would spell that way.

/// Where a word came from, and what a match on it is worth: the sound's
/// own name most, the instrument and the bank next, the tags least.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Owner,
    Bank,
    Tag,
}

impl Field {
    #[must_use]
    pub fn weight(self) -> u8 {
        match self {
            Self::Name => 3,
            Self::Owner | Self::Bank => 2,
            Self::Tag => 1,
        }
    }
}

/// How well one typed word meets one word of a sound, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    /// One or two letters wrong, missing, extra or swapped: `brsas`.
    Typo,
    /// Inside the word: `piano` in `epiano`.
    Inside,
    /// The start of the word: `bra` of `brass`.
    Prefix,
    /// The whole word.
    Whole,
}

/// The longest word compared letter by letter for a typo; past it the
/// rest is not looked at. Names are shorter than this.
const TYPO_SPAN: usize = 24;

/// One word's place in a sound's text.
#[derive(Debug, Clone, Copy)]
struct Place {
    start: u16,
    len: u8,
    field: Field,
}

/// One sound's words, ready to be met.
#[derive(Debug, Clone, Default)]
pub struct Words {
    /// Every word, lower case, back to back.
    text: Box<str>,
    places: Box<[Place]>,
    /// The name's words joined by single spaces: what a whole typed line
    /// is held against, for an exact name or the start of one.
    name: Box<str>,
    /// Which letters are anywhere in the words ([`letters`]): a typed
    /// word with a letter none of them has meets none of them, and most
    /// sounds are passed over on that one test.
    letters: u64,
}

/// One typed word, lower case, with its letters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub word: Vec<u8>,
    letters: u64,
}

impl Typed {
    #[must_use]
    pub fn new(word: &str) -> Self {
        let word = word.to_lowercase().into_bytes();
        Self { letters: letters(&word), word }
    }
}

/// The letters in `word` as a set of bits: one for each of a to z and 0
/// to 9, and one for everything else.
#[must_use]
fn letters(word: &[u8]) -> u64 {
    word.iter().fold(0, |set, &b| {
        set | 1 << match b {
            b'a'..=b'z' => b - b'a',
            b'0'..=b'9' => 26 + b - b'0',
            _ => 63,
        }
    })
}

/// How many typos are forgiven in a typed word this long: none under
/// four letters, one to six, two from seven.
#[must_use]
fn forgiven(len: usize) -> u32 {
    match len {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

/// The words of `text`, lower case.
pub fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

impl Words {
    /// The words of each `(field, text)`.
    #[must_use]
    pub fn new(parts: &[(Field, &str)]) -> Self {
        let mut text = String::new();
        let mut places = Vec::new();
        let mut push = |text: &mut String, word: &str, field: Field| {
            // A word longer than a place can say is cut: nothing is named
            // with two hundred letters in a row.
            let cut = (0..=word.len().min(usize::from(u8::MAX))).rev().find(|&i| word.is_char_boundary(i)).unwrap_or(0);
            let word = &word[..cut];
            if text.len() + word.len() > usize::from(u16::MAX) {
                return;
            }
            places.push(Place { start: text.len() as u16, len: word.len() as u8, field });
            text.push_str(word);
        };
        let mut name = String::new();
        for &(field, part) in parts {
            let words: Vec<String> = split(part).collect();
            for word in &words {
                push(&mut text, word, field);
            }
            // Not the tags': nobody types `synthanalogpoly`.
            if words.len() > 1 && field != Field::Tag {
                push(&mut text, &words.concat(), field);
            }
            if field == Field::Name {
                if !name.is_empty() && !words.is_empty() {
                    name.push(' ');
                }
                name.push_str(&words.join(" "));
            }
        }
        let letters = letters(text.as_bytes());
        Self { text: text.into(), places: places.into(), name: name.into(), letters }
    }

    fn word(&self, place: Place) -> &[u8] {
        let start = usize::from(place.start);
        &self.text.as_bytes()[start..start + usize::from(place.len)]
    }

    /// The best `typed` meets any word here: how well, and in which field —
    /// the better quality first, the weightier field among equals. Typos
    /// are looked for only when `typos` asks: they cost the most to find,
    /// and are wanted only when little else answers.
    #[must_use]
    pub fn best(&self, typed: &Typed, typos: bool) -> Option<(Quality, Field)> {
        // As many letters missing as typos are forgiven, at most: the one
        // test that passes most sounds over.
        let missing = (typed.letters & !self.letters).count_ones();
        if missing > if typos { forgiven(typed.word.len()) } else { 0 } {
            return None;
        }
        let mut best: Option<(Quality, Field)> = None;
        for &place in self.places.iter() {
            // A typo is forgiven in a name or a bank, which a player spells
            // from memory — not in the few words every sound is tagged with.
            let forgive = typos && matches!(place.field, Field::Name | Field::Bank);
            let Some(quality) = meet(self.word(place), &typed.word, forgive) else { continue };
            let better = best.is_none_or(|(q, f)| (quality, place.field.weight()) > (q, f.weight()));
            if better {
                best = Some((quality, place.field));
                if quality == Quality::Whole && place.field == Field::Name {
                    break;
                }
            }
        }
        best
    }

    /// The name's words, joined by single spaces.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// How well `typed` meets `word`, both lower case, or not at all. A typo
/// is looked for when `typos` asks, and only in four letters or more —
/// `pda` would meet half the library — two forgiven from seven
/// ([`forgiven`]). The first
/// letter has to be right, or swapped with the second: a word is rarely
/// begun wrong, and the rule keeps the search for typos to the words that
/// could be them.
#[must_use]
pub fn meet(word: &[u8], typed: &[u8], typos: bool) -> Option<Quality> {
    if typed.is_empty() {
        return None;
    }
    if word == typed {
        return Some(Quality::Whole);
    }
    if word.starts_with(typed) {
        return Some(Quality::Prefix);
    }
    // Two letters inside a word are found inside too many to mean anything.
    if typed.len() >= 3 && word.len() > typed.len() && word.windows(typed.len()).any(|w| w == typed) {
        return Some(Quality::Inside);
    }
    let allowed = forgiven(typed.len()) as usize;
    if !typos || allowed == 0 || word.len() < 2 {
        return None;
    }
    let begun = word[0] == typed[0] || (word[0] == typed[1] && word[1] == typed[0]);
    if !begun {
        return None;
    }
    // The whole word, or its start as long as what was typed: a typo in a
    // word not finished yet — `brsa` on the way to `brass`.
    let whole = word.len().abs_diff(typed.len()) <= allowed && within(word, typed, allowed);
    let start = word.len() > typed.len() && within(&word[..typed.len()], typed, allowed);
    (whole || start).then_some(Quality::Typo)
}

/// Whether `a` becomes `b` in at most `allowed` letters changed, added,
/// dropped or swapped with the next (the restricted Damerau distance), on
/// three rows of the stack: no allocation, whatever is typed.
fn within(a: &[u8], b: &[u8], allowed: usize) -> bool {
    let a = &a[..a.len().min(TYPO_SPAN)];
    let b = &b[..b.len().min(TYPO_SPAN)];
    if a.len().abs_diff(b.len()) > allowed {
        return false;
    }
    let allowed = allowed as u8;
    let mut before = [0u8; TYPO_SPAN + 1];
    let mut last = [0u8; TYPO_SPAN + 1];
    let mut row = [0u8; TYPO_SPAN + 1];
    for (j, cell) in last.iter_mut().enumerate().take(b.len() + 1) {
        *cell = j as u8;
    }
    for i in 1..=a.len() {
        row[0] = i as u8;
        let mut least = row[0];
        for j in 1..=b.len() {
            let cost = u8::from(a[i - 1] != b[j - 1]);
            let mut d = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            row[j] = d;
            least = least.min(d);
        }
        // Every way on is already too far.
        if least > allowed {
            return false;
        }
        before = last;
        last = row;
    }
    last[b.len()] <= allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn met(word: &[u8], typed: &[u8]) -> Option<Quality> {
        meet(word, typed, true)
    }

    #[test]
    fn the_qualities() {
        assert_eq!(met(b"brass", b"brass"), Some(Quality::Whole));
        assert_eq!(met(b"brass", b"bra"), Some(Quality::Prefix));
        assert_eq!(met(b"epiano", b"piano"), Some(Quality::Inside));
        assert_eq!(met(b"brass", b"brsas"), Some(Quality::Typo), "two letters swapped");
        assert_eq!(met(b"brass", b"brsa"), Some(Quality::Typo), "a typo before the word is finished");
        assert_eq!(met(b"strings", b"strngs"), Some(Quality::Typo), "a letter dropped");
        assert_eq!(met(b"bass", b"bas"), Some(Quality::Prefix));
        assert_eq!(met(b"pad", b"pda"), None, "three letters never forgive a typo");
        assert_eq!(met(b"brass", b"glass"), None, "two letters wrong in five");
        assert_eq!(met(b"strings", b"strimgz"), Some(Quality::Typo), "two forgiven from seven");
        assert_eq!(met(b"brass", b"rbass"), Some(Quality::Typo), "the first two swapped");
        assert_eq!(met(b"brass", b"crass"), None, "the first letter wrong");
        assert_eq!(met(b"bass", b""), None);
        assert_eq!(meet(b"brass", b"brsas", false), None, "a typo looked for unasked");
    }

    #[test]
    fn words_are_cut_and_squashed() {
        let words = Words::new(&[(Field::Name, "E.PIANO 1"), (Field::Owner, "Juno-106")]);
        assert_eq!(words.name(), "e piano 1");
        let best = |typed: &str, typos| words.best(&Typed::new(typed), typos);
        assert_eq!(best("epiano", false), Some((Quality::Prefix, Field::Name)));
        assert_eq!(best("juno106", false), Some((Quality::Whole, Field::Owner)));
        assert_eq!(best("piano", false), Some((Quality::Whole, Field::Name)));
        assert_eq!(best("zzz", true), None);
        assert_eq!(best("pianx", false), None, "a letter no word has");
        assert_eq!(best("pianx", true), Some((Quality::Typo, Field::Name)), "one forgiven");
    }

    /// The name wins over the bank where the same word is in both.
    #[test]
    fn the_name_outweighs_the_bank() {
        let words = Words::new(&[(Field::Bank, "pads"), (Field::Name, "pad")]);
        assert_eq!(words.best(&Typed::new("pad"), false), Some((Quality::Whole, Field::Name)));
    }
}
