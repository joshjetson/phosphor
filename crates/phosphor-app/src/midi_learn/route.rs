//! What the MIDI callback is told about learned controls.
//!
//! A knob that has been learned onto the cutoff must not also reach the
//! instrument as the CC it sends — on most instruments that CC means
//! something of its own, and one knob would be doing two things. A pad
//! learned as the play button must not also play a note. But the callback is
//! on a MIDI thread and the map is the app's, so the callback is told, in
//! atomics the app updates whenever the map changes: one bit per port, per
//! channel, per CC and per note, set when that control is learned. Reading a
//! bit is all the callback does — no lock, no allocation — and everything
//! not learned (the mod wheel, the sustain pedal, the keys) flows exactly as
//! before.
//!
//! **Ports by number.** The callback knows its port as a small number
//! handed to it when the port is opened ([`LearnRoute::port`]), and keeps it
//! for its life. Numbers are given out by name and never reused, so a
//! controller unplugged and plugged back in gets its old number and its
//! learned controls back. The deck's port is never given one: it is never
//! learned from, and a message with no number is never held back.
//!
//! **While learning.** With a learn armed, the next knob or pad is an answer
//! to a question, not a performance: every control change and note-on from
//! a learnable port is held back from the instrument until the learn is
//! done. Note-offs are let through, so a key held down when the learn was
//! armed still lets go.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use phosphor_midi::{MidiMessage, MidiMessageType};

use super::source::{Kind, Source};
use crate::surface::pads::{route, PadRoute, Routed};

/// The most ports that can have controls learned on them in one run.
pub const MAX_PORTS: usize = 16;

/// The number of a port that is never learned from — the deck's, or one past
/// [`MAX_PORTS`].
pub const NO_PORT: u8 = u8::MAX;

/// Words per port and channel: 128 bits for the CCs, 128 for the notes.
const WORDS: usize = 4;

/// The learned controls, as the MIDI callback sees them.
pub struct LearnRoute {
    listening: AtomicBool,
    claimed: Box<[AtomicU64]>,
    /// Port names by number. Touched only from the UI thread — when a port
    /// is opened and when the map changes — never by a callback.
    names: Mutex<Vec<String>>,
    /// What the map last said it listens to, so a port opened later can
    /// have its bits set.
    sources: Mutex<Vec<Source>>,
}

impl Default for LearnRoute {
    fn default() -> Self {
        Self {
            listening: AtomicBool::new(false),
            claimed: (0..MAX_PORTS * 16 * WORDS).map(|_| AtomicU64::new(0)).collect(),
            names: Mutex::new(Vec::new()),
            sources: Mutex::new(Vec::new()),
        }
    }
}

impl std::fmt::Debug for LearnRoute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LearnRoute").field("listening", &self.listening.load(Ordering::Relaxed)).finish()
    }
}

/// Which bit a control is: its port, channel, kind and number.
fn bit(port: usize, channel: u8, kind: Kind, number: u8) -> (usize, u64) {
    let offset = match kind {
        Kind::Cc => 0,
        Kind::Note => 128,
    } + usize::from(number & 0x7F);
    let base = (port * 16 + usize::from(channel & 0x0F)) * WORDS;
    (base + offset / 64, 1u64 << (offset % 64))
}

impl LearnRoute {
    /// The number for the port called `name`, given out now if it has none.
    /// [`NO_PORT`] once [`MAX_PORTS`] have been given out.
    pub fn port(&self, name: &str) -> u8 {
        let Ok(mut names) = self.names.lock() else { return NO_PORT };
        if let Some(at) = names.iter().position(|n| n == name) {
            return at as u8;
        }
        if names.len() >= MAX_PORTS {
            return NO_PORT;
        }
        names.push(name.to_string());
        let at = names.len() - 1;
        drop(names);
        // A controller plugged in after its controls were learned: its bits
        // go up now.
        self.refresh();
        at as u8
    }

    /// The name of port number `port`.
    #[must_use]
    pub fn port_name(&self, port: u8) -> Option<String> {
        self.names.lock().ok()?.get(usize::from(port)).cloned()
    }

    /// The map's controls, as of now.
    pub fn claim<'a>(&self, sources: impl IntoIterator<Item = &'a Source>) {
        if let Ok(mut held) = self.sources.lock() {
            *held = sources.into_iter().cloned().collect();
        }
        self.refresh();
    }

    /// Hold every control change and note-on back while a learn is waiting.
    pub fn listen(&self, on: bool) {
        self.listening.store(on, Ordering::Relaxed);
    }

    /// Set every word from the map. Each word is written once with its whole
    /// new value, so a callback reading mid-way sees a control either learned
    /// or not, never a word half cleared.
    fn refresh(&self) {
        let mut words = vec![0u64; self.claimed.len()];
        if let (Ok(names), Ok(sources)) = (self.names.lock(), self.sources.lock()) {
            for source in sources.iter() {
                if let Some(port) = names.iter().position(|n| *n == source.port) {
                    let (word, mask) = bit(port, source.channel, source.kind, source.number);
                    words[word] |= mask;
                }
            }
        }
        for (slot, word) in self.claimed.iter().zip(words) {
            slot.store(word, Ordering::Relaxed);
        }
    }

    /// Whether a message from port `port` is kept from the instrument.
    /// Real-time safe: atomics only.
    pub fn swallows(&self, port: u8, message: MidiMessageType) -> bool {
        let port = usize::from(port);
        if port >= MAX_PORTS {
            return false;
        }
        let (channel, kind, number, onset) = match message {
            MidiMessageType::ControlChange { channel, controller, .. } => (channel, Kind::Cc, controller, true),
            MidiMessageType::NoteOn { channel, note, velocity } => (channel, Kind::Note, note, velocity > 0),
            MidiMessageType::NoteOff { channel, note, .. } => (channel, Kind::Note, note, false),
            _ => return false,
        };
        if onset && self.listening.load(Ordering::Relaxed) {
            return true;
        }
        let (word, mask) = bit(port, channel, kind, number);
        self.claimed[word].load(Ordering::Relaxed) & mask != 0
    }
}

/// One message off port `port`, routed as the MIDI callback routes it: the
/// deck's routing ([`route`]), then a learned control held back from the
/// instrument, then the app's copy marked with the port it came in on. The
/// callback and the tests' controllers both call this, so the road a test's
/// knob takes is the road a real one does.
pub fn route_from_port(
    message: MidiMessage,
    port: u8,
    from_deck: bool,
    pads: &PadRoute,
    learned: &LearnRoute,
) -> Routed {
    let mut routed = route(message, from_deck, pads);
    if learned.swallows(port, message.message_type) {
        routed.engine = None;
    }
    routed.app = routed.app.from_port(port);
    routed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(channel: u8, controller: u8) -> MidiMessageType {
        MidiMessageType::ControlChange { channel, controller, value: 64 }
    }

    fn knob(port: &str, number: u8) -> Source {
        Source { port: port.into(), channel: 0, kind: Kind::Cc, number }
    }

    #[test]
    fn a_learned_control_is_held_back_and_its_neighbours_are_not() {
        let route = LearnRoute::default();
        let knobs = route.port("Knobs");
        route.claim([&knob("Knobs", 74)]);
        assert!(route.swallows(knobs, cc(0, 74)));
        assert!(!route.swallows(knobs, cc(0, 1)), "the mod wheel was held back");
        assert!(!route.swallows(knobs, cc(1, 74)), "another channel was held back");
        let keys = route.port("Keys");
        assert!(!route.swallows(keys, cc(0, 74)), "another port was held back");
    }

    #[test]
    fn a_learned_pad_is_held_back_going_down_and_coming_up() {
        let route = LearnRoute::default();
        let pads = route.port("Pads");
        route.claim([&Source { port: "Pads".into(), channel: 9, kind: Kind::Note, number: 36 }]);
        assert!(route.swallows(pads, MidiMessageType::NoteOn { channel: 9, note: 36, velocity: 99 }));
        assert!(route.swallows(pads, MidiMessageType::NoteOff { channel: 9, note: 36, velocity: 0 }));
        assert!(!route.swallows(pads, MidiMessageType::NoteOn { channel: 9, note: 37, velocity: 99 }));
        assert!(!route.swallows(pads, cc(9, 36)), "a CC with a learned note's number was held back");
    }

    #[test]
    fn a_port_opened_after_the_learn_gets_its_controls() {
        let route = LearnRoute::default();
        route.claim([&knob("Late", 20)]);
        let late = route.port("Late");
        assert!(route.swallows(late, cc(0, 20)));
        assert_eq!(route.port("Late"), late, "a port opened again got a new number");
        assert_eq!(route.port_name(late).as_deref(), Some("Late"));
    }

    #[test]
    fn forgetting_lets_a_control_through_again() {
        let route = LearnRoute::default();
        let knobs = route.port("Knobs");
        route.claim([&knob("Knobs", 74)]);
        route.claim(std::iter::empty());
        assert!(!route.swallows(knobs, cc(0, 74)));
    }

    #[test]
    fn a_waiting_learn_holds_back_onsets_but_lets_notes_go() {
        let route = LearnRoute::default();
        let keys = route.port("Keys");
        route.listen(true);
        assert!(route.swallows(keys, cc(0, 1)));
        assert!(route.swallows(keys, MidiMessageType::NoteOn { channel: 0, note: 60, velocity: 80 }));
        assert!(!route.swallows(keys, MidiMessageType::NoteOff { channel: 0, note: 60, velocity: 0 }));
        assert!(!route.swallows(keys, MidiMessageType::PitchBend { channel: 0, value: 0 }));
        assert!(!route.swallows(NO_PORT, cc(0, 1)), "the deck's port was held back");
        route.listen(false);
        assert!(!route.swallows(keys, cc(0, 1)));
    }

    #[test]
    fn ports_past_the_limit_are_never_learned_from() {
        let route = LearnRoute::default();
        for n in 0..MAX_PORTS {
            assert_ne!(route.port(&format!("port {n}")), NO_PORT);
        }
        assert_eq!(route.port("one too many"), NO_PORT);
        assert!(!route.swallows(NO_PORT, cc(0, 74)));
    }
}
