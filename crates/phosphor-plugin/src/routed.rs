//! MIDI an instrument sends on to a hardware synth.
//!
//! An instrument that plays several things at once — a Dream Synth patch
//! with a hardware synth as one of its layers — makes some of its notes
//! somewhere else: on a MIDI port, on a channel. It does not touch the port
//! (nothing on the audio thread does); it lists what it would send, with
//! where to, and the mixer's MIDI-out pass stamps and pushes each one as it
//! does an external-synth track's notes.

use crate::MidiEvent;

/// Where a note goes: a port on the MIDI sender and a channel on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiRoute {
    /// The port's slot on the sender.
    pub port: u8,
    /// The channel, 0..=15.
    pub channel: u8,
    /// How late the synth sounds, in microseconds: its notes leave this
    /// much earlier. Negative sends them later.
    pub latency_us: i32,
}

/// One event for a hardware synth, and where it goes. The event's own
/// channel is ignored: the route's is the one sent.
#[derive(Debug, Clone, Copy)]
pub struct RoutedEvent {
    pub route: MidiRoute,
    pub event: MidiEvent,
}
