//! Lo-Fi — dusty, warm, laid-back drums: forty-seven sounds from C2, every
//! family in one run, played through the produced kits' stage, like
//! Platinum Era's.
//!
//! # How the sounds were made
//!
//! The same way as Platinum Era's: two libraries of lo-fi and boom bap
//! one-shots were measured — per sound, a 24-band spectral envelope in 5 ms
//! frames, the onset, the body's pitch, the decay of each band, the crest
//! factor — and each family's references were grouped into the characters
//! two or more of them share. Each sound is built to land inside one such
//! group: near its centre, never on any one recording, and never for a
//! character only one file has. A group that measured as a sound Platinum
//! Era or Platinum Backline already has was left out rather than made twice.
//!
//! The lo-fi character — a tape head's roll-off, a softer compressor, a
//! little wow, saturation, the dust of a record in a tail, the room a snare
//! was played in — is part of each sound where its references measure it,
//! and nowhere else: there is no lo-fi stage over the kit and no noise bed
//! under it.
//!
//! **These are not anybody's samples.** Every sound is synthesis code, no
//! reference audio or per-file data is in this crate, and each sound is its
//! own topology, built with the produced kits' workshop — see
//! [`super::stage`].
//!
//! # The pads
//!
//! The families run up the keyboard from C2 one after another: ten kicks,
//! fourteen snares, a snap and a clap, eleven closed hats, two open hats, a
//! shaker and seven found sounds. Each run starts with its tightest,
//! shortest sound and gets bigger key by key. Every other note is silent.
//!
//! # The hi-hat, the panel and velocity
//!
//! As on Platinum Era: any hat, closed or open, cuts a ringing open hat off;
//! a family plays from its own strip — the shaker from the clap's, the way
//! an 808's maracas do, and the found sounds from the rim's — with a
//! sampler's pitch slider on the kick and snare strips and DECAY shortening
//! the kicks and hats; every velocity is its own take, down to a ghost note.

use super::super::roles::DrumRole;
use super::super::*;
use super::stage::{self, Place, Runs, Sound};

mod hats;
mod kicks;
mod perc;
mod snares;
#[cfg(test)]
mod tests;

/// Where the kit starts: C2, where General MIDI puts a kick.
pub(crate) const FIRST: u8 = 36;

/// The families, in the order they run up the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Kick,
    Snare,
    Clap,
    Hat,
    Open,
    Shaker,
    Perc,
}

/// About 1.4 dB off the whole kit: with seven families, one of each struck
/// on one sample with DRIVE at the top would otherwise pass the rack's
/// ceiling. The output saturator is already working there, so a peak comes
/// down far less than the gain does, and a smaller trim does not clear it.
const TRIM: f64 = 0.85;

/// Where each family's run starts: each one follows the last, from C2.
const STARTS: [u8; 7] = {
    let lens = [
        kicks::KICKS.len(),
        snares::SNARES.len(),
        snares::CLAPS.len(),
        hats::HATS.len(),
        hats::OPEN.len(),
        hats::SHAKERS.len(),
        perc::PERC.len(),
    ];
    let mut starts = [FIRST; 7];
    let mut k = 1;
    while k < 7 {
        starts[k] = starts[k - 1] + lens[k - 1] as u8;
        k += 1;
    }
    starts
};

impl Family {
    pub(crate) const ALL: [Self; 7] =
        [Self::Kick, Self::Snare, Self::Clap, Self::Hat, Self::Open, Self::Shaker, Self::Perc];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Kick => "kick",
            Self::Snare => "snare",
            Self::Clap => "clap",
            Self::Hat => "hat",
            Self::Open => "openhat",
            Self::Shaker => "shaker",
            Self::Perc => "perc",
        }
    }

    pub(crate) fn sounds(self) -> &'static [Sound] {
        match self {
            Self::Kick => &kicks::KICKS,
            Self::Snare => &snares::SNARES,
            Self::Clap => &snares::CLAPS,
            Self::Hat => &hats::HATS,
            Self::Open => &hats::OPEN,
            Self::Shaker => &hats::SHAKERS,
            Self::Perc => &perc::PERC,
        }
    }

    /// The key the family's run starts on.
    pub(crate) fn first(self) -> u8 {
        STARTS[self as usize]
    }

    /// The strip a family plays from. The shaker shares the clap's, as an
    /// 808's maracas do, and the found sounds take the rim's.
    pub(crate) fn strip(self) -> Instrument {
        match self {
            Self::Kick => Instrument::Bd,
            Self::Snare => Instrument::Sd,
            Self::Clap | Self::Shaker => Instrument::Clap,
            Self::Hat => Instrument::ClosedHat,
            Self::Open => Instrument::OpenHat,
            Self::Perc => Instrument::Rim,
        }
    }

    /// The family's place in the mix, as a gain on a sound brought to the
    /// mastering limiter's knee: a kick a few decibels under the rack's
    /// ceiling and the rest of the kit set against it, all of it trimmed by
    /// [`TRIM`]. Sized against the ceiling by the tests.
    fn mix(self) -> f64 {
        TRIM * match self {
            Self::Kick => 3.0,
            Self::Snare => 2.3,
            Self::Clap => 2.0,
            Self::Hat => 1.15,
            Self::Open => 1.0,
            Self::Shaker => 1.0,
            Self::Perc => 1.4,
        }
    }

    /// How far under the sound the rest of its recording sits, and the
    /// lowest it reaches — see [`stage::Studio::bleed`].
    fn bleed(self) -> (f64, f64) {
        match self {
            Self::Kick => (0.004, 20.0),
            Self::Snare => (0.006, 100.0),
            // A snap is over in milliseconds; a bed reaching under 400 Hz
            // would outlast it and be most of what was heard.
            Self::Clap => (0.006, 400.0),
            Self::Hat | Self::Open | Self::Shaker => (0.008, 1_000.0),
            Self::Perc => (0.004, 300.0),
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
        // No family here is tuned: every take may move its speed a little.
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
/// nearest the middle of all the family's references — and the next most
/// typical as the second kick and snare. The sound is named, so the answer
/// follows it wherever the layout puts it.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    let (family, name) = match role {
        // No toms or cymbals in this kit.
        DrumRole::LowTom | DrumRole::MidTom | DrumRole::HighTom | DrumRole::Crash | DrumRole::Ride => return None,
        DrumRole::Kick => (Family::Kick, "old-sampler"),
        DrumRole::AltKick => (Family::Kick, "beating"),
        DrumRole::Snare => (Family::Snare, "flam"),
        DrumRole::AltSnare => (Family::Snare, "cardboard"),
        DrumRole::Clap => (Family::Clap, "slow-hands"),
        DrumRole::ClosedHat => (Family::Hat, "worn"),
        // A pedal hat is a short chick: the most typical of the tight hats,
        // which is also the tightest.
        DrumRole::PedalHat => (Family::Hat, "crushed"),
        DrumRole::OpenHat => (Family::Open, "chatter"),
        // The one found sound that is a drummer's: two sticks struck.
        DrumRole::Rim => (Family::Perc, "sticks"),
    };
    stage::note_of(family, name)
}

/// Whether a note takes the hi-hat from a ringing open one: every hat does,
/// closed or open; the shaker does not.
pub(crate) fn chokes_open_hat(note: u8) -> bool {
    matches!(pad(note), Some((Family::Hat | Family::Open, _)))
}

/// The panel strip a note is played from.
pub(crate) fn strip(note: u8) -> Instrument {
    stage::strip_of::<Family>(note)
}

/// Six families on six strips, each with its fader; a sampler's pitch
/// slider on the kicks and snares, and DECAY to shorten the kicks and hats.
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
            | P_CH_LEVEL
            | P_CH_DECAY
            | P_OH_LEVEL
            | P_OH_DECAY
            | P_RS_LEVEL
            | P_DRIVE
            | P_GAIN
    )
}

/// A tape's wow: the speed wandering slowly about where it should be, as a
/// pitch ratio `depth` either side of one, `hz` times a second from
/// `phase` turns in. A drum is short against a wow, so what is heard is a
/// pitch that leans and drifts a little through the hit rather than a
/// vibrato.
pub(crate) fn wow(t: f64, depth: f64, hz: f64, phase: f64) -> f64 {
    1.0 + depth * (std::f64::consts::TAU * (hz * t + phase)).sin()
}

impl DrumVoice {
    pub(crate) fn synth_lofi(&mut self, sr: f64, c: &Controls) -> f64 {
        self.produce_from::<Family>(sr, c)
    }
}
