//! The lo-fi kits — Late Night Tape, Dust Knock and Paper Room — and what
//! the three of them share: the layout, the hi-hat and the panel. Their
//! sounds play through the produced kits' stage, like Platinum Era's.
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
//! The rest were dealt into three kits by mood, so no character is in two of
//! them:
//!
//! * **Late Night Tape** — warm, dark and soft: deep round kicks, dark and
//!   roomy snares, a clap, loose hats, an open hat, a shaker, a swipe and a
//!   low knock.
//! * **Dust Knock** — boom bap: short kicks that knock rather than boom,
//!   snares with a body and a crack, dusty hats with a record's low end
//!   under them, a loose open hat and a stick.
//! * **Paper Room** — soft drums under found sounds: thuds and soft subs,
//!   crisp and airy snares, a finger snap, airy hats, and keys, glass and
//!   coins.
//!
//! The lo-fi character — a tape head's roll-off, a softer compressor, a
//! little wow, saturation, the dust of a record in a tail — is part of each
//! sound where its references measure it, and nowhere else: there is no
//! lo-fi stage over the kit and no noise bed under it.
//!
//! **These are not anybody's samples.** Every sound is synthesis code, no
//! reference audio or per-file data is in this crate, and each sound is its
//! own topology, built with the produced kits' workshop — see
//! [`super::stage`].
//!
//! # The pads
//!
//! Each kit lays its families out in runs from C2: kicks, snares, claps,
//! closed hats, open hats, shakers, then percussion, a family the kit does
//! not have taking no keys. Each run starts with its tightest, shortest
//! sound and gets bigger key by key. Every other note is silent.
//!
//! # The hi-hat, the panel and velocity
//!
//! As on Platinum Era: any hat, closed or open, cuts a ringing open hat off;
//! a family plays from its own strip — the shakers from the clap's, the way
//! an 808's maracas do, and the found sounds from the rim's — with a
//! sampler's pitch slider on the kick and snare strips and DECAY shortening
//! the kicks and hats; every velocity is its own take, down to a ghost note.

use std::marker::PhantomData;

use super::super::roles::DrumRole;
use super::super::*;
use super::dust::Dust;
use super::paper::Paper;
use super::stage::{self, Place, Runs, Sound};
use super::tape::Tape;

#[cfg(test)]
mod tests;

/// Where every lo-fi kit starts: C2, where General MIDI puts a kick.
pub(crate) const FIRST: u8 = 36;

/// How many families a kit can have.
const FAMILIES: usize = 7;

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

impl Family {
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

    /// The strip a family plays from. The shakers share the clap's, as an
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
    /// ceiling and the rest of the kit set against it, the same in all three
    /// kits. Sized against the ceiling by the tests.
    fn mix(self) -> f64 {
        match self {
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

/// One lo-fi kit: its sounds family by family, where each run starts, and
/// which of its sounds plays each part.
pub(crate) struct Kit {
    /// Each family's sounds in the order the families run up the keyboard,
    /// tightest first; an empty run for a family the kit has none of.
    runs: [&'static [Sound]; FAMILIES],
    /// The key each run starts on, worked out when the kit is built.
    starts: [u8; FAMILIES],
    /// The parts it names: each role's family and sound. A role it does not
    /// list it has no sound for.
    roles: &'static [(DrumRole, Family, &'static str)],
}

impl Kit {
    /// A kit from its runs and its parts, every run following the one
    /// before it from C2.
    pub(crate) const fn new(
        runs: [&'static [Sound]; FAMILIES],
        roles: &'static [(DrumRole, Family, &'static str)],
    ) -> Self {
        let mut starts = [FIRST; FAMILIES];
        let mut k = 1;
        while k < FAMILIES {
            starts[k] = starts[k - 1] + runs[k - 1].len() as u8;
            k += 1;
        }
        Self { runs, starts, roles }
    }

    pub(crate) fn sounds(&self, family: Family) -> &'static [Sound] {
        self.runs[family as usize]
    }
}

/// A lo-fi kit's own type, which is how the shared stage finds its table.
pub(crate) trait Table: Copy + std::fmt::Debug + Eq + 'static {
    const KIT: &'static Kit;
    /// Every family as this kit's part, for [`Runs::all`].
    const PARTS: &'static [Part<Self>];
}

/// A family of one lo-fi kit: what the stage's layout asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part<K: Table> {
    pub(crate) family: Family,
    kit: PhantomData<K>,
}

impl<K: Table> Part<K> {
    pub(crate) const fn of(family: Family) -> Self {
        Self { family, kit: PhantomData }
    }

    /// Every family, a part of this kit.
    pub(crate) const EVERY: [Self; FAMILIES] = [
        Self::of(Family::Kick),
        Self::of(Family::Snare),
        Self::of(Family::Clap),
        Self::of(Family::Hat),
        Self::of(Family::Open),
        Self::of(Family::Shaker),
        Self::of(Family::Perc),
    ];
}

impl<K: Table> Runs for Part<K> {
    fn all() -> &'static [Self] {
        K::PARTS
    }

    fn label(self) -> &'static str {
        self.family.name()
    }

    fn run(self) -> &'static [Sound] {
        K::KIT.sounds(self.family)
    }

    fn start(self) -> u8 {
        K::KIT.starts[self.family as usize]
    }

    fn panel(self) -> Instrument {
        self.family.strip()
    }

    fn place(self) -> Place {
        let (bleed, floor) = self.family.bleed();
        // No family here is tuned: every take may move its speed a little.
        Place { bleed, floor, mix: self.family.mix(), pitched: false }
    }
}

/// The note that plays `role` on kit `K`, found by the sound's name so the
/// answer follows the sound wherever the layout puts it. A short search, for
/// setting a part up, never per sample.
pub(crate) fn role_note<K: Table>(role: DrumRole) -> Option<u8> {
    let &(_, family, name) = K::KIT.roles.iter().find(|r| r.0 == role)?;
    stage::note_of(Part::<K>::of(family), name)
}

/// The sound a note plays on kit `K`, as its family and its place in the
/// family's run.
fn pad_on<K: Table>(note: u8) -> Option<(Family, usize)> {
    stage::pad::<Part<K>>(note).map(|(part, k)| (part.family, k))
}

/// Whether `which` is one of the lo-fi kits.
pub(crate) fn is_lofi(which: DrumKit) -> bool {
    matches!(which, DrumKit::KitTape | DrumKit::KitDust | DrumKit::KitPaper)
}

/// The sound `note` plays on `which`, or `None` when it is silent there or
/// `which` is not a lo-fi kit.
pub(crate) fn pad(which: DrumKit, note: u8) -> Option<(Family, usize)> {
    match which {
        DrumKit::KitTape => pad_on::<Tape>(note),
        DrumKit::KitDust => pad_on::<Dust>(note),
        DrumKit::KitPaper => pad_on::<Paper>(note),
        _ => None,
    }
}

/// Whether a note takes the hi-hat from a ringing open one: every hat does,
/// closed or open; a shaker does not.
pub(crate) fn chokes_open_hat(which: DrumKit, note: u8) -> bool {
    matches!(pad(which, note), Some((Family::Hat | Family::Open, _)))
}

/// The panel strip a note is played from. A silent note is reported on the
/// bass drum's, which is live; the rack never strikes one.
pub(crate) fn strip(which: DrumKit, note: u8) -> Instrument {
    pad(which, note).map_or(Instrument::Bd, |(family, _)| family.strip())
}

/// Whether a panel control does anything on a lo-fi kit: the fader of every
/// strip a family of the kit plays from, the pitch slider on the kicks and
/// snares, DECAY on the kicks and hats, and the kit-wide knobs.
pub(crate) fn is_live(kit: &Kit, index: usize) -> bool {
    let has = |family: Family| !kit.sounds(family).is_empty();
    match index {
        P_KIT | P_ACCENT | P_DRIVE | P_GAIN => true,
        P_BD_LEVEL | P_BD_TUNE | P_BD_DECAY => has(Family::Kick),
        P_SD_LEVEL | P_SD_TUNE => has(Family::Snare),
        P_CP_LEVEL => has(Family::Clap) || has(Family::Shaker),
        P_CH_LEVEL | P_CH_DECAY => has(Family::Hat),
        P_OH_LEVEL | P_OH_DECAY => has(Family::Open),
        P_RS_LEVEL => has(Family::Perc),
        _ => false,
    }
}

/// A lo-fi kit's sounds as (note, family, number in the family from 1,
/// name), for anything that lists or renders them; nothing for another kit.
/// Boxed so one function can list any of the three, which is why it is for
/// listings and never the audio thread.
pub fn sounds(which: DrumKit) -> Box<dyn Iterator<Item = (u8, &'static str, usize, &'static str)>> {
    match which {
        DrumKit::KitTape => Box::new(stage::listing::<Part<Tape>>()),
        DrumKit::KitDust => Box::new(stage::listing::<Part<Dust>>()),
        DrumKit::KitPaper => Box::new(stage::listing::<Part<Paper>>()),
        _ => Box::new(std::iter::empty()),
    }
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
    /// One sample of a lo-fi kit's sound, through the produced kits' stage.
    pub(crate) fn synth_lofi(&mut self, sr: f64, c: &Controls) -> f64 {
        match self.kit {
            DrumKit::KitTape => self.produce_from::<Part<Tape>>(sr, c),
            DrumKit::KitDust => self.produce_from::<Part<Dust>>(sr, c),
            DrumKit::KitPaper => self.produce_from::<Part<Paper>>(sr, c),
            _ => 0.0,
        }
    }
}
