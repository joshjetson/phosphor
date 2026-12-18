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
//! — see [`Studio::start`].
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
mod stage;

pub(crate) use stage::kept;
#[cfg(test)]
mod tests;

use super::super::*;
use crate::level::soft_saturate;
pub(crate) use stage::Studio;

/// The lowest of the kit's notes: A0, the bottom key of a piano.
pub(crate) const FIRST: u8 = 21;
/// The highest: C8, the top key.
pub(crate) const LAST: u8 = 108;

/// One sound of the kit: its name, its recipe, how hard it is driven into the
/// mastering limiter, and how long it rings.
#[derive(Clone, Copy)]
pub(crate) struct Sound {
    /// What it is, as a producer would file it.
    pub(crate) name: &'static str,
    /// One sample of the sound, `t` seconds in at word rate `fs`.
    pub(crate) play: fn(&mut DrumVoice, f64, f64) -> f64,
    /// Gain into the limiter: how loud it was mastered.
    pub(crate) drive: f64,
    /// Seconds to fall 40 dB from its peak, which DECAY shortens against.
    pub(crate) length: f64,
}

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
    /// lowest it reaches — see [`Studio::bleed`]. Kicks were close-miked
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

/// The sound a note plays, as its family and its place in the family's run,
/// or `None` for a silent note. Five comparisons at most, whatever the note.
pub(crate) fn pad(note: u8) -> Option<(Family, usize)> {
    let family = *Family::ALL.iter().rev().find(|f| note >= f.first())?;
    let k = usize::from(note - family.first());
    (k < family.sounds().len()).then_some((family, k))
}

/// The kit's sounds as (note, family, number in the family from 1, name),
/// for anything that lists or renders them.
pub fn sounds() -> impl Iterator<Item = (u8, &'static str, usize, &'static str)> {
    Family::ALL.iter().flat_map(|&family| {
        family.sounds().iter().enumerate().map(move |(k, s)| (family.first() + k as u8, family.name(), k + 1, s.name))
    })
}

/// The note that plays `role`: each family's most typical sound — the one
/// built for the largest character in its references, or the one nearest
/// the middle of them all — and for the pedal hat, the tightest closed one.
/// The sound is named, so the answer follows it wherever the layout puts it;
/// finding it is a short search, for setting a part up, never per sample.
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
    let k = family.sounds().iter().position(|s| s.name == name)?;
    Some(family.first() + k as u8)
}

/// Whether a note takes the hi-hat from a ringing open one: every hat does.
pub(crate) fn chokes_open_hat(note: u8) -> bool {
    matches!(pad(note), Some((Family::Hat | Family::Open, _)))
}

/// The panel strip a note is played from. A silent note is reported on the
/// bass drum's, which is live; the rack never strikes one.
pub(crate) fn strip(note: u8) -> Instrument {
    pad(note).map_or(Instrument::Bd, |(family, _)| family.strip())
}

impl DrumVoice {
    pub(crate) fn synth_platinum(&mut self, sr: f64, c: &Controls) -> f64 {
        let Some((family, k)) = pad(self.note) else { return 0.0 };
        let sound = &family.sounds()[k];
        if self.noise_counter <= 1 {
            self.studio.start((self.velocity * 127.0).round() as u8);
            self.bank.clear();
        }
        // The pitch slider is a sampler's: the recording plays faster, so
        // pitch and length move together, and so does this take's speed.
        let fs = sr / (c.tune_ratio * self.studio.speed);
        let t = self.studio.n as f64 / fs;
        let x = (sound.play)(self, t, fs);
        let (bleed, floor) = family.bleed();
        let x = self.studio.bleed(x, bleed, floor, fs);
        self.studio.n += 1;
        // The mastering limiter, then the panel's DRIVE: both bounded by full
        // scale, so the family's mix is the loudest a sound can be.
        let mastered = f64::from(soft_saturate((x * sound.drive) as f32));
        drive_stage(mastered, c.drive * 2.0)
            * stage::shorten(t, sound.length, c.decay)
            * self.studio.level
            * family.mix()
    }
}
