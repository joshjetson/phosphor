//! Late Night Tape — warm, dark, soft lo-fi drums.
//!
//! Seventeen sounds from C2: three deep, round kicks, five dark snares and a
//! clap, four closed hats, an open hat, a shaker, and two soft found sounds.
//! Built from the lo-fi library's own characters — its deepest kicks, its
//! darkest and roomiest snares, its loose hats — see [`super::lofi`] for
//! how, and for the layout, the hi-hat and the panel the kits share.

use super::super::roles::DrumRole;
use super::lofi::{self, Family, Kit, Part, Table};
use super::stage;

mod hats;
mod kicks;
mod perc;
mod snares;

/// Late Night Tape, as the type the shared stage finds its table by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tape;

impl Table for Tape {
    const KIT: &'static Kit = &KIT;
    const PARTS: &'static [Part<Self>] = &Part::EVERY;
}

/// The kit's runs, and the sound that plays each part.
static KIT: Kit = Kit::new(
    [&kicks::KICKS, &snares::SNARES, &snares::CLAPS, &hats::HATS, &hats::OPEN, &hats::SHAKERS, &perc::PERC],
    &[
        // The kick nearest the middle of all the kicks, and the deepest.
        (DrumRole::Kick, Family::Kick, "felt"),
        (DrumRole::AltKick, Family::Kick, "long-sub"),
        // The largest snare character, which is also the most typical, and
        // the next most typical.
        (DrumRole::Snare, Family::Snare, "dusty-crack"),
        (DrumRole::AltSnare, Family::Snare, "warm-body"),
        (DrumRole::Clap, Family::Clap, "slow-hands"),
        // The most typical closed hat, and the tightest.
        (DrumRole::ClosedHat, Family::Hat, "worn"),
        (DrumRole::PedalHat, Family::Hat, "tick-thump"),
        (DrumRole::OpenHat, Family::Open, "worn-open"),
    ],
);

/// Whether a panel control does anything on Late Night Tape: every strip
/// but the toms', the cowbell's and the cymbals'.
pub(crate) fn is_live(index: usize) -> bool {
    lofi::is_live(&KIT, index)
}

/// The note that plays `role` on Late Night Tape. It has no rim, toms or
/// cymbals.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    lofi::role_note::<Tape>(role)
}
