//! How a typed line is held against one sound, and what it is worth.

use super::words::{split, Quality, Typed};
use super::Entry;

/// How a sound met the line, best last: what the list is sorted by first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Every word met, one of them only with a typo.
    Typo,
    /// Every word met, one of them only inside another word.
    Inside,
    /// Every word met as a whole word or the start of one.
    Word,
    /// The name starts with the line.
    NameStart,
    /// The name is the line.
    Name,
}

/// A typed line, cut into its words once a keystroke.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    words: Vec<Typed>,
    /// The words joined by single spaces, for the name.
    line: String,
}

impl Query {
    #[must_use]
    pub fn new(text: &str) -> Self {
        let words: Vec<String> = split(text).collect();
        Self { line: words.join(" "), words: words.iter().map(|w| Typed::new(w)).collect() }
    }

    /// Nothing to look for: the line is empty, or only spaces and marks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The words, lower case — what the list lights in a name.
    pub fn words(&self) -> impl Iterator<Item = &[u8]> {
        self.words.iter().map(|w| w.word.as_slice())
    }
}

/// How `entry` met `query` — its tier, and how much of the meeting was on
/// its name rather than its bank or tags — or `None` when a word of the
/// line meets nothing of it. Typos are forgiven when `typos` says.
#[must_use]
pub fn score(entry: &Entry, query: &Query, typos: bool) -> Option<(Tier, u8)> {
    let mut worst = Quality::Whole;
    let mut weight = 0u8;
    for word in &query.words {
        let (quality, field) = entry.words.best(word, typos)?;
        worst = worst.min(quality);
        weight = weight.saturating_add((quality as u8 + 1) * field.weight());
    }
    let name = entry.words.name();
    let tier = if name == query.line {
        Tier::Name
    } else if name.starts_with(query.line.as_str()) {
        Tier::NameStart
    } else {
        match worst {
            Quality::Whole | Quality::Prefix => Tier::Word,
            Quality::Inside => Tier::Inside,
            Quality::Typo => Tier::Typo,
        }
    };
    Some((tier, weight))
}

#[cfg(test)]
mod tests {
    use super::super::{factory, Kind};
    use super::*;
    use crate::state::InstrumentType;

    fn entry(name: &str, owner: &str, bank: &str) -> Entry {
        let target = super::super::Target::Sound(crate::sound_ref::Resolved::Factory(InstrumentType::Juno60, 0));
        Entry::new(target, Kind::Patch, name.into(), owner.into(), bank.into(), "")
    }

    fn tier(e: &Entry, typed: &str) -> Option<Tier> {
        score(e, &Query::new(typed), true).map(|(t, _)| t)
    }

    /// The owner's order: the exact name, then a name that starts with the
    /// line, then whole words, then inside, then typos.
    #[test]
    fn the_tiers() {
        let brass = entry("BRASS", "Juno-60", "1");
        let brass2 = entry("Brass 2", "Juno-60", "1");
        let soft = entry("Soft Brass", "Juno-60", "1");
        let ebrass = entry("Ebrass", "Juno-60", "1");
        assert_eq!(tier(&brass, "brass"), Some(Tier::Name));
        assert_eq!(tier(&brass2, "brass"), Some(Tier::NameStart));
        assert_eq!(tier(&soft, "brass"), Some(Tier::Word));
        assert_eq!(tier(&ebrass, "brass"), Some(Tier::Inside));
        assert_eq!(tier(&soft, "brsas"), Some(Tier::Typo));
        assert!(Tier::Name > Tier::NameStart && Tier::NameStart > Tier::Word && Tier::Word > Tier::Inside);
        assert!(Tier::Inside > Tier::Typo);
    }

    /// Every word must meet something, across the name, the instrument and
    /// the bank: `dx7 bass` is the DX7's basses and nobody else's.
    #[test]
    fn every_word_must_meet() {
        let pad = entry("Warm Strings", "Prophet-6", "motion pads");
        assert_eq!(tier(&pad, "warm pad"), Some(Tier::Word));
        assert_eq!(tier(&pad, "warm bass"), None);
        assert!(tier(&pad, "prophet warm").is_some());
        let hits = factory()
            .entries
            .iter()
            .filter(|e| score(e, &Query::new("dx7 bass"), false).is_some())
            .map(|e| e.instrument())
            .collect::<Vec<_>>();
        assert!(hits.len() > 20, "only {} DX7 basses", hits.len());
        assert!(hits.iter().all(|&i| i == Some(InstrumentType::DX7)));
    }

    /// A match on the name outweighs the same match on the bank.
    #[test]
    fn the_name_outweighs_the_bank() {
        let named = entry("Pad", "CS-80", "");
        let filed = entry("Dream", "CS-80", "pad");
        let (_, on_name) = score(&named, &Query::new("pad"), false).unwrap();
        let (_, on_bank) = score(&filed, &Query::new("pad"), false).unwrap();
        assert!(on_name > on_bank);
    }

    #[test]
    fn an_empty_line_is_empty() {
        assert!(Query::new("").is_empty());
        assert!(Query::new("  - ").is_empty());
        assert!(!Query::new("a").is_empty());
    }
}
