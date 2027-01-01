//! Following a MIDI clock, on the screen's side: which input is followed,
//! the words the transport and the setup card say about it, and what the
//! player's own keys are told while a master runs the song.
//!
//! Which input is followed is how the studio is wired, not part of a song,
//! so it is a preference of the computer (`config.json`, under [`PREF`]),
//! kept by the port's name like the clock's outputs
//! ([`crate::midi_out::clock`]). A port that is not plugged in keeps the
//! setting: the song waits for its clock, and says so.
//!
//! The engine does the following (`phosphor_core::mixer::clock_follow`);
//! this reads its status and words it.

use std::sync::Arc;

use phosphor_core::mixer::{FollowState, FollowStatus};

/// The `config.json` key: the name of the input followed, or nothing.
pub const PREF: &str = "midi_follow";

/// How a word on the transport is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The master's tempo, steady.
    Steady,
    /// No clock yet: nothing to read.
    Waiting,
    /// The clock stopped coming while the master ran.
    Lost,
}

/// Following, as the screen keeps it.
#[derive(Debug, Default)]
pub struct MidiSync {
    /// The input followed, by name; `None` for the song's own clock.
    pub port: Option<String>,
    /// The inputs there are now, the deck's left out: what `f` steps
    /// through.
    pub inputs: Vec<String>,
    /// What the engine says of the clock it follows.
    pub status: Arc<FollowStatus>,
}

impl MidiSync {
    /// The input as the preference keeps it; nothing for a missing or
    /// unreadable one, or an empty name.
    #[must_use]
    pub fn from_pref(value: Option<&serde_json::Value>) -> Option<String> {
        value.and_then(serde_json::Value::as_str).filter(|name| !name.is_empty()).map(str::to_string)
    }

    /// The preference to keep: the input's name, or null for internal.
    #[must_use]
    pub fn to_pref(&self) -> serde_json::Value {
        self.port.as_deref().map_or(serde_json::Value::Null, serde_json::Value::from)
    }

    #[must_use]
    pub fn following(&self) -> bool {
        self.port.is_some()
    }

    /// Whether the input followed is plugged in.
    #[must_use]
    pub fn present(&self) -> bool {
        self.port.as_ref().is_some_and(|p| self.inputs.contains(p))
    }

    /// What `f` on the setup card moves on to: internal, then each input
    /// there is in turn, then internal again. An input followed that is not
    /// plugged in goes on to the first there is.
    #[must_use]
    pub fn next_port(&self) -> Option<String> {
        let at = self.port.as_ref().and_then(|p| self.inputs.iter().position(|i| i == p));
        match (self.port.is_some(), at) {
            (false, _) | (true, None) => self.inputs.first().cloned(),
            (true, Some(i)) => self.inputs.get(i + 1).cloned(),
        }
    }

    /// What the clock followed is doing; off when the song keeps its own.
    /// Chosen a moment ago, before the engine has said anything, it is
    /// waiting.
    #[must_use]
    pub fn state(&self) -> FollowState {
        match self.status.state() {
            _ if !self.following() => FollowState::Off,
            FollowState::Off => FollowState::Waiting,
            state => state,
        }
    }

    /// The transport's tempo cell while following: "ext:" and the master's
    /// tempo to a tenth — "ext:--.-" before any clock has said it, and
    /// "lost" after it while the song rides on. `None` on the song's own
    /// clock, when the cell is the song's tempo.
    #[must_use]
    pub fn tempo_cell(&self) -> Option<(String, Tone)> {
        let state = self.state();
        if state == FollowState::Off {
            return None;
        }
        let bpm = self.status.centibpm().map_or_else(|| "--.-".to_string(), |c| format!("{:.1}", f64::from(c) / 100.0));
        Some(match state {
            FollowState::Lost => (format!("{bpm} lost"), Tone::Lost),
            FollowState::Waiting => (bpm, Tone::Waiting),
            _ => (bpm, Tone::Steady),
        })
    }

    /// The setup card's sync line.
    #[must_use]
    pub fn card_words(&self) -> String {
        match self.port.as_deref() {
            None => "internal \u{b7} the song's own tempo".to_string(),
            Some(port) if !self.present() => format!("follow {port} (gone)"),
            Some(port) => {
                let doing = match self.state() {
                    FollowState::Waiting | FollowState::Off => "waiting for clock",
                    FollowState::Stopped => "stopped",
                    FollowState::Free => "clock only",
                    FollowState::Running => "playing",
                    FollowState::Lost => "clock lost",
                };
                format!("follow {port} \u{b7} {doing}")
            }
        }
    }

    /// What play is told while following, when it cannot start the song:
    /// the master is stopped, or no clock has come. `None` when play joins
    /// the master on its next bar line.
    #[must_use]
    pub fn play_refusal(&self) -> Option<String> {
        let port = self.port.as_deref()?;
        match self.state() {
            FollowState::Running | FollowState::Free | FollowState::Lost | FollowState::Off => None,
            FollowState::Waiting => Some(format!("waiting for clock from {port} \u{b7} Space+G to go internal")),
            FollowState::Stopped => Some(format!("{port} is stopped \u{b7} press play there")),
        }
    }

    /// What a tempo edit is told while following.
    #[must_use]
    pub fn tempo_refusal(&self) -> Option<String> {
        self.port.as_deref().map(|port| format!("tempo follows {port} \u{b7} Space+G to go internal"))
    }

    /// Whether the clock going out to `output` is held while following,
    /// so the master is never sent its own clock back.
    #[must_use]
    pub fn holds_clock_out(&self, output: &str) -> bool {
        self.port.as_deref().is_some_and(|input| same_device(input, output))
    }
}

/// Whether an input and an output are one device's two ends: the same
/// name, as macOS and Linux give them, or the same once the words Windows
/// adds for the direction ("MIDIIN2 (TR-8)", "MIDIOUT2 (TR-8)") are taken
/// out. A loopback bus is the same name both ways, and counts.
#[must_use]
pub fn same_device(input: &str, output: &str) -> bool {
    let bare = |name: &str| {
        let lower = name.to_lowercase();
        let lower = lower.replace("midiin", "midi").replace("midiout", "midi");
        lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty() && !matches!(*word, "in" | "out" | "input" | "output"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    input == output || bare(input) == bare(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sync(port: Option<&str>, inputs: &[&str]) -> MidiSync {
        MidiSync { port: port.map(str::to_string), inputs: inputs.iter().map(|s| s.to_string()).collect(), ..MidiSync::default() }
    }

    #[test]
    fn f_steps_internal_then_every_input_then_internal() {
        let mut s = sync(None, &["TR-8", "Keystep"]);
        let mut seen = Vec::new();
        for _ in 0..3 {
            s.port = s.next_port();
            seen.push(s.port.clone());
        }
        assert_eq!(seen, [Some("TR-8".to_string()), Some("Keystep".to_string()), None]);
        // Followed but unplugged: on to the first there is.
        let s = sync(Some("Digitakt"), &["TR-8"]);
        assert!(!s.present());
        assert_eq!(s.next_port().as_deref(), Some("TR-8"));
        assert_eq!(sync(None, &[]).next_port(), None);
    }

    #[test]
    fn the_preference_is_the_name_and_survives_a_save() {
        let s = sync(Some("TR-8"), &[]);
        assert_eq!(MidiSync::from_pref(Some(&s.to_pref())).as_deref(), Some("TR-8"));
        assert_eq!(MidiSync::from_pref(Some(&sync(None, &[]).to_pref())), None);
        assert_eq!(MidiSync::from_pref(Some(&serde_json::json!(7))), None);
        assert_eq!(MidiSync::from_pref(None), None);
    }

    #[test]
    fn the_transport_says_ext_and_the_tempo_to_a_tenth() {
        assert_eq!(sync(None, &[]).tempo_cell(), None);
        let s = sync(Some("TR-8"), &["TR-8"]);
        // The engine has said nothing yet: waiting for the clock.
        assert_eq!(s.state(), FollowState::Waiting);
        assert_eq!(s.tempo_cell(), Some(("--.-".to_string(), Tone::Waiting)));
        assert!(s.play_refusal().unwrap().starts_with("waiting for clock from TR-8"));
        assert!(s.tempo_refusal().unwrap().starts_with("tempo follows TR-8"));
        assert_eq!(s.card_words(), "follow TR-8 \u{b7} waiting for clock");
        assert!(sync(Some("TR-8"), &[]).card_words().ends_with("(gone)"));
        assert!(sync(None, &[]).card_words().starts_with("internal"));
    }

    #[test]
    fn a_device_is_known_by_both_its_ends() {
        assert!(same_device("TR-8", "TR-8"));
        assert!(same_device("IAC Driver Bus 1", "IAC Driver Bus 1"));
        assert!(same_device("MIDIIN2 (Digitakt)", "MIDIOUT2 (Digitakt)"));
        assert!(same_device("Keystep In", "Keystep Out"));
        assert!(!same_device("TR-8", "TR-6S"));
        assert!(!same_device("IAC Driver Bus 1", "IAC Driver Bus 2"));
        let s = sync(Some("TR-8"), &["TR-8"]);
        assert!(s.holds_clock_out("TR-8") && !s.holds_clock_out("Juno"));
    }
}
