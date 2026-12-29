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
}

impl MidiOut {
    /// Start the sender, and the ring's engine end to hand the mixer.
    pub(crate) fn start() -> (Self, phosphor_midi::out::OutTx) {
        let (ports, tx) = OutPorts::start();
        (Self { ports, sent: Sent::default(), clock: None, orders: Vec::new() }, tx)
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
        let names = wanted(&self.nav.tracks, &self.nav.midi_out.clock);
        out.ports.want(names.iter().map(String::as_str));
        for port in &self.nav.midi_out.clock.ports {
            out.ports.set_clock(&port.port, self.nav.midi_out.clock.of(&port.port));
        }
        let opened = out.ports.take_opened();
        let ports = &out.ports;
        out.sent.sync(&self.nav.tracks, |name| ports.slot(name).filter(|_| ports.is_open(name)), &opened, &mut out.orders);
        for order in out.orders.drain(..) {
            match order {
                Order::Route { track_id, route } => {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetMidiRoute { track_id, route });
                }
                Order::Program { port, messages } => out.ports.send_now(&port, messages),
            }
        }
        let clock = self.nav.midi_out.clock.engine();
        if out.clock != Some(clock) {
            out.clock = Some(clock);
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetClockOut { on: clock.0, always: clock.1 });
        }
        // The screen's copy of the list, only when it changed.
        let open: Vec<String> = names.into_iter().filter(|n| out.ports.is_open(n)).collect();
        if self.nav.midi_out.ports != out.ports.available() {
            self.nav.midi_out.ports = out.ports.available().to_vec();
        }
        if self.nav.midi_out.open != open {
            self.nav.midi_out.open = open;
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
    }
}
