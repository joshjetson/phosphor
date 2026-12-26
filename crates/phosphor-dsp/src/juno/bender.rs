//! The bender: a Juno's lever, side to side for pitch and pushed away for
//! the LFO, played from a MIDI keyboard's pitch wheel and mod wheel.

use phosphor_plugin::MidiEvent;

/// Where the lever is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Bender {
    /// Side to side, −1 to 1: the pitch wheel.
    pub(super) bend: f64,
    /// Pushed away, 0 to 1, for vibrato: the mod wheel, CC 1.
    pub(super) wheel: f64,
}

impl Bender {
    /// Follow `event` if it moves the lever; `false` for anything else.
    pub(super) fn follow(&mut self, event: &MidiEvent) -> bool {
        match (event.status & 0xF0, event.data1) {
            (0xE0, _) => self.bend = crate::midi::pitch_bend(event),
            (0xB0, 1) => self.wheel = f64::from(event.data2) / 127.0,
            _ => return false,
        }
        true
    }

    /// Back to rest, as a reset leaves a lever nobody is holding.
    pub(super) fn centre(&mut self) {
        *self = Self::default();
    }
}
