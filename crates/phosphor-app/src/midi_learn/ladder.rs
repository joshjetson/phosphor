//! The rungs an absolute knob climbs on each kind of control.
//!
//! A controller's knob has 128 positions. What it is learned onto moves in
//! steps of its own: a fader in decibels, pan in twentieths, a send in
//! decibels with silence below them, an instrument's knob in 128 positions of
//! its own, a selector in its choices. A rung is one of those steps, counted
//! in the units the control's own keys step in — so the distance from where
//! the control is to where the knob asks for is a number of presses, and the
//! knob moves the control through the same step function the keys do, with
//! the same undo and the same readout.
//!
//! The pickup ([`crate::surface::fader::Pickup::follow`]) compares rungs: a
//! knob takes over once it reaches the rung the control is on.

use crate::state::TrackState;
use crate::surface::fader::{position_db, FLOOR_DB};

/// The rung a silent send stands on: the level at which the strip's own
/// send step closes it.
pub const SEND_SILENT: i32 = phosphor_core::fx::SILENT_DB as i32;

/// Steps of pan from the centre to either end.
const PAN_SIDE: i32 = (1.0 / TrackState::PAN_STEP + 0.5) as i32;

/// Which ladder a control is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ladder {
    /// A track's fader: 1 dB steps, silence the rung below the floor — the
    /// deck's own fader curve.
    Volume,
    /// Hard left to hard right in the strip's pan steps.
    Pan,
    /// A send: silence at the bottom of the knob, then the useful travel up
    /// to unity in 1 dB steps.
    Send,
    /// An instrument's continuous control: 128 positions, one per knob
    /// position.
    Knob,
    /// A selector with this many choices, spread evenly over the knob.
    Choices(usize),
}

impl Ladder {
    /// The rung knob position `position` (0-127) asks for.
    #[must_use]
    pub fn rung_at(self, position: u8) -> i32 {
        let p = i32::from(position.min(127));
        match self {
            Self::Volume => volume_rung(position_db(position).map(|db| db as f32)),
            Self::Pan => (p as f32 * (2 * PAN_SIDE) as f32 / 127.0).round() as i32 - PAN_SIDE,
            Self::Send => match p {
                0 => SEND_SILENT,
                p => {
                    let floor = TrackState::SEND_FLOOR_DB as i32;
                    let top = TrackState::MAX_SEND_DB as i32;
                    floor + ((p - 1) as f32 * (top - floor) as f32 / 126.0).round() as i32
                }
            },
            Self::Knob => p,
            Self::Choices(count) => (p as usize * count.max(1) / 128) as i32,
        }
    }
}

/// The rung a fader at `db` stands on (`None` is silence).
#[must_use]
pub fn volume_rung(db: Option<f32>) -> i32 {
    db.map_or(FLOOR_DB - 1, |d| d.round() as i32)
}

/// The rung a pan position stands on.
#[must_use]
pub fn pan_rung(pan: f32) -> i32 {
    (pan / TrackState::PAN_STEP).round() as i32
}

/// The rung a send at `db` stands on (`None` is closed).
#[must_use]
pub fn send_rung(db: Option<f32>) -> i32 {
    db.map_or(SEND_SILENT, |d| (d.round() as i32).max(SEND_SILENT))
}

/// The rung an instrument control's value (0-1) stands on.
#[must_use]
pub fn knob_rung(value: f32) -> i32 {
    (value.clamp(0.0, 1.0) * 127.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every(ladder: Ladder) -> Vec<i32> {
        (0..=127).map(|p| ladder.rung_at(p)).collect()
    }

    #[test]
    fn every_ladder_climbs_and_never_runs_backwards() {
        for ladder in [Ladder::Volume, Ladder::Pan, Ladder::Send, Ladder::Knob, Ladder::Choices(3), Ladder::Choices(500)] {
            let rungs = every(ladder);
            assert!(rungs.windows(2).all(|w| w[1] >= w[0]), "{ladder:?} runs backwards");
        }
    }

    #[test]
    fn pan_spans_hard_left_to_hard_right_with_the_centre_reachable() {
        let rungs = every(Ladder::Pan);
        assert_eq!(rungs[0], -PAN_SIDE);
        assert_eq!(rungs[127], PAN_SIDE);
        assert!(rungs.contains(&0), "the centre cannot be reached");
        assert_eq!(pan_rung(0.0), 0);
        assert_eq!(pan_rung(-1.0), -20);
    }

    #[test]
    fn a_send_is_closed_at_the_bottom_and_unity_at_the_top() {
        assert_eq!(Ladder::Send.rung_at(0), SEND_SILENT);
        assert_eq!(Ladder::Send.rung_at(1), TrackState::SEND_FLOOR_DB as i32);
        assert_eq!(Ladder::Send.rung_at(127), 0);
        assert_eq!(send_rung(None), SEND_SILENT);
        assert_eq!(send_rung(Some(-12.4)), -12);
    }

    #[test]
    fn the_volume_ladder_is_the_decks_fader() {
        assert_eq!(Ladder::Volume.rung_at(0), FLOOR_DB - 1, "the bottom is silence");
        assert_eq!(volume_rung(None), FLOOR_DB - 1);
        assert_eq!(Ladder::Volume.rung_at(127), crate::surface::fader::TOP_DB);
    }

    #[test]
    fn choices_share_the_travel_evenly() {
        let rungs = every(Ladder::Choices(4));
        for choice in 0..4 {
            assert_eq!(rungs.iter().filter(|&&r| r == choice).count(), 32, "choice {choice}");
        }
        assert_eq!(Ladder::Choices(1).rung_at(127), 0);
    }

    #[test]
    fn a_knob_is_its_position() {
        assert_eq!(Ladder::Knob.rung_at(90), 90);
        assert_eq!(knob_rung(1.0), 127);
        assert_eq!(knob_rung(0.5), 64);
    }
}
