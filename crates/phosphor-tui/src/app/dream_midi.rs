//! App methods: a Dream patch's hardware layers on MIDI out.
//!
//! A hardware layer names a port by its name and a channel; the engine
//! needs the port's slot on the sender. The patch is built knowing the
//! slots of the ports that are open now, and built again when one opens
//! or closes (see `poll_dream_ports`), so a synth plugged in mid-set joins
//! the patch without a word from the player.

use phosphor_app::midi_out::External;
use phosphor_core::mixer::MidiRoute;

use super::App;

impl App {
    /// Where a hardware layer's notes go now: its port's slot when the
    /// port is open, nothing otherwise.
    pub(crate) fn dream_routes(&self) -> Box<dyn Fn(&External) -> Option<MidiRoute> + '_> {
        match self.midi_out.as_ref() {
            Some(out) => Box::new(move |ext: &External| {
                let ports = out.ports();
                phosphor_app::midi_out::route(ext, ports.slot(&ext.port).filter(|_| ports.is_open(&ext.port)))
            }),
            None => Box::new(phosphor_app::dream::build::no_routes),
        }
    }
}
