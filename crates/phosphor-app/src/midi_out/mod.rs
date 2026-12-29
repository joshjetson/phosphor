//! External synths: tracks that play hardware over MIDI, and the MIDI clock.
//!
//! An external-synth track ([`crate::state::InstrumentType::External`])
//! keeps, beside its clips and MIDI effects, where its notes go: a port by
//! name, a channel, the program to call up on the synth, and how late the
//! synth sounds. That is [`External`], saved with the song. Which ports the
//! clock goes to is how the studio is wired, not part of a song, so it is a
//! preference ([`clock`]).
//!
//! Nothing here touches a port. The front end opens them
//! ([`phosphor_midi::out::ports`]) and tells the engine each track's route
//! ([`route`]); the engine stamps the notes and a sender thread sends them.

pub mod clock;
pub mod field;
pub mod panel;
pub mod sync;

use serde::{Deserialize, Serialize};

pub use field::Field;

/// What a new external synth is called until a port is picked, when it
/// takes the port's name.
pub const UNNAMED: &str = "midi";

/// Why an external synth's send — or a lane or LFO on one — does nothing:
/// the synth's sound never comes back into the song. Its fader and pan
/// are its MIDI volume and pan (CC 7 and CC 10) instead; see
/// `phosphor_core::mixer::volume_cc`.
pub const NO_SENDS: &str = "sends need audio \u{00b7} this track plays a hardware synth";

/// Why an external synth's channel EQ and audio effects do nothing, said
/// when one is reached or added: no sound comes into the track to shape.
/// Its MIDI effects still play.
pub const NO_AUDIO: &str = "this track plays a hardware synth \u{00b7} no audio here";

/// What a fader at `volume` reads on an external synth: the CC 7 it
/// sends.
#[must_use]
pub fn fader_words(volume: f32) -> String {
    format!("fader: CC7 {} \u{00b7} the synth's volume", phosphor_core::mixer::volume_cc(volume))
}

/// What a pan at `pan` reads on an external synth: the CC 10 it sends,
/// where it sits.
#[must_use]
pub fn pan_words(pan: f32) -> String {
    format!("pan: CC10 {} \u{00b7} {}", phosphor_core::mixer::pan_cc(pan), crate::format::pan_label(pan))
}

/// The longest a synth can be said to be late, or early, in tenths of a
/// millisecond: a tenth of a second either way.
pub const MAX_LATENCY_TENTHS: i16 = 1000;

/// Where an external-synth track's notes go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct External {
    /// The port, by the name the system gives it; empty for none yet. A
    /// port that is not there keeps its name, and the track sends nothing
    /// until it comes back.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub port: String,
    /// The channel, 0..=15 (shown 1..=16).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub channel: u8,
    /// Bank select, coarse and fine (CC 0 and CC 32), when the synth wants
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_msb: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_lsb: Option<u8>,
    /// The program called up when the song opens, the port connects or it
    /// is chosen: 0-based on the wire, shown 1..=128.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<u8>,
    /// How late the synth sounds, in tenths of a millisecond: its notes go
    /// out this much earlier and the rest of the mix waits for it. Negative
    /// sends them later.
    #[serde(default, skip_serializing_if = "is_zero_i16")]
    pub latency_tenths: i16,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

fn is_zero_i16(v: &i16) -> bool {
    *v == 0
}

impl External {
    /// The synth's lateness in microseconds.
    #[must_use]
    pub fn latency_us(&self) -> i32 {
        i32::from(self.latency_tenths) * 100
    }

    /// How many frames at `rate` the rest of the mix is held back for this
    /// synth: its lateness, when it is late. One that is early is sent
    /// later instead, which needs nobody to wait.
    #[must_use]
    pub fn hold_back(&self, rate: u32) -> usize {
        let tenths = u64::try_from(self.latency_tenths.max(0)).unwrap_or(0);
        (tenths * u64::from(rate) / 10_000) as usize
    }

    /// The bank and program messages for the synth, in the order it takes
    /// them; none when no program is set.
    #[must_use]
    pub fn program_messages(&self) -> Vec<[u8; 3]> {
        if self.program.is_none() && self.bank_msb.is_none() && self.bank_lsb.is_none() {
            return Vec::new();
        }
        phosphor_midi::out::program_messages(self.channel, self.bank_msb, self.bank_lsb, self.program)
    }

    /// Its port's name for the screen: the port, or "no port".
    #[must_use]
    pub fn port_label(&self) -> &str {
        if self.port.is_empty() {
            "no port"
        } else {
            &self.port
        }
    }
}

/// The route the engine is given for a track whose port is on sender
/// slot `slot`, or none when the port is not open.
#[must_use]
pub fn route(external: &External, slot: Option<u8>) -> Option<phosphor_core::mixer::MidiRoute> {
    slot.map(|port| phosphor_core::mixer::MidiRoute {
        port,
        channel: external.channel & 0x0F,
        latency_us: external.latency_us(),
    })
}

/// A short track name from a port's name: its first word, as a built-in's
/// short name is — "Juno-106 MIDI 1" is "juno-".
#[must_use]
pub fn short_name(port: &str) -> String {
    let first = port.split_whitespace().next().unwrap_or("ext");
    first.chars().take(crate::state::TrackState::NAME_CHARS).collect::<String>().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_with_nothing_set_saves_as_an_empty_block() {
        let json = serde_json::to_string(&External::default()).unwrap();
        assert_eq!(json, "{}");
        let back: External = serde_json::from_str("{}").unwrap();
        assert_eq!(back, External::default());
    }

    #[test]
    fn settings_survive_a_save() {
        let ext = External {
            port: "Juno-106".into(),
            channel: 3,
            bank_msb: Some(1),
            bank_lsb: None,
            program: Some(41),
            latency_tenths: -25,
        };
        let back: External = serde_json::from_str(&serde_json::to_string(&ext).unwrap()).unwrap();
        assert_eq!(back, ext);
    }

    #[test]
    fn only_a_late_synth_holds_the_mix_back() {
        let late = External { latency_tenths: 100, ..External::default() };
        assert_eq!(late.hold_back(48_000), 480);
        assert_eq!(late.latency_us(), 10_000);
        let early = External { latency_tenths: -100, ..External::default() };
        assert_eq!(early.hold_back(48_000), 0);
    }

    #[test]
    fn a_program_goes_out_after_its_bank_on_the_tracks_channel() {
        let ext = External { channel: 9, bank_msb: Some(2), program: Some(7), ..External::default() };
        assert_eq!(ext.program_messages(), vec![[0xB9, 0, 2], [0xC9, 7, 0]]);
        assert!(External::default().program_messages().is_empty());
    }

    #[test]
    fn a_port_names_its_track() {
        assert_eq!(short_name("Juno-106 MIDI 1"), "juno-106");
        assert_eq!(short_name("IAC Driver Bus 1"), "iac");
    }
}
