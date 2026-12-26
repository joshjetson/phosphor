//! What the player does while playing that the panel does not hold: the
//! expression pedal, and the Leslie's speed from the mod wheel or the
//! sustain pedal.
//!
//! A pedal on a MIDI keyboard moves the organ's expression directly
//! (controller 11), so a swell is the player's, not an automation lane's;
//! the EXPR knob is where the pedal rests without one. The mod wheel pushed
//! past 72 of its 127 sends the Leslie fast and pulled back to 56 sends it
//! slow, the gap between the two so a wheel resting near the middle does
//! not flutter between speeds (E: the thresholds). The sustain pedal
//! toggles slow and fast on each press, as the half-moon switch would —
//! only when the panel's SUS PED says so, since a sustain pedal that
//! suddenly spins a speaker is a surprise. Whichever moved last has the
//! control: turning the panel's knob or switch takes it back. Controller 7
//! is left to the track's fader.

use super::leslie::Speed;

/// The mod wheel's two thresholds for the Leslie's speed.
const WHEEL_FAST: u8 = 72;
const WHEEL_SLOW: u8 = 56;

/// The live state of the player's controllers.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Performance {
    /// Where controller 11 put the expression pedal, while it has it, and
    /// the EXPR knob as it was last seen.
    pedal: Option<f32>,
    pedal_knob: Option<f32>,
    /// The speed the wheel or the sustain pedal chose, while they have it,
    /// and the speed switch as it was last seen.
    speed: Option<Speed>,
    speed_switch: Option<Speed>,
    /// Which side of its thresholds the wheel was last on, and whether the
    /// sustain pedal is down.
    wheel_fast: bool,
    sustain_down: bool,
}

impl Performance {
    /// Controller `number` at `value` (0-127); `sustain_leslie` is whether
    /// the sustain pedal switches the Leslie.
    pub(crate) fn controller(&mut self, number: u8, value: u8, sustain_leslie: bool) {
        match number {
            1 if value >= WHEEL_FAST && !self.wheel_fast => {
                self.wheel_fast = true;
                self.speed = Some(Speed::Fast);
            }
            1 if value <= WHEEL_SLOW && self.wheel_fast => {
                self.wheel_fast = false;
                self.speed = Some(Speed::Slow);
            }
            11 => self.pedal = Some(f32::from(value) / 127.0),
            64 if sustain_leslie => {
                let down = value >= 64;
                if down && !self.sustain_down {
                    let now = self.speed.or(self.speed_switch).unwrap_or(Speed::Slow);
                    self.speed = Some(if now == Speed::Fast { Speed::Slow } else { Speed::Fast });
                }
                self.sustain_down = down;
            }
            _ => {}
        }
    }

    /// The expression pedal's position this block: the controller's, until
    /// the knob moves.
    pub(crate) fn expression(&mut self, knob: f32) -> f32 {
        if self.pedal_knob.is_some_and(|seen| seen.to_bits() != knob.to_bits()) {
            self.pedal = None;
        }
        self.pedal_knob = Some(knob);
        self.pedal.unwrap_or(knob)
    }

    /// The Leslie's speed this block: the wheel's or the pedal's, until the
    /// switch moves.
    pub(crate) fn speed(&mut self, switch: Speed) -> Speed {
        if self.speed_switch.is_some_and(|seen| seen != switch) {
            self.speed = None;
        }
        self.speed_switch = Some(switch);
        self.speed.unwrap_or(switch)
    }

    /// Back to the panel: a render from the top plays what was saved.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
