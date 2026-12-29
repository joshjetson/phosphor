//! MIDI output to the Phosphor Deck: its lights.
//!
//! The deck is one more port of the MIDI out's port manager
//! ([`phosphor_midi::out::ports`]) — found by its name in the one port list,
//! kept open as long as it is plugged in, its messages sent by the one
//! sender — so there is a single scanner of output ports, not two. What
//! each light should show is worked out by
//! [`phosphor_app::surface::lights`]; this sends only what changed since the
//! deck was last told, a few bytes a frame at most, and says it all again
//! when the deck appears.
//!
//! Without a deck nothing here does anything: there is no port to find, and
//! [`DeckOut::show`] returns at once.

use std::time::{Duration, Instant};

use phosphor_app::surface::layout::{is_deck_port, ControlId, DECK_CHANNEL};
use phosphor_app::surface::lights::{note_of, Level, LIGHTS};
use phosphor_midi::out::ports::OutPorts;

/// How often every light is said again whether it changed or not. The deck
/// lights some things itself as they are pressed; this puts back anything
/// that drifted from what the screen shows.
const REFRESH: Duration = Duration::from_secs(4);

pub(crate) struct DeckOut {
    /// The deck's port, by name, while one is plugged in.
    port: Option<String>,
    /// What each light was last set to; `None` when it has not been, or
    /// should be said again.
    sent: [Option<u8>; LIGHTS],
    last_refresh: Instant,
}

impl DeckOut {
    pub(crate) fn new() -> Self {
        Self { port: None, sent: [None; LIGHTS], last_refresh: Instant::now() }
    }

    /// The deck's port among the ports there are, for the port manager to
    /// keep open; and, when it has just opened, every light forgotten — a
    /// deck that has just appeared knows nothing.
    pub(crate) fn find(&mut self, available: &[String]) -> Option<String> {
        self.port = available.iter().find(|name| is_deck_port(name)).cloned();
        self.port.clone()
    }

    /// Ports that have just opened: the deck's among them is told
    /// everything again.
    pub(crate) fn opened(&mut self, opened: &[String]) {
        if self.port.as_ref().is_some_and(|port| opened.contains(port)) {
            self.sent = [None; LIGHTS];
        }
    }

    /// Whether a deck is there to be lit.
    pub(crate) fn connected(&self, ports: &OutPorts) -> bool {
        self.port.as_deref().is_some_and(|port| ports.is_open(port))
    }

    /// A control on the deck was touched: the deck may have changed its own
    /// light, so say it again on the next frame.
    pub(crate) fn forget(&mut self, id: ControlId) {
        if let Some(light) = phosphor_app::surface::layout::control(id).light {
            self.sent[usize::from(light)] = None;
        }
    }

    /// Send whatever differs from what the deck was last told.
    pub(crate) fn show(&mut self, levels: &[Level; LIGHTS], ports: &OutPorts) {
        let Some(port) = self.port.clone().filter(|port| ports.is_open(port)) else { return };
        if self.last_refresh.elapsed() >= REFRESH {
            self.last_refresh = Instant::now();
            self.sent = [None; LIGHTS];
        }
        let mut messages = Vec::new();
        for (i, level) in levels.iter().enumerate() {
            let want = match (*level, self.sent[i]) {
                (Level::Set(v), sent) if sent != Some(v) => Some(v),
                // Handing a light back to the deck: dark first, so a step
                // that was lit does not stay lit over a pad that is a note.
                (Level::Deck, Some(v)) if v != 0 => Some(0),
                _ => None,
            };
            let Some(v) = want else { continue };
            let Some(note) = note_of(i) else { continue };
            messages.push([0x90 | DECK_CHANNEL, note, v]);
            self.sent[i] = match level {
                Level::Set(_) => Some(v),
                Level::Deck => Some(0),
            };
        }
        if !messages.is_empty() {
            ports.send_now(&port, messages);
        }
    }
}
