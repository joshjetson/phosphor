//! Platinum Era — produced, mastered hip hop and R&B drums of the 2000s.
//!
//! Eighty-eight sounds in the manner of the one-shot packs a producer of that
//! decade worked from: drums that were recorded, layered, compressed,
//! saturated and mastered loud before anyone sequenced them. Not drum-machine
//! voices with a lo-fi stage on top, which is what a sine sweep and a noise
//! burst give.
//!
//! # How the sounds were made
//!
//! Each family was measured against a reference library of that era's
//! one-shots: per sound, a 24-band spectral envelope in 5 ms frames, the
//! onset transient, the body's pitch trajectory, decay times per band, crest
//! factor and loudness. Each family's references were then grouped into the
//! twelve characters they fall into — short punchy kicks, long sub kicks,
//! knocky ones, clicky ones, roomy ones, and so on — and the first sixty
//! sounds were built to land inside one character's measured region: near
//! its centre, never on any one recording. The other twenty-eight fill the
//! regions those sixty did not reach: the library was grouped again, finer,
//! and each new sound aims at a group of several references that sat far
//! from every sound the kit already had.
//!
//! **These are not anybody's samples.** Every sound is synthesis code, no
//! reference audio or per-file data is in this crate, and each sound is its
//! own topology — a swept resonator, a modal membrane, a layered stack, a
//! burst train into a plate, a two-plate hat — rather than one drum at
//! several settings. The shared parts are in [`stage`].
//!
//! # The pads
//!
//! All eighty-eight keys of a piano, A0 to C8, each family in one run: fifteen
//! kicks from A0, twenty-five snares, twenty-one claps, fourteen closed hats
//! and thirteen open hats up to C8. Every run goes the same way: its first
//! key is the shortest, tightest sound of the family, and each key up is
//! longer or bigger. Every note outside the keyboard is silent.
//!
//! Which of its notes plays a kit's main kick, snare, clap and hats — what a
//! sequencer lane or an imported MIDI file is pointed at — is [`role_note`].
//!
//! # The hi-hat
//!
//! The kit has one hi-hat. Any closed hat cuts a ringing open hat off, and so
//! does another open hat, which is how a sampler's mute group plays one.
//! Claps choke nothing: they are stacked on snares.
//!
//! # Velocity
//!
//! Velocity scales the sound down to a real ghost note, on the sampler-era
//! curve Basement Twelve uses. Every velocity is also its own take, a little
//! different from its neighbours, while the same hit twice is the same sound
//! — see [`stage::Studio::start`].
//!
//! # The panel
//!
//! LEVEL on the five strips, BD, SD, CP, CH and OH, mixes the families. TUNE
//! on BD and SD is a sampler's pitch slider: the sound plays faster or slower,
//! so pitch and length move together. DECAY on BD, CH and OH shortens each
//! sound by a share of its own length below the centre detent, and plays the
//! whole sound from the detent up — see [`stage::shorten`].
//!
//! # Loudness
//!
//! Every sound leaves through the same mastering limiter, set per sound to
//! the crest factor its references were mastered to, so each one peaks just
//! under its own full scale. The families are then mixed so that a solo kick
//! at full velocity sits a few decibels under the rack's ceiling and a whole
//! kit struck on one sample still clears it — the master limiter, not one
//! instrument, is where a track reaches 0 dBFS.

use super::super::roles::DrumRole;

mod claps;
mod hats;
mod kicks;
mod open_hats;
mod snare_heads;
mod snares;
#[cfg(test)]
mod tests;

use super::super::*;
use super::stage;
use super::stage::{Place, Runs, Sound};

/// The lowest of the kit's notes: A0, the bottom key of a piano.
pub(crate) const FIRST: u8 = 21;
/// The highest: C8, the top key.
pub(crate) const LAST: u8 = 108;

/// The five families, in the order they run up the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Kick,
    Snare,
    Clap,
    Hat,
    Open,
}

/// Where each family's run starts: each one follows the last, from A0.
const KICK_AT: u8 = FIRST;
const SNARE_AT: u8 = KICK_AT + kicks::KICKS.len() as u8;
const CLAP_AT: u8 = SNARE_AT + snares::SNARES.len() as u8;
const HAT_AT: u8 = CLAP_AT + claps::CLAPS.len() as u8;
const OPEN_AT: u8 = HAT_AT + hats::HATS.len() as u8;
// The runs fill the keyboard exactly: no key is silent and none is past C8.
const _: () = assert!(OPEN_AT as usize + open_hats::OPEN_HATS.len() == LAST as usize + 1);

impl Family {
    pub(crate) const ALL: [Self; 5] = [Self::Kick, Self::Snare, Self::Clap, Self::Hat, Self::Open];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Kick => "kick",
            Self::Snare => "snare",
            Self::Clap => "clap",
            Self::Hat => "hat",
            Self::Open => "openhat",
        }
    }

    pub(crate) fn sounds(self) -> &'static [Sound] {
        match self {
            Self::Kick => &kicks::KICKS,
            Self::Snare => &snares::SNARES,
            Self::Clap => &claps::CLAPS,
            Self::Hat => &hats::HATS,
            Self::Open => &open_hats::OPEN_HATS,
        }
    }

    /// The key the family's run starts on.
    pub(crate) fn first(self) -> u8 {
        match self {
            Self::Kick => KICK_AT,
            Self::Snare => SNARE_AT,
            Self::Clap => CLAP_AT,
            Self::Hat => HAT_AT,
            Self::Open => OPEN_AT,
        }
    }

    pub(crate) fn strip(self) -> Instrument {
        match self {
            Self::Kick => Instrument::Bd,
            Self::Snare => Instrument::Sd,
            Self::Clap => Instrument::Clap,
            Self::Hat => Instrument::ClosedHat,
            Self::Open => Instrument::OpenHat,
        }
    }

    /// How far under the drum the rest of its recording sits, and the
    /// lowest it reaches — see [`stage::Studio::bleed`]. Kicks were close-miked
    /// inside the shell; the hats' mics were high-passed above the kick.
    fn bleed(self) -> (f64, f64) {
        match self {
            Self::Kick => (0.004, 20.0),
            Self::Snare | Self::Clap => (0.006, 100.0),
            Self::Hat | Self::Open => (0.008, 1_000.0),
        }
    }

    /// The family's place in the mix, as a gain on a sound limited to full
    /// scale. Sized against the rack's ceiling: see `the_kit_stays_under_the
    /// _ceiling` in the tests.
    fn mix(self) -> f64 {
        match self {
            Self::Kick => 2.7,
            Self::Snare => 1.95,
            Self::Clap => 1.65,
            Self::Hat => 0.92,
            Self::Open => 0.97,
        }
    }
}

impl Runs for Family {
    fn all() -> &'static [Self] {
        &Self::ALL
    }

    fn label(self) -> &'static str {
        self.name()
    }

    fn run(self) -> &'static [Sound] {
        self.sounds()
    }

    fn start(self) -> u8 {
        self.first()
    }

    fn panel(self) -> Instrument {
        self.strip()
    }

    fn place(self) -> Place {
        let (bleed, floor) = self.bleed();
        Place { bleed, floor, mix: self.mix(), pitched: false }
    }
}

/// The sound a note plays, as its family and its place in the family's run,
/// or `None` for a silent note.
pub(crate) fn pad(note: u8) -> Option<(Family, usize)> {
    stage::pad(note)
}

/// The kit's sounds as (note, family, number in the family from 1, name),
/// for anything that lists or renders them.
pub fn sounds() -> impl Iterator<Item = (u8, &'static str, usize, &'static str)> {
    stage::listing::<Family>()
}

/// The note that plays `role`: each family's most typical sound — the one
/// built for the largest character in its references, or the one nearest
/// the middle of them all — and for the pedal hat, the tightest closed one.
/// The sound is named, so the answer follows it wherever the layout puts it.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    let (family, name) = match role {
        // No rim, toms or cymbals in this kit.
        DrumRole::Rim | DrumRole::LowTom | DrumRole::MidTom | DrumRole::HighTom | DrumRole::Crash | DrumRole::Ride => {
            return None
        }
        // The two largest kick characters: short and sub-heavy, and slammed.
        DrumRole::Kick => (Family::Kick, "sub-thump"),
        DrumRole::AltKick => (Family::Kick, "slammed"),
        // The two largest snare characters: a snare stacked with a clap, and
        // a darker one.
        DrumRole::Snare => (Family::Snare, "stacked"),
        DrumRole::AltSnare => (Family::Snare, "dark-ring"),
        DrumRole::Clap => (Family::Clap, "classic"),
        DrumRole::ClosedHat => (Family::Hat, "bright-fm"),
        DrumRole::PedalHat => (Family::Hat, "tight"),
        // Nearest the middle of the open hats, held open and then cut.
        DrumRole::OpenHat => (Family::Open, "gated-plates"),
    };
    stage::note_of(family, name)
}

/// Whether a note takes the hi-hat from a ringing open one: every hat does.
pub(crate) fn chokes_open_hat(note: u8) -> bool {
    matches!(pad(note), Some((Family::Hat | Family::Open, _)))
}

/// The panel strip a note is played from.
pub(crate) fn strip(note: u8) -> Instrument {
    stage::strip_of::<Family>(note)
}

impl DrumVoice {
    pub(crate) fn synth_platinum(&mut self, sr: f64, c: &Controls) -> f64 {
        self.produce_from::<Family>(sr, c)
    }
}

/// Five families on five strips, each with its fader; a sampler's
/// pitch slider on the kicks and snares, and DECAY to shorten the
/// kicks and hats.
pub(crate) fn is_live(index: usize) -> bool {
    matches!(
        index,
        P_KIT
            | P_ACCENT
            | P_BD_LEVEL
            | P_BD_TUNE
            | P_BD_DECAY
            | P_SD_LEVEL
            | P_SD_TUNE
            | P_CP_LEVEL
            | P_OH_LEVEL
            | P_OH_DECAY
            | P_CH_LEVEL
            | P_CH_DECAY
            | P_DRIVE
            | P_GAIN
    )
}
