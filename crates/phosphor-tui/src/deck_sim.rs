//! A Phosphor Deck in software, for tests.
//!
//! It does what the hardware does and nothing more: every gesture becomes the
//! three bytes the panel's table says that control sends
//! ([`phosphor_app::surface::layout::encode`]), parsed as the MIDI layer
//! parses a real message, routed as the MIDI callback routes it
//! ([`phosphor_app::midi_learn::route::route_from_port`]), and handed to the app through
//! the same tap a real deck's messages arrive on. A journey written against this is a journey a
//! player can make with the hardware — no key a test types reaches the app
//! by any other road.

use phosphor_app::surface::layout::{ControlId, DeckInput, COLUMNS};
use phosphor_core::EngineConfig;

use crate::app::App;

pub(crate) struct DeckSim {
    pub(crate) app: App,
    /// What reached the instrument: the notes the pads became.
    pub(crate) played: Vec<phosphor_midi::MidiMessageType>,
}

impl DeckSim {
    /// A headless app with the deck attached, its pickers looking at
    /// `scratch` so no test reads or writes the home directory.
    pub(crate) fn new(scratch: &std::path::Path) -> Self {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.browse_samples = Some(scratch.join("samples"));
        app.browse_sessions = Some(scratch.join("sessions"));
        let _ = std::fs::create_dir_all(scratch.join("samples"));
        let _ = std::fs::create_dir_all(scratch.join("sessions"));
        Self { app, played: Vec::new() }
    }

    fn send(&mut self, input: DeckInput) {
        self.send_at(input, None);
    }

    /// [`Self::send`], stamped as arriving at `stamp` on the MIDI clock, as
    /// the receipt site stamps a real message.
    fn send_at(&mut self, input: DeckInput, stamp: Option<u64>) {
        let bytes = phosphor_app::surface::layout::encode(input);
        let mut message = phosphor_midi::MidiMessage::from_bytes(&bytes).expect("three bytes parse");
        message.received_micros = stamp.or(message.received_micros);
        // The deck's port has no number for MIDI learn, as in the callback.
        let routed = phosphor_app::midi_learn::route::route_from_port(
            message,
            phosphor_app::midi_learn::NO_PORT,
            true,
            &self.app.deck_pads,
            &self.app.learn_route,
        );
        if let Some(note) = routed.engine {
            self.played.push(note.message_type);
        }
        self.app.handle_tap(routed.app);
    }

    /// Press and let go.
    pub(crate) fn press(&mut self, id: ControlId) -> &mut Self {
        self.send(DeckInput::Press(id));
        self.send(DeckInput::Release(id));
        self
    }

    /// Press and let go, both arriving at `stamp`.
    pub(crate) fn press_at(&mut self, id: ControlId, stamp: u64) -> &mut Self {
        self.send_at(DeckInput::Press(id), Some(stamp));
        self.send_at(DeckInput::Release(id), Some(stamp));
        self
    }

    /// Press `id` `times` times.
    pub(crate) fn tap(&mut self, id: ControlId, times: usize) -> &mut Self {
        for _ in 0..times {
            self.press(id);
        }
        self
    }

    /// Press with SHIFT held.
    pub(crate) fn shift(&mut self, id: ControlId) -> &mut Self {
        self.send(DeckInput::Press(ControlId::Shift));
        self.press(id);
        self.send(DeckInput::Release(ControlId::Shift));
        self
    }

    /// Turn an encoder by `detents` clicks, one message per click as the
    /// firmware sends them at normal speed.
    pub(crate) fn turn(&mut self, id: ControlId, detents: i8) -> &mut Self {
        let step = if detents >= 0 { 1 } else { -1 };
        for _ in 0..detents.unsigned_abs() {
            self.send(DeckInput::Turn(id, step));
        }
        self
    }

    /// Slide fader `n` from where it is to `to`, through every position
    /// between, as a hand does.
    pub(crate) fn slide(&mut self, n: u8, from: u8, to: u8) -> &mut Self {
        assert!(n < COLUMNS);
        let id = ControlId::Fader(n);
        if from <= to {
            for p in from..=to {
                self.send(DeckInput::Move(id, p));
            }
        } else {
            for p in (to..=from).rev() {
                self.send(DeckInput::Move(id, p));
            }
        }
        self
    }

    /// Strike pad `n` at `velocity`: a step on a step grid, a note
    /// everywhere else.
    pub(crate) fn hit(&mut self, n: u8, velocity: u8) -> &mut Self {
        self.send(DeckInput::Hit(ControlId::Pad(n), velocity));
        self.send(DeckInput::Release(ControlId::Pad(n)));
        self
    }

    /// A note from the keyboard the deck is clamped to, on channel 1 — the
    /// performance road, which the pads also take when they are notes.
    pub(crate) fn play(&mut self, note: u8, velocity: u8) -> &mut Self {
        use phosphor_midi::MidiMessageType::{NoteOff, NoteOn};
        self.app.handle_tap_event(NoteOn { channel: 0, note, velocity }, None);
        self.app.handle_tap_event(NoteOff { channel: 0, note, velocity: 0 }, None);
        self
    }

    /// What the status line says right now.
    pub(crate) fn flash(&self) -> String {
        self.app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }
}

impl DeckSim {
    /// The deck's line on screen.
    pub(crate) fn strip(&self) -> String {
        self.app.nav.deck_strip.clone().unwrap_or_default()
    }

    /// Which screen has the keys.
    pub(crate) fn screen(&self) -> phosphor_app::surface::screen::Screen {
        phosphor_app::surface::screen::screen(&self.app.nav)
    }
}
