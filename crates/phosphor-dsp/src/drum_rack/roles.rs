//! Which note is a kit's kick, its snare, its hats: the kit's own answer.
//!
//! Most kits here follow the General MIDI drum map, so a kick is note 36
//! on all of them. Not every kit does: Basement Twelve has no toms, and
//! Platinum Era lays its sounds out by family. Anything that has to find
//! "the kick" on whatever kit a track is playing — the step sequencer's
//! rows, a MIDI file on its way out — asks [`DrumKit::role_note`] rather
//! than assuming 36, and the kit tells it.
//!
//! Only the roles something asks for are here. A role a kit has no sound
//! for answers `None`, unless the kit has its own nearest sound for the job
//! (Paper Room plays its open-hat part on its loosest hat): otherwise the
//! caller decides what to do with a gap, because a sequencer row and a MIDI
//! file want different things from one.

use super::DrumKit;

/// One job a drum sound does in a beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrumRole {
    Kick,
    AltKick,
    Snare,
    AltSnare,
    Rim,
    Clap,
    ClosedHat,
    PedalHat,
    OpenHat,
    LowTom,
    MidTom,
    HighTom,
    Crash,
    Ride,
}

impl DrumRole {
    /// Every role, in the order a reverse lookup tries them.
    pub const ALL: [Self; 14] = [
        Self::Kick,
        Self::AltKick,
        Self::Snare,
        Self::AltSnare,
        Self::Rim,
        Self::Clap,
        Self::ClosedHat,
        Self::PedalHat,
        Self::OpenHat,
        Self::LowTom,
        Self::MidTom,
        Self::HighTom,
        Self::Crash,
        Self::Ride,
    ];

    /// The General MIDI drum note for this role: the one table every kit
    /// laid out that way answers from, and what a MIDI file means by it.
    #[must_use]
    pub const fn gm_note(self) -> u8 {
        match self {
            Self::AltKick => 35,
            Self::Kick => 36,
            Self::Rim => 37,
            Self::Snare => 38,
            Self::Clap => 39,
            Self::AltSnare => 40,
            Self::LowTom => 41,
            Self::ClosedHat => 42,
            Self::PedalHat => 44,
            Self::MidTom => 45,
            Self::OpenHat => 46,
            Self::HighTom => 48,
            Self::Crash => 49,
            Self::Ride => 51,
        }
    }

    /// The role in plain words, for a message.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Kick => "kick",
            Self::AltKick => "second kick",
            Self::Snare => "snare",
            Self::AltSnare => "second snare",
            Self::Rim => "rim",
            Self::Clap => "clap",
            Self::ClosedHat => "closed hat",
            Self::PedalHat => "pedal hat",
            Self::OpenHat => "open hat",
            Self::LowTom => "low tom",
            Self::MidTom => "mid tom",
            Self::HighTom => "high tom",
            Self::Crash => "crash",
            Self::Ride => "ride",
        }
    }
}

/// Basement Twelve's roles. Its own sounds sit by family from middle C, but
/// it answers the General MIDI notes as aliases of them, so those are the
/// notes a row or a file uses: they play the same sound and read the same
/// in any other program. It has no toms.
fn basement_role(role: DrumRole) -> Option<u8> {
    match role {
        DrumRole::LowTom | DrumRole::MidTom | DrumRole::HighTom => None,
        _ => Some(role.gm_note()),
    }
}

impl DrumKit {
    /// The kit's own role table, or `None` for a kit laid out on General
    /// MIDI. The one place that says which is which, and every kit is named
    /// in it: a new kit does not compile until it says.
    fn own_roles(self) -> Option<fn(DrumRole) -> Option<u8>> {
        match self {
            Self::KitBasement => Some(basement_role),
            Self::KitPlatinum => Some(super::racks::platinum::role_note),
            Self::KitBackline => Some(super::racks::backline::role_note),
            Self::KitTape => Some(super::racks::tape::role_note),
            Self::KitDust => Some(super::racks::dust::role_note),
            Self::KitPaper => Some(super::racks::paper::role_note),
            Self::Kit808
            | Self::Kit909
            | Self::Kit707
            | Self::Kit606
            | Self::Kit777
            | Self::KitTsty1
            | Self::KitTsty2
            | Self::KitTsty3
            | Self::KitTsty4
            | Self::KitTsty5
            | Self::KitLinn
            | Self::KitDmx
            | Self::KitSdsV
            | Self::Kit727
            | Self::KitCr78
            | Self::KitJazz
            | Self::KitFunk
            | Self::KitStudio => None,
        }
    }

    /// Whether this kit is laid out on the General MIDI drum map, so that
    /// any note's General MIDI name is the sound it plays here.
    #[must_use]
    pub fn is_gm(self) -> bool {
        self.own_roles().is_none()
    }

    /// The note this kit plays `role` on, or `None` when it has no such
    /// sound. Every machine laid out on General MIDI plays something on each
    /// of the General MIDI notes.
    #[must_use]
    pub fn role_note(self, role: DrumRole) -> Option<u8> {
        self.own_roles().map_or(Some(role.gm_note()), |own| own(role))
    }

    /// The role `note` plays on this kit, if it is one.
    #[must_use]
    pub fn role_of(self, note: u8) -> Option<DrumRole> {
        // A bounded walk of fourteen, not a search that grows with anything.
        DrumRole::ALL.into_iter().find(|&role| self.role_note(role) == Some(note))
    }

    /// `note` on this kit as the General MIDI note for the same job, for a
    /// file another program will play. A note that is no role here, or a
    /// role General MIDI would put elsewhere, passes as it is.
    #[must_use]
    pub fn to_gm(self, note: u8) -> u8 {
        self.role_of(note).map_or(note, DrumRole::gm_note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drum_rack::{note_to_sound, DrumSound, KIT_COUNT};

    /// The General MIDI table agrees with the note map the machines play
    /// from, so a role's note is the sound its name says.
    #[test]
    fn the_gm_table_is_the_note_map_the_machines_play() {
        use DrumSound as S;
        for role in DrumRole::ALL {
            let sound = note_to_sound(role.gm_note());
            let agrees = match role {
                DrumRole::Kick => matches!(sound, S::Kick),
                DrumRole::AltKick => matches!(sound, S::SubKick(_)),
                DrumRole::Snare => matches!(sound, S::Snare),
                DrumRole::AltSnare => matches!(sound, S::SnareAlt),
                DrumRole::Rim => matches!(sound, S::Rimshot),
                DrumRole::Clap => matches!(sound, S::Clap),
                DrumRole::ClosedHat => matches!(sound, S::ClosedHat),
                DrumRole::PedalHat => matches!(sound, S::PedalHat),
                DrumRole::OpenHat => matches!(sound, S::OpenHat),
                DrumRole::LowTom => matches!(sound, S::LowTom),
                DrumRole::MidTom => matches!(sound, S::MidTom),
                DrumRole::HighTom => matches!(sound, S::HighTom),
                DrumRole::Crash => matches!(sound, S::Crash),
                DrumRole::Ride => matches!(sound, S::Ride),
            };
            assert!(agrees, "{role:?} on {} plays {sound:?}", role.gm_note());
        }
    }

    /// Every machine laid out on General MIDI answers General MIDI.
    #[test]
    fn the_gm_kits_answer_gm_notes() {
        for index in 0..KIT_COUNT {
            let kit = DrumKit::from_index(index);
            if !kit.is_gm() {
                assert!(matches!(
                    kit,
                    DrumKit::KitBasement
                        | DrumKit::KitPlatinum
                        | DrumKit::KitBackline
                        | DrumKit::KitTape
                        | DrumKit::KitDust
                        | DrumKit::KitPaper
                ));
                continue;
            }
            for role in DrumRole::ALL {
                assert_eq!(kit.role_note(role), Some(role.gm_note()), "{} {role:?}", kit.label());
                assert_eq!(kit.role_of(role.gm_note()), Some(role));
                assert_eq!(kit.to_gm(role.gm_note()), role.gm_note());
            }
        }
    }

    /// The two kits laid out their own way answer what they declare, and
    /// every note they name sounds on them.
    #[test]
    fn basement_and_platinum_answer_their_own_notes() {
        use DrumRole as R;
        let basement = DrumKit::KitBasement;
        for role in [R::LowTom, R::MidTom, R::HighTom] {
            assert_eq!(basement.role_note(role), None);
        }
        assert_eq!(basement.role_note(R::Kick), Some(36));
        assert_eq!(basement.role_note(R::Rim), Some(37));
        assert_eq!(basement.role_note(R::Crash), Some(49));

        // Platinum Era answers each part with its family's most typical
        // sound, wherever its layout puts it; it has no rim, toms or cymbals.
        let platinum = DrumKit::KitPlatinum;
        for role in [R::Kick, R::AltKick, R::Snare, R::AltSnare, R::Clap, R::ClosedHat, R::PedalHat, R::OpenHat] {
            assert!(platinum.role_note(role).is_some(), "{role:?}");
        }
        for role in [R::Rim, R::LowTom, R::MidTom, R::HighTom, R::Crash, R::Ride] {
            assert_eq!(platinum.role_note(role), None, "{role:?}");
        }

        for role in DrumRole::ALL {
            if let Some(note) = basement.role_note(role) {
                assert!(crate::drum_rack::racks::kit_basement::pad(note).is_some(), "{role:?}");
            }
            if let Some(note) = platinum.role_note(role) {
                assert!(crate::drum_rack::racks::platinum::pad(note).is_some(), "{role:?}");
            }
        }
    }
}
