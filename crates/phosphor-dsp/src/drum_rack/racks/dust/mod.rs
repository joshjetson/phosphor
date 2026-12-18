//! Dust Knock — boom bap drums with the dust still on them.
//!
//! Fifteen sounds from C2: four short kicks that knock rather than boom,
//! five snares with a body and a crack, four dusty closed hats and a loose
//! open one, and a pair of sticks. Built from the boom bap library's
//! characters — its knocking kicks, its snares, its hats sampled off records
//! with the low end still under them — see [`super::lofi`] for how, and for
//! the layout, the hi-hat and the panel the kits share. It has no clap and
//! no shaker: the references' snares do that job.

use super::super::roles::DrumRole;
use super::lofi::{self, Family, Kit, Part, Table};
use super::stage;

mod hats;
mod kicks;
mod perc;
mod snares;

/// Dust Knock, as the type the shared stage finds its table by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dust;

impl Table for Dust {
    const KIT: &'static Kit = &KIT;
    const PARTS: &'static [Part<Self>] = &Part::EVERY;
}

/// The kit's runs, and the sound that plays each part.
static KIT: Kit = Kit::new(
    [&kicks::KICKS, &snares::SNARES, &[], &hats::HATS, &hats::OPEN, &[], &perc::PERC],
    &[
        // The knock is the largest kick character, and the kit's reason
        // to be; the boom bap kick is nearest the middle of all the kicks.
        (DrumRole::Kick, Family::Kick, "knock"),
        (DrumRole::AltKick, Family::Kick, "boom-bap"),
        // The largest snare character, which is also the most typical, and
        // the next most typical.
        (DrumRole::Snare, Family::Snare, "head-wires"),
        (DrumRole::AltSnare, Family::Snare, "rim-crack"),
        // The most typical closed hat, and the tightest.
        (DrumRole::ClosedHat, Family::Hat, "noise-fm"),
        (DrumRole::PedalHat, Family::Hat, "crushed"),
        (DrumRole::OpenHat, Family::Open, "chatter"),
        (DrumRole::Rim, Family::Perc, "sticks"),
    ],
);

/// Whether a panel control does anything on Dust Knock: no clap or shaker,
/// so the clap's fader is dead with the toms', the cowbell's and the
/// cymbals'.
pub(crate) fn is_live(index: usize) -> bool {
    lofi::is_live(&KIT, index)
}

/// The note that plays `role` on Dust Knock. It has no clap, toms or
/// cymbals.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    lofi::role_note::<Dust>(role)
}
