//! What the player does while playing that the panel does not hold: the
//! expression pedal, sent as controller 11.
//!
//! A pedal on a MIDI keyboard moves the organ's expression directly, so a
//! swell is the player's, not an automation lane's; the EXPR knob is where
//! the pedal rests without one. Whichever moved last has it: turning the
//! knob takes the pedal back. Controller 7 is left to the track's fader.

/// The live state of the player's pedals.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Performance {
    /// Where controller 11 put the expression pedal, while it has it.
    pedal: Option<f32>,
    /// The EXPR knob as it was last seen.
    knob: Option<f32>,
}

impl Performance {
    /// Controller `number` at `value` (0-127). Answers whether it was one
    /// of the organ's.
    pub(crate) fn controller(&mut self, number: u8, value: u8) -> bool {
        match number {
            11 => {
                self.pedal = Some(f32::from(value) / 127.0);
                true
            }
            _ => false,
        }
    }

    /// The expression pedal's position this block: the controller's, until
    /// the knob moves.
    pub(crate) fn expression(&mut self, knob: f32) -> f32 {
        if self.knob.is_some_and(|seen| seen.to_bits() != knob.to_bits()) {
            self.pedal = None;
        }
        self.knob = Some(knob);
        self.pedal.unwrap_or(knob)
    }

    /// Back to the panel: a render from the top plays what was saved.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
