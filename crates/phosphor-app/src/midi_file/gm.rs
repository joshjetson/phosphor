//! General MIDI's sounds as Phosphor's, and back.
//!
//! A MIDI file names its sounds by program number — 0 a grand piano, 33 a
//! fingered bass — and its drums by channel 10. Importing one asks which
//! of Phosphor's own factory sounds is nearest each program; exporting
//! asks which program is nearest the sound a track is playing, so another
//! application opens the file on something like it.
//!
//! The table is data, one row per program, by the name the sound has on
//! its own panel — resolved through [`crate::factory::find`], so a test
//! proves every row names a sound that exists. Most rows are the DX7's,
//! whose eight cartridges are close to a General MIDI set already, and it
//! is cheap to run sixteen of.

use crate::factory;
use crate::state::InstrumentType;

use super::DRUM_CHANNEL;

use InstrumentType::{Jupiter8 as Jup, Juno60 as Juno, LittlePhatty as Phatty, Odyssey as Ody, Rhodes, Synth, B3, DX7};

/// Program 0 to 127, in order: the instrument and the factory sound.
const PROGRAMS: [(InstrumentType, &str); 128] = [
    // Piano
    (DX7, "PIANO   1"), (DX7, "PIANO   2"), (DX7, "E.GRAND 1"), (DX7, "HONKY TONK"),
    (Rhodes, "MK1 Stage"), (DX7, "E.PIANO 1"), (DX7, "HARPSICH 1"), (Jup, "CLAV"),
    // Chromatic percussion
    (Juno, "CELESTA"), (DX7, "GLOKENSPL"), (Synth, "MUSIC BOX"), (DX7, "VIBE    1"),
    (DX7, "MARIMBA"), (DX7, "XYLOPHONE"), (DX7, "TUB BELLS"), (DX7, "KOTO"),
    // Organ
    (B3, "Blues"), (B3, "Jazz Trio"), (B3, "Hard Rock"), (DX7, "PIPES   1"),
    (Synth, "Pump Organ"), (DX7, "ACCORDION"), (DX7, "HARMONICA1"), (DX7, "ACCORDION"),
    // Guitar
    (DX7, "CLAS.GUIT"), (DX7, "FOLK GUIT"), (DX7, "JAZZ GUIT1"), (DX7, "GUITAR  1"),
    (Phatty, "Clav Pluck"), (DX7, "LEAD GUITR"), (DX7, "HEAVYMETAL"), (Synth, "DIGI PLUCK"),
    // Bass
    (Jup, "UPRIGHT BASS"), (DX7, "E.BASS  1"), (DX7, "PLUCK BASS"), (DX7, "FRETLESS 1"),
    (Phatty, "Snap Bass"), (Phatty, "Thumb Bass"), (Synth, "FAT BASS"), (Ody, "Bass"),
    // Strings
    (Jup, "VIOLIN"), (DX7, "VIOLA SECN"), (Jup, "CELLO"), (DX7, "STRGS LOW"),
    (Juno, "STRINGS 2"), (DX7, "PIZZ STGS"), (DX7, "HARP    1"), (DX7, "TIMPANI"),
    // Ensemble
    (Juno, "STRINGS 1"), (DX7, "STRG ENS 1"), (Synth, "PWM Strings"), (Synth, "String Machine"),
    (Synth, "CHOIR AAH"), (Synth, "CHOIR OOH"), (DX7, "SYN-VOX"), (DX7, "ORCHESTRA"),
    // Brass
    (DX7, "BR TRUMPET"), (DX7, "SOLO TBONE"), (Juno, "TUBA"), (Juno, "WAH BRASS"),
    (DX7, "HORNS"), (DX7, "BRASS   1"), (Jup, "SYNTH BRASS"), (DX7, "SYNBRASS 1"),
    // Reed
    (DX7, "SAX BC"), (DX7, "SAX BC"), (DX7, "SAX BC"), (DX7, "SAX BC"),
    (DX7, "OBOE"), (Juno, "ENGLISH HORN"), (DX7, "BASSOON"), (DX7, "CLARINET"),
    // Pipe
    (DX7, "PICCOLO"), (DX7, "FLUTE   1"), (DX7, "RECORDER"), (DX7, "PAN FLUTE"),
    (Synth, "WIND"), (Phatty, "Flute Solo"), (Jup, "WHISTLE"), (Phatty, "Whistle Top"),
    // Synth lead
    (Ody, "ThkLead"), (Synth, "Unison Saw Lead"), (DX7, "CALIOPE"), (Jup, "CHIFF ORGAN"),
    (Jup, "SYNC LEAD"), (Phatty, "Vox Lead"), (Jup, "FAT FIFTHS"), (Phatty, "Sync Lead"),
    // Synth pad
    (Synth, "WAVE PAD"), (Juno, "PWM CHORUS"), (Synth, "Poly Synth"), (Jup, "CHOIR VOICES"),
    (Synth, "GLASS FIELD"), (Synth, "Ring Chord"), (Phatty, "Air Pad"), (Synth, "Sweep Poly Pad"),
    // Synth effects: rain, soundtrack, crystal, atmosphere, brightness,
    // goblins, echoes, sci-fi
    (DX7, "SHIMMER"), (DX7, "CHIME-STRG"), (Synth, "CRYSTAL BELL"), (DX7, "WATER GDN"),
    (DX7, "EVOLUTION"), (DX7, "DESCENT"), (Jup, "ECHO"), (DX7, "OCTAVE WAR"),
    // Ethnic
    (DX7, "SITAR"), (DX7, "BANJO"), (DX7, "LUTE"), (DX7, "KOTO"),
    (Synth, "KALIMBA"), (Juno, "REED 3"), (Jup, "VIOLIN"), (DX7, "OBOE"),
    // Percussive
    (DX7, "BELLS"), (DX7, "COW BELL"), (DX7, "STEEL DRUM"), (DX7, "BLOCK"),
    (Phatty, "Kick Drum"), (Phatty, "Tom Hit"), (Juno, "SYNTHESIZER DRUM"), (Phatty, "Wind Tunnel"),
    // Sound effects
    (Synth, "Noisy Hit"), (Synth, "BREATH PAD"), (Juno, "SURF"), (Jup, "BIRDS"),
    (Phatty, "Alarm"), (DX7, "TAKE OFF"), (Jup, "HANDCLAPS"), (DX7, "EXPLOSION"),
];

/// The word a track is called by when the file did not name it: General
/// MIDI's sixteen families, eight programs each, in words that fit a strip.
const FAMILIES: [&str; 16] = [
    "piano", "mallets", "organ", "guitar", "bass", "strings", "ensemble", "brass",
    "reed", "pipe", "lead", "pad", "fx", "world", "perc", "sfx",
];

/// The kit for General MIDI's standard kit, and for any program it has no
/// nearer answer for: LinnDrum, a General MIDI kit of real drums.
const STANDARD_KIT: &str = "linn";

/// The kits General MIDI names, as the channel-10 programs that pick each
/// one: its electronic kit the 909, the 808 and its variations the 808.
/// Any other program — standard, room, power, jazz, brush, orchestra — is
/// the standard kit. Each kit is written back as the first program of its
/// range.
const KITS: [(std::ops::RangeInclusive<u8>, &str); 2] = [(24..=24, "909"), (25..=31, "808")];

/// The sound a channel and its first program choose: the drum kit on
/// channel 10, the program's row anywhere else, and the Phosphor Synth's
/// own first patch when the file chose nothing.
#[must_use]
pub fn sound_for(channel: u8, program: Option<u8>) -> (InstrumentType, Option<&'static str>) {
    if channel == DRUM_CHANNEL {
        return (InstrumentType::DrumRack, Some(kit_for(program.unwrap_or(0))));
    }
    match program {
        Some(program) => {
            let (instrument, patch) = PROGRAMS[usize::from(program & 0x7F)];
            (instrument, Some(patch))
        }
        None => (InstrumentType::Synth, None),
    }
}

/// The instrument and the whole panel [`sound_for`] names. Should a name
/// ever fail to resolve — a bank renamed under the table — the instrument
/// opens on its default panel rather than on nothing.
#[must_use]
pub fn panel_for(channel: u8, program: Option<u8>) -> (InstrumentType, Vec<f32>) {
    let (instrument, patch) = sound_for(channel, program);
    let params = patch
        .and_then(|name| factory::find(instrument, name))
        .map_or_else(|| crate::preset::defaults(instrument), |sound| sound.params);
    (instrument, params)
}

/// The drum kit a channel-10 program picks — see [`KITS`].
fn kit_for(program: u8) -> &'static str {
    KITS.iter().find(|(programs, _)| programs.contains(&program)).map_or(STANDARD_KIT, |(_, kit)| kit)
}

/// The word for a track the file did not name.
#[must_use]
pub fn family(channel: u8, program: Option<u8>) -> &'static str {
    match (channel, program) {
        (DRUM_CHANNEL, _) => "drums",
        (_, Some(program)) => FAMILIES[usize::from(program & 0x7F) / 8],
        (_, None) => "synth",
    }
}

/// The program a track playing `params` on `instrument` is written with:
/// the row that names the sound it is on, else the program nearest the
/// instrument's character. On a Drum Rack, the kit's program.
#[must_use]
pub fn program_for(instrument: InstrumentType, params: &[f32]) -> u8 {
    let on = factory::index_of(instrument, params).and_then(|index| factory::name(instrument, index));
    if instrument == InstrumentType::DrumRack {
        return KITS.iter().find(|(_, kit)| Some(*kit) == on).map_or(0, |(programs, _)| *programs.start());
    }
    if let Some(row) = PROGRAMS.iter().position(|&(i, name)| i == instrument && Some(name) == on) {
        return row as u8;
    }
    match instrument {
        InstrumentType::Rhodes => 4,
        InstrumentType::B3 => 16,
        InstrumentType::Jupiter8 | InstrumentType::Prophet6 | InstrumentType::Teo5 => 90,
        // Its best-known voice, the brass: GM's synth brass.
        InstrumentType::Cs80 => 62,
        InstrumentType::Juno60 | InstrumentType::Juno106 => 89,
        InstrumentType::Odyssey => 80,
        InstrumentType::LittlePhatty => 38,
        // Both open on a saw: GM's saw lead.
        InstrumentType::Synth | InstrumentType::Wavetable => 81,
        // A plugin's sound is its own: nothing in the General MIDI list is
        // nearer to it than the first program.
        InstrumentType::DX7
        | InstrumentType::Sampler
        | InstrumentType::DrumRack
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of the table, and every kit, names a factory sound that
    /// is there — so a file never opens on a sound that silently fell back.
    #[test]
    fn every_program_and_kit_names_a_sound_that_exists() {
        for (program, (instrument, name)) in PROGRAMS.iter().enumerate() {
            assert!(factory::find(*instrument, name).is_some(), "program {program}: {instrument:?} has no {name:?}");
        }
        for kit in std::iter::once(STANDARD_KIT).chain(KITS.iter().map(|(_, kit)| *kit)) {
            assert!(factory::find(InstrumentType::DrumRack, kit).is_some(), "no kit {kit:?}");
        }
    }

    /// Program → sound → program comes back where it started, except where
    /// two programs share a sound (the saxes, the accordions), which come
    /// back as the first of them.
    #[test]
    fn programs_come_back_from_their_own_sounds() {
        for program in 0..128u8 {
            let (instrument, params) = panel_for(0, Some(program));
            let back = program_for(instrument, &params);
            let (_, name) = PROGRAMS[usize::from(program)];
            let first = PROGRAMS.iter().position(|&(i, n)| i == instrument && n == name).unwrap() as u8;
            assert_eq!(back, first, "program {program}");
        }
    }

    #[test]
    fn channel_ten_is_drums_and_its_program_the_kit() {
        assert_eq!(sound_for(9, None), (InstrumentType::DrumRack, Some("linn")));
        assert_eq!(sound_for(9, Some(25)), (InstrumentType::DrumRack, Some("808")));
        assert_eq!(sound_for(9, Some(26)), (InstrumentType::DrumRack, Some("808")));
        assert_eq!(sound_for(9, Some(8)), (InstrumentType::DrumRack, Some("linn")), "room");
        assert_eq!(sound_for(9, Some(40)), (InstrumentType::DrumRack, Some("linn")), "brush");
        assert_eq!(sound_for(9, Some(48)), (InstrumentType::DrumRack, Some("linn")), "orchestra");
        let (_, standard) = panel_for(9, None);
        assert_eq!(program_for(InstrumentType::DrumRack, &standard), 0, "LinnDrum goes back as standard");
        let (_, kit) = panel_for(9, Some(24));
        assert_eq!(program_for(InstrumentType::DrumRack, &kit), 24);
        assert_eq!(sound_for(0, None), (InstrumentType::Synth, None));
        assert_eq!(family(9, Some(3)), "drums");
        assert_eq!(family(1, Some(33)), "bass");
        assert_eq!(family(1, None), "synth");
    }

    /// A sound no row names is written as its instrument's nearest program.
    #[test]
    fn an_unnamed_sound_falls_back_by_instrument() {
        assert_eq!(program_for(InstrumentType::Synth, &crate::preset::defaults(InstrumentType::Synth)), 81);
        assert_eq!(program_for(InstrumentType::Prophet6, &crate::preset::defaults(InstrumentType::Prophet6)), 90);
    }
}
