//! MIDI out, on the screen's side: the ports, kept open as the tracks and
//! the clock want them, and the engine and the synths kept in step with
//! the tracks every frame (see [`phosphor_app::midi_out::sync`]).

use phosphor_app::midi_out::clock::{ClockPrefs, PREF};
use phosphor_app::midi_out::sync::{wanted, Order, Sent};
use phosphor_core::mixer::MixerCommand;
use phosphor_midi::out::ports::OutPorts;

use super::App;

/// The ports and what was last sent through them.
pub(crate) struct MidiOut {
    ports: OutPorts,
    sent: Sent,
    /// The clock's on and always flags, as the engine was last told.
    clock: Option<(bool, bool)>,
    orders: Vec<Order>,
    /// Whether the player has been told that the ring overflowed: once a
    /// run is enough to say it.
    told_dropped: bool,
    /// Where each Dream track's hardware layers were last built to send.
    pub(crate) dream: phosphor_app::dream::hardware::Routes,
}

impl MidiOut {
    /// Start the sender, and the ring's engine end to hand the mixer.
    pub(crate) fn start() -> (Self, phosphor_midi::out::OutTx) {
        let (ports, tx) = OutPorts::start();
        let dream = phosphor_app::dream::hardware::Routes::default();
        (Self { ports, sent: Sent::default(), clock: None, orders: Vec::new(), told_dropped: false, dream }, tx)
    }

    /// The port manager, which the deck's lights go out through too.
    pub(crate) fn ports(&self) -> &OutPorts {
        &self.ports
    }
}

/// The clock's settings as `config.json` keeps them.
pub(crate) fn clock_prefs() -> ClockPrefs {
    ClockPrefs::from_value(phosphor_app::config::read(PREF))
}

impl App {
    /// Called every frame: the ports looked for when due, and whatever the
    /// tracks or the clock settings changed sent on.
    pub(crate) fn poll_midi_out(&mut self) {
        let Some(out) = self.midi_out.as_mut() else { return };
        out.ports.poll();
        let mut names = wanted(&self.nav.tracks, &self.nav.midi_out.clock);
        // The deck's lights go out of the same manager: one port list.
        let deck = self.deck_out.as_mut().and_then(|deck| deck.find(out.ports.available()));
        if let Some(deck) = deck.filter(|d| !names.contains(d)) {
            names.push(deck);
        }
        out.ports.want(names.iter().map(String::as_str));
        // The clock is never sent back to the master it follows: held
        // while following, the setting kept for when it is not.
        let sync = &self.nav.midi_sync;
        for port in &self.nav.midi_out.clock.ports {
            let clock = if sync.holds_clock_out(&port.port) { Default::default() } else { self.nav.midi_out.clock.of(&port.port) };
            out.ports.set_clock(&port.port, clock);
        }
        let opened = out.ports.take_opened();
        if let Some(deck) = self.deck_out.as_mut() {
            deck.opened(&opened);
        }
        // Asleep while nothing can come, the sender is woken whenever
        // something may: the song playing or counting in, or the player
        // on an external synth, whose keys go straight out. A wake-up a
        // frame then, and none at all otherwise.
        let transport = &self.engine.transport;
        let live = self.nav.current_track().is_some_and(phosphor_app::state::TrackState::plays_hardware);
        if transport.is_playing() || transport.is_counting_in() || live {
            out.ports.wake();
        }
        if out.ports.dropped() > 0 && !out.told_dropped {
            out.told_dropped = true;
            self.status_message =
                Some(("MIDI out fell behind \u{b7} its notes were let go".to_string(), std::time::Instant::now()));
        }
        let ports = &out.ports;
        out.sent.sync(&self.nav.tracks, |name| ports.slot(name).filter(|_| ports.is_open(name)), &opened, &mut out.orders);
        for order in out.orders.drain(..) {
            match order {
                Order::Route { track_id, route } => {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetMidiRoute { track_id, route });
                    // The engine answers a route's change with a cut.
                    out.ports.wake();
                }
                Order::Send { port, messages } => out.ports.send_now(&port, messages),
            }
        }
        // A Dream patch whose hardware layer's port came or went is built
        // again, after this borrow of the ports ends.
        let moved = out.dream.moved(&self.nav.tracks, &|ext| {
            phosphor_app::midi_out::route(ext, ports.slot(&ext.port).filter(|_| ports.is_open(&ext.port)))
        });
        // The engine makes the clock only while a port it goes to is open:
        // with none plugged in, it pushes nothing for the sender to wake to.
        let prefs = &self.nav.midi_out.clock;
        let sending = |p: &&phosphor_app::midi_out::clock::ClockPort| out.ports.is_open(&p.port) && !sync.holds_clock_out(&p.port);
        let live_clock = ClockPrefs { ports: prefs.ports.iter().filter(sending).cloned().collect() };
        let clock = live_clock.engine();
        if out.clock != Some(clock) {
            out.clock = Some(clock);
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetClockOut { on: clock.0, always: clock.1 });
            out.ports.wake();
        }
        // The screen's copy of the list, only when it changed.
        let open: Vec<String> = names.into_iter().filter(|n| out.ports.is_open(n)).collect();
        if self.nav.midi_out.ports != out.ports.available() {
            self.nav.midi_out.ports = out.ports.available().to_vec();
        }
        if self.nav.midi_out.open != open {
            self.nav.midi_out.open = open;
        }
        for idx in moved {
            self.install_dream(idx);
        }
    }

    /// Read the port list now, rather than at the next rescan: the port
    /// list was opened, and should show what is plugged in this moment.
    pub(crate) fn rescan_midi_out(&mut self) {
        if let Some(out) = self.midi_out.as_mut() {
            out.ports.rescan();
            self.nav.midi_out.ports = out.ports.available().to_vec();
        }
    }

    /// The clock's settings changed on the setup card: kept for this
    /// machine; the engine and the ports follow on the next frame.
    pub(crate) fn save_clock_prefs(&mut self) {
        phosphor_app::config::write(PREF, self.nav.midi_out.clock.to_value());
    }

    /// The panic key's part for the synths on MIDI out: every note ended,
    /// all notes off and all sound off on every channel of every port.
    pub(crate) fn midi_out_panic(&self) {
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::MidiPanic);
        if let Some(out) = self.midi_out.as_ref() {
            out.ports.wake();
        }
    }
}
