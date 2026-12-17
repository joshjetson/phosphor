//! Platinum Era — produced, mastered hip hop and R&B drums of the 2000s.
//!
//! Sixty sounds in the manner of the one-shot packs a producer of that decade
//! worked from: drums that were recorded, layered, compressed, saturated and
//! mastered loud before anyone sequenced them. Not drum-machine voices with a
//! lo-fi stage on top, which is what a sine sweep and a noise burst give.
//!
//! # How the sounds were made
//!
//! Each family was measured against a reference library of that era's
//! one-shots: per sound, a 24-band spectral envelope in 5 ms frames, the
//! onset transient, the body's pitch trajectory, decay times per band, crest
//! factor and loudness. Each family's references were then grouped into the
//! twelve characters they fall into — short punchy kicks, long sub kicks,
//! knocky ones, clicky ones, roomy ones, and so on — and every sound here was
//! built to land inside one character's measured region: near its centre,
//! never on any one recording. **These are not anybody's samples.** Every
//! sound is synthesis code, no reference audio or per-file data is in this
//! crate, and each sound is its own topology — a swept resonator, a modal
//! membrane, a layered stack, a burst train into a plate, a two-plate hat —
//! rather than one drum at several settings. The shared parts are in
//! [`stage`].
//!
//! # The pads
//!
//! One family per octave from middle C: kicks on C4-B4, snares on C5-B5,
//! claps on C6-B6, closed hats on C7-B7 and open hats on C8-B8. Every octave
//! runs the same way: its C is the shortest, tightest sound of the family,
//! and each key up is longer or bigger, so "up the keys is bigger" holds on
//! every family.
//!
//! The General MIDI drum notes point at the family's most typical sound — the
//! same sound reached by a second note, not a second sound: 36 and 35 a kick
//! each, 38 and 40 a snare each, 39 a clap, 42 and 44 a closed hat each and
//! 46 an open hat. Every other note is silent.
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

mod claps;
mod hats;
mod kicks;
mod open_hats;
mod snares;
mod stage;

pub(crate) use stage::kept;
#[cfg(test)]
mod tests;

use super::super::*;
use crate::level::soft_saturate;
pub(crate) use stage::Studio;

/// The first of the kit's own notes: middle C.
pub(crate) const FIRST: u8 = 60;
/// Sounds in a family: one octave.
pub(crate) const PER_FAMILY: usize = 12;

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

/// The five families, in octave order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Kick,
    Snare,
    Clap,
    Hat,
    Open,
}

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

    pub(crate) fn sounds(self) -> &'static [Sound; PER_FAMILY] {
        match self {
            Self::Kick => &kicks::KICKS,
            Self::Snare => &snares::SNARES,
            Self::Clap => &claps::CLAPS,
            Self::Hat => &hats::HATS,
            Self::Open => &open_hats::OPEN_HATS,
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

/// The sound a note plays, as its family and its place in the octave, or
/// `None` for a silent note.
pub(crate) fn pad(note: u8) -> Option<(Family, usize)> {
    let own = usize::from(note.wrapping_sub(FIRST));
    if let Some(&family) = Family::ALL.get(own / PER_FAMILY) {
        return Some((family, own % PER_FAMILY));
    }
    // General MIDI's drum notes, each at its family's most typical sound.
    Some(match note {
        35 => (Family::Kick, 6),  // acoustic bass drum: the deeper of the two
        36 => (Family::Kick, 2),  // bass drum 1
        38 => (Family::Snare, 6), // acoustic snare
        39 => (Family::Clap, 5),  // hand clap
        40 => (Family::Snare, 3), // electric snare: a darker one
        42 => (Family::Hat, 4),   // closed hat
        44 => (Family::Hat, 0),   // pedal hat: the tightest
        46 => (Family::Open, 4),  // open hat
        _ => return None,
    })
}

/// The kit's own sounds as (note, family, number in the family from 1,
/// name), for anything that lists or renders them.
pub fn sounds() -> impl Iterator<Item = (u8, &'static str, usize, &'static str)> {
    Family::ALL.iter().enumerate().flat_map(|(f, &family)| {
        family.sounds().iter().enumerate().map(move |(k, s)| {
            (FIRST + (f * PER_FAMILY + k) as u8, family.name(), k + 1, s.name)
        })
    })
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
