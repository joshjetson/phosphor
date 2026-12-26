//! `/` in the browser: what the typed text finds among the instruments, the
//! kits and every factory patch name.
//!
//! Every built-in bank together is about fifteen hundred names, so the
//! search runs once a letter, into a list the drawing reads — never once a
//! frame.

use crate::state::InstrumentType;

use super::cards::card_for;
use super::catalog::{family_picks, patch_name, patches, synths, tidy, Family, Pick};

/// Where `wanted` (already lower case) first appears in `text`, any case:
/// the character it starts at and how many it runs, for lighting the
/// matched letters. `None` when it does not.
#[must_use]
pub fn find(text: &str, wanted: &str) -> Option<(usize, usize)> {
    if wanted.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let at = lower.find(wanted)?;
    Some((lower[..at].chars().count(), wanted.chars().count()))
}

/// Whether a pick answers the text — by its name, and a whole instrument or
/// kit by the few words and the tags on its card too, so `bass` finds the
/// Little Phatty as well as every patch called bass.
#[must_use]
pub fn matches(pick: Pick, wanted: &str) -> bool {
    if find(&pick.label(), wanted).is_some() {
        return true;
    }
    let whole = !pick.is_patch() || matches!(pick, Pick::Sound { instrument: InstrumentType::DrumRack, .. });
    if pick.plugin().is_some() || !whole {
        return false;
    }
    let card = card_for(pick);
    find(card.line, wanted).is_some() || card.tags.iter().any(|t| find(t, wanted).is_some())
}

/// Everything built in that answers the text: first the instruments whose
/// own name it is — `organ` puts the B3 Organ at the top, not after every
/// other synth's organ patches — then, in browser order, each synth and its
/// matching patches under it; the kits; the sampler; the track kinds.
/// Recents, favourites and plugins are filtered where they are listed —
/// they are short, and the player's.
#[must_use]
pub fn hits(wanted: &str) -> Vec<Pick> {
    let named: Vec<Pick> =
        synths().map(Pick::instrument).filter(|whole| find(&whole.label(), wanted).is_some()).collect();
    let mut found = named.clone();
    for instrument in synths() {
        let whole = Pick::instrument(instrument);
        if matches(whole, wanted) && !named.contains(&whole) {
            found.push(whole);
        }
        found.extend(
            patches(instrument)
                .filter(|&p| patch_name(instrument, p).is_some_and(|name| find(&tidy(name), wanted).is_some()))
                .map(|patch| Pick::Sound { instrument, patch: Some(patch) }),
        );
    }
    for family in [Family::Drums, Family::Samplers, Family::Tracks] {
        found.extend(family_picks(family).into_iter().filter(|&p| matches(p, wanted)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The matched letters are found in any case, at the place they are.
    #[test]
    fn find_is_any_case_and_says_where() {
        assert_eq!(find("Fat BASS 2", "bass"), Some((4, 4)));
        assert_eq!(find("Juno-60", "x"), None);
        assert_eq!(find("anything", ""), None);
    }

    /// `bass` finds patches across the banks, the kit whose card names
    /// basses, and the mono synth tagged for them — and every hit answers.
    #[test]
    fn bass_finds_patches_instruments_and_kits() {
        let found = hits("bass");
        assert!(found.len() > 50, "only {} hits", found.len());
        assert!(found.contains(&Pick::instrument(InstrumentType::LittlePhatty)), "the tag was not searched");
        assert!(found.iter().any(|p| p.instrument_type() == Some(InstrumentType::DX7) && p.is_patch()));
        assert!(found.iter().all(|&p| matches(p, "bass")));
        assert!(hits("zzzz").is_empty());
    }

    /// An instrument whose name answers comes before every patch that
    /// does: `organ` finds the organ first.
    #[test]
    fn an_instrument_by_name_comes_first() {
        assert_eq!(hits("organ").first(), Some(&Pick::instrument(InstrumentType::B3)));
        let juno = hits("juno");
        assert_eq!(&juno[..2], &[Pick::instrument(InstrumentType::Juno60), Pick::instrument(InstrumentType::Juno106)]);
    }
}
