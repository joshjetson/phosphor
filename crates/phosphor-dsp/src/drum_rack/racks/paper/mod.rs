//! Paper Room — soft drums under found sounds.
//!
//! Fifteen sounds from C2: three soft kicks and thuds, four crisp and airy
//! snares, a finger snap, three hats, and four found sounds — keys, glass
//! and coins. Built from the characters left once the other two lo-fi kits
//! had theirs: the thuds and soft subs, the lighter snares, the snaps, the
//! airy hats and the lo-fi library's found sounds — see [`super::lofi`] for
//! how, and for the layout, the hi-hat and the panel the kits share. It has
//! no open hat and no shaker.

use super::super::roles::DrumRole;
use super::lofi::{self, Family, Kit, Part, Table};
use super::stage;

mod hats;
mod kicks;
mod perc;
mod snares;

/// Paper Room, as the type the shared stage finds its table by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paper;

impl Table for Paper {
    const KIT: &'static Kit = &KIT;
    const PARTS: &'static [Part<Self>] = &Part::EVERY;
}

/// The kit's runs, and the sound that plays each part.
static KIT: Kit = Kit::new(
    [&kicks::KICKS, &snares::SNARES, &snares::SNAPS, &hats::HATS, &[], &[], &perc::PERC],
    &[
        // The largest kick character, and the one nearest the middle of
        // all the kicks.
        (DrumRole::Kick, Family::Kick, "old-sampler"),
        (DrumRole::AltKick, Family::Kick, "beating"),
        // The largest snare character, and the most typical.
        (DrumRole::Snare, Family::Snare, "cardboard"),
        (DrumRole::AltSnare, Family::Snare, "flam"),
        (DrumRole::Clap, Family::Clap, "finger-snap"),
        // The tightest hat is also the most typical, so it is the pedal.
        // With no open hat, the loosest hat plays that part, which keeps
        // every sequencer row on a sound of this kit.
        (DrumRole::ClosedHat, Family::Hat, "over-bass"),
        (DrumRole::PedalHat, Family::Hat, "gated-dust"),
        (DrumRole::OpenHat, Family::Hat, "airy"),
    ],
);

/// Whether a panel control does anything on Paper Room: no open hat, so
/// its fader and decay are dead with the toms', the cowbell's and the
/// cymbals'.
pub(crate) fn is_live(index: usize) -> bool {
    lofi::is_live(&KIT, index)
}

/// The note that plays `role` on Paper Room. It has no rim, toms or
/// cymbals.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    lofi::role_note::<Paper>(role)
}
