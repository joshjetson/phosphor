//! Platinum Backline — everything around the drums, as the 2000s hip hop and
//! R&B producer's one-shot folders held it: 808s, toms, hand percussion,
//! rims, snaps, shakers, cowbells, triangles, chimes and cymbals.
//!
//! Platinum Era's companion. Where that kit is the kick, snare, clap and
//! hats, this one is what a producer put on top of them and under them, and
//! it is made the same way.
//!
//! # How the sounds were made
//!
//! Each family was measured against a reference library of that era's
//! one-shots: per sound, a 24-band spectral envelope in 5 ms steps, the onset,
//! decay times per band, crest factor, how many strikes it holds, the 808s'
//! pitch track out to a second and how much of their sustain is distortion,
//! and the strongest partial of everything tonal. Each family was then
//! grouped into the characters it falls into, and each sound here is built to
//! land inside one character's measured region — near its centre, never on
//! any one recording.
//!
//! How many keys a family has is how much distinct character it holds: the
//! number of characters it takes to cover its references in one shared space
//! of what is heard, square-rooted so the fifth character of a family counts
//! for more than the fiftieth, and never more than one key for every three
//! references (two and a half in the smallest families). Hand percussion, a
//! folder of everything from woodblocks to bongos, holds the most; then the
//! shakers, the 808s, and the triangles, rims and crashes; cowbells, rides
//! and snaps the least.
//!
//! **These are not anybody's samples.** Every sound is synthesis code, no
//! reference audio or per-file data is in this crate, and each sound is its
//! own topology, never one sound at several settings. The workshop they
//! share with Platinum Era is [`stage`].
//!
//! # The pads
//!
//! All eighty-eight keys of a piano, A0 to C8, each family in one run, from
//! the lowest instruments up: ten 808s from A0, four toms, twenty-nine
//! percussion, seven rims, three snaps, eleven shakers, two cowbells, seven
//! triangles, six chimes, seven crashes and two rides on the top keys. Every
//! run goes the same way: its first key is the shortest, tightest sound of
//! the family, and each key up is longer or bigger. Every note outside the
//! keyboard is silent.
//!
//! The 808s are tuned as their references were, most of them to C1; TUNE on
//! the BD strip retunes them all to a song's key.
//!
//! The kit names its parts by what does each part's job in a groove: an 808
//! is its kick, the shakers its hi-hat and a snap its clap, beside its rim,
//! toms, crash and ride. It names no snare — see [`role_note`].
//!
//! # Cuts
//!
//! The 808s are one voice: any 808 cuts a ringing one off, the way a sampler
//! plays an 808 set to cut itself, so a bass line never stacks two long
//! glides out of tune with each other. The triangles are one triangle: any of
//! them cuts a ringing one, as a player's hand mutes it. Nothing else cuts
//! anything — cymbals, chimes and shakers ring over each other.
//!
//! # The panel
//!
//! Each family plays from one strip: the 808s from BD, the toms from LT, the
//! percussion from MT, the chimes from HT, rims from RS, snaps from CP,
//! cowbells from CB, crashes from CY, rides from RD, triangles from OH and
//! shakers from CH. SD has nothing on it. LEVEL mixes the families; TUNE,
//! where the strip has one, is a sampler's pitch slider, so pitch and length
//! move together; DECAY, where the strip has one, shortens each sound by a
//! share of its own length below the centre detent and plays the whole sound
//! from the detent up — see [`stage::shorten`].
//!
//! # Velocity
//!
//! Velocity scales the sound down to a real ghost note, on Platinum Era's
//! curve, and every velocity is its own take, a little different from its
//! neighbours — see [`stage::Studio::start`]. The tuned families — 808s,
//! cowbells, triangles, chimes — differ only in level and noise, never in
//! pitch, so a take is never out of tune.

use super::super::roles::DrumRole;

mod chimes;
mod cowbells;
mod cymbals;
mod eights;
mod percussion;
mod percussion_more;
mod rims;
mod shakers;
mod snaps;
#[cfg(test)]
mod tests;
mod toms;
mod triangles;

use super::super::*;
use super::stage;
use super::stage::{Place, Runs, Sound};

/// The lowest of the kit's notes: A0, the bottom key of a piano.
pub(crate) const FIRST: u8 = 21;
/// The highest: C8, the top key.
pub(crate) const LAST: u8 = 108;

/// The eleven families, in the order they run up the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Eight,
    Tom,
    Perc,
    Rim,
    Snap,
    Shaker,
    Cowbell,
    Triangle,
    Chime,
    Crash,
    Ride,
}

/// The percussion run: the shorter fifteen and then the longer fourteen, in
/// two files because twenty-nine recipes are more than one file should
/// hold.
const PERCUSSION: [Sound; percussion::SOUNDS.len() + percussion_more::SOUNDS.len()] = {
    let mut all = [percussion::SOUNDS[0]; percussion::SOUNDS.len() + percussion_more::SOUNDS.len()];
    let mut k = 0;
    while k < all.len() {
        all[k] = if k < percussion::SOUNDS.len() {
            percussion::SOUNDS[k]
        } else {
            percussion_more::SOUNDS[k - percussion::SOUNDS.len()]
        };
        k += 1;
    }
    all
};

/// Where each family's run starts: each one follows the last, from A0.
const STARTS: [u8; 11] = {
    let lens = [
        eights::SOUNDS.len(),
        toms::SOUNDS.len(),
        PERCUSSION.len(),
        rims::SOUNDS.len(),
        snaps::SOUNDS.len(),
        shakers::SOUNDS.len(),
        cowbells::SOUNDS.len(),
        triangles::SOUNDS.len(),
        chimes::SOUNDS.len(),
        cymbals::CRASHES.len(),
        cymbals::RIDES.len(),
    ];
    let mut starts = [FIRST; 11];
    let mut k = 1;
    while k < 11 {
        starts[k] = starts[k - 1] + lens[k - 1] as u8;
        k += 1;
    }
    // The runs fill the keyboard exactly: no key is silent and none is past C8.
    assert!(starts[10] as usize + lens[10] == LAST as usize + 1);
    starts
};

impl Family {
    pub(crate) const ALL: [Self; 11] = [
        Self::Eight,
        Self::Tom,
        Self::Perc,
        Self::Rim,
        Self::Snap,
        Self::Shaker,
        Self::Cowbell,
        Self::Triangle,
        Self::Chime,
        Self::Crash,
        Self::Ride,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Eight => "808",
            Self::Tom => "tom",
            Self::Perc => "perc",
            Self::Rim => "rim",
            Self::Snap => "snap",
            Self::Shaker => "shaker",
            Self::Cowbell => "cowbell",
            Self::Triangle => "triangle",
            Self::Chime => "chime",
            Self::Crash => "crash",
            Self::Ride => "ride",
        }
    }

    pub(crate) fn sounds(self) -> &'static [Sound] {
        match self {
            Self::Eight => &eights::SOUNDS,
            Self::Tom => &toms::SOUNDS,
            Self::Perc => &PERCUSSION,
            Self::Rim => &rims::SOUNDS,
            Self::Snap => &snaps::SOUNDS,
            Self::Shaker => &shakers::SOUNDS,
            Self::Cowbell => &cowbells::SOUNDS,
            Self::Triangle => &triangles::SOUNDS,
            Self::Chime => &chimes::SOUNDS,
            Self::Crash => &cymbals::CRASHES,
            Self::Ride => &cymbals::RIDES,
        }
    }

    /// The key the family's run starts on.
    pub(crate) fn first(self) -> u8 {
        STARTS[self as usize]
    }

    pub(crate) fn strip(self) -> Instrument {
        match self {
            Self::Eight => Instrument::Bd,
            Self::Tom => Instrument::LowTom,
            Self::Perc => Instrument::MidTom,
            Self::Chime => Instrument::HighTom,
            Self::Rim => Instrument::Rim,
            Self::Snap => Instrument::Clap,
            Self::Cowbell => Instrument::Cowbell,
            Self::Crash => Instrument::Cymbal,
            Self::Ride => Instrument::Ride,
            Self::Triangle => Instrument::OpenHat,
            Self::Shaker => Instrument::ClosedHat,
        }
    }

    /// How far under the sound the rest of its recording sits, and the
    /// lowest it reaches — see [`stage::Studio::bleed`] — and the family's
    /// place in the mix, as a gain on a sound limited to full scale. Sized
    /// against the rack's ceiling: see `the_kit_stays_under_the_ceiling` in
    /// the tests.
    fn mix(self) -> Place {
        let (bleed, floor, mix) = match self {
            // An 808 is a line out, not a microphone: almost nothing under it.
            // Peaking within a couple of decibels of Platinum Era's kick.
            Self::Eight => (0.002, 20.0, 3.15),
            // The short, close-miked families sit quieter in their beds than
            // Platinum Era's snares: a bed as loud as theirs outlasts a hit
            // this short by a tenth of a second.
            Self::Tom => (0.0015, 40.0, 1.36),
            Self::Perc => (0.001, 80.0, 0.94),
            Self::Rim | Self::Snap => (0.002, 200.0, 0.85),
            Self::Shaker => (0.008, 1_000.0, 0.59),
            Self::Cowbell => (0.006, 200.0, 0.75),
            Self::Triangle | Self::Chime => (0.008, 1_000.0, 0.54),
            Self::Crash | Self::Ride => (0.008, 400.0, 0.68),
        };
        // The tuned families keep every take at its pitch.
        let pitched = matches!(self, Self::Eight | Self::Cowbell | Self::Triangle | Self::Chime);
        Place { bleed, floor, mix, pitched }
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
        self.mix()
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

/// The note that plays `role`: a sound that does that part's job in a
/// groove, and only where one does. The 808 is this kit's kick — the most
/// typical of them, and the classic glide as the second; the shakers are
/// its hi-hat — the egg closed, the tightest as the pedal, the rolled one
/// open; the snap is its clap. A snap on the snare's row would only copy the
/// clap's, so there is no snare, and a sequencer's snare row falls to the
/// first spare part the kit has, its second 808. For the toms,
/// the lowest, the middle and the highest. The sound is named, so the answer
/// follows it wherever the layout puts it.
pub(crate) fn role_note(role: DrumRole) -> Option<u8> {
    let (family, name) = match role {
        DrumRole::Snare | DrumRole::AltSnare => return None,
        DrumRole::Kick => (Family::Eight, eights::TYPICAL),
        DrumRole::AltKick => (Family::Eight, eights::SECOND),
        DrumRole::Clap => (Family::Snap, snaps::TYPICAL),
        DrumRole::ClosedHat => (Family::Shaker, shakers::CLOSED),
        DrumRole::PedalHat => (Family::Shaker, shakers::PEDAL),
        DrumRole::OpenHat => (Family::Shaker, shakers::OPEN),
        DrumRole::Rim => (Family::Rim, rims::TYPICAL),
        DrumRole::LowTom => (Family::Tom, toms::LOW),
        DrumRole::MidTom => (Family::Tom, toms::MID),
        DrumRole::HighTom => (Family::Tom, toms::HIGH),
        DrumRole::Crash => (Family::Crash, cymbals::CRASH),
        DrumRole::Ride => (Family::Ride, cymbals::RIDE),
    };
    stage::note_of(family, name)
}

/// The strip whose ringing voices a note cuts off, if it cuts any: an 808
/// cuts the 808s, a triangle the triangles — see the notes on cuts.
pub(crate) fn cuts(note: u8) -> Option<Instrument> {
    match pad(note) {
        Some((family @ (Family::Eight | Family::Triangle), _)) => Some(family.strip()),
        _ => None,
    }
}

/// The panel strip a note is played from.
pub(crate) fn strip(note: u8) -> Instrument {
    stage::strip_of::<Family>(note)
}

impl DrumVoice {
    pub(crate) fn synth_backline(&mut self, sr: f64, c: &Controls) -> f64 {
        self.produce_from::<Family>(sr, c)
    }
}

/// Eleven families on eleven strips, every fader but the snare's;
/// TUNE as a sampler's pitch slider and DECAY to shorten wherever
/// the strip has the knob.
pub(crate) fn is_live(index: usize) -> bool {
    matches!(
        index,
        P_KIT
            | P_ACCENT
            | P_BD_LEVEL
            | P_BD_TUNE
            | P_BD_DECAY
            | P_LT_LEVEL
            | P_LT_TUNE
            | P_LT_DECAY
            | P_MT_LEVEL
            | P_MT_TUNE
            | P_MT_DECAY
            | P_HT_LEVEL
            | P_HT_TUNE
            | P_HT_DECAY
            | P_RS_LEVEL
            | P_CP_LEVEL
            | P_CB_LEVEL
            | P_CY_LEVEL
            | P_CY_TUNE
            | P_CY_DECAY
            | P_RD_LEVEL
            | P_RD_TUNE
            | P_OH_LEVEL
            | P_OH_DECAY
            | P_CH_LEVEL
            | P_CH_DECAY
            | P_DRIVE
            | P_GAIN
    )
}
