//! Which ports the MIDI clock goes to, and how early: a preference of the
//! machine, kept in `config.json` under [`PREF`] — the studio's cables, not
//! a song's. A port that is not plugged in keeps its setting for when it
//! is.

use phosphor_midi::out::schedule::{ClockMode, ClockOut};
use serde::{Deserialize, Serialize};

/// The `config.json` key.
pub const PREF: &str = "midi_clock";

/// The furthest a port's clock can be moved, in tenths of a millisecond.
pub const MAX_OFFSET_TENTHS: i16 = 500;

/// One port the clock goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockPort {
    pub port: String,
    /// `play` or `always`.
    pub mode: String,
    /// How late the device follows the clock, in tenths of a millisecond:
    /// the clock leaves this much earlier. Negative sends it later.
    #[serde(default)]
    pub offset_tenths: i16,
}

/// Every port's clock setting. A port not listed gets no clock.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClockPrefs {
    pub ports: Vec<ClockPort>,
}

impl ClockPrefs {
    /// From the preference as `config.json` holds it; nothing for a
    /// missing or unreadable one.
    #[must_use]
    pub fn from_value(value: Option<serde_json::Value>) -> Self {
        let ports = value.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        Self { ports }
    }

    /// The preference to keep.
    #[must_use]
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::to_value(&self.ports).unwrap_or_default()
    }

    fn find(&self, port: &str) -> Option<&ClockPort> {
        self.ports.iter().find(|p| p.port == port)
    }

    /// When `port` gets the clock, and how early.
    #[must_use]
    pub fn of(&self, port: &str) -> ClockOut {
        self.find(port).map_or_else(ClockOut::default, |p| ClockOut {
            mode: match p.mode.as_str() {
                "always" => ClockMode::Always,
                "play" => ClockMode::Play,
                _ => ClockMode::Off,
            },
            offset_us: i32::from(p.offset_tenths) * 100,
        })
    }

    /// `port`'s mode moved on: off, while playing, always, off. Answers
    /// the new one.
    pub fn cycle(&mut self, port: &str, back: bool) -> ClockMode {
        let order = [ClockMode::Off, ClockMode::Play, ClockMode::Always];
        let at = order.iter().position(|m| *m == self.of(port).mode).unwrap_or(0);
        let next = order[if back { (at + 2) % 3 } else { (at + 1) % 3 }];
        let offset = self.find(port).map_or(0, |p| p.offset_tenths);
        self.ports.retain(|p| p.port != port);
        if let Some(mode) = mode_word(next) {
            self.ports.push(ClockPort { port: port.to_string(), mode: mode.to_string(), offset_tenths: offset });
        }
        next
    }

    /// `port`'s offset moved a tenth of a millisecond, or a whole one with
    /// `big`. Only a port the clock goes to has one.
    pub fn step_offset(&mut self, port: &str, up: bool, big: bool) -> bool {
        let Some(p) = self.ports.iter_mut().find(|p| p.port == port) else { return false };
        let by = if big { 10 } else { 1 };
        let next = (if up { p.offset_tenths + by } else { p.offset_tenths - by }).clamp(-MAX_OFFSET_TENTHS, MAX_OFFSET_TENTHS);
        let changed = next != p.offset_tenths;
        p.offset_tenths = next;
        changed
    }

    /// What the engine is told: whether any port takes the clock, and
    /// whether any takes it while stopped.
    #[must_use]
    pub fn engine(&self) -> (bool, bool) {
        let modes = self.ports.iter().map(|p| self.of(&p.port).mode);
        modes.fold((false, false), |(on, always), m| (on || m != ClockMode::Off, always || m == ClockMode::Always))
    }
}

/// The word a mode is kept as; none for off, which is kept as nothing.
#[must_use]
pub fn mode_word(mode: ClockMode) -> Option<&'static str> {
    match mode {
        ClockMode::Off => None,
        ClockMode::Play => Some("play"),
        ClockMode::Always => Some("always"),
    }
}

/// The mode in the player's words.
#[must_use]
pub fn mode_label(mode: ClockMode) -> &'static str {
    match mode {
        ClockMode::Off => "off",
        ClockMode::Play => "while playing",
        ClockMode::Always => "always",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_cycles_off_play_always_and_keeps_its_offset() {
        let mut prefs = ClockPrefs::default();
        assert_eq!(prefs.cycle("TR-8", false), ClockMode::Play);
        assert!(prefs.step_offset("TR-8", true, true));
        assert_eq!(prefs.cycle("TR-8", false), ClockMode::Always);
        assert_eq!(prefs.of("TR-8").offset_us, 1_000);
        assert_eq!(prefs.engine(), (true, true));
        assert_eq!(prefs.cycle("TR-8", false), ClockMode::Off);
        assert!(prefs.ports.is_empty());
        assert_eq!(prefs.engine(), (false, false));
        assert!(!prefs.step_offset("TR-8", true, false), "a port with no clock took an offset");
    }

    #[test]
    fn the_preference_survives_a_save_and_a_bad_one_is_nothing() {
        let mut prefs = ClockPrefs::default();
        prefs.cycle("Digitakt", true);
        let back = ClockPrefs::from_value(Some(prefs.to_value()));
        assert_eq!(back, prefs);
        assert_eq!(back.of("Digitakt").mode, ClockMode::Always);
        assert!(ClockPrefs::from_value(Some(serde_json::json!("nonsense"))).ports.is_empty());
    }
}
