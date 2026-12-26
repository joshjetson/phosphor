//! What the organ's face draws, as pure functions of the panel: the five
//! drawbar sets, where each bar is, which set each manual is playing, and
//! the bar the percussion has taken. The face never asks the engine.

use super::panel::*;
use super::percussion::SENSOR_BUS;
use super::registration;

/// The footages over a manual's bars, 16' to 1', and the pedals'.
pub const FOOTAGES: [&str; DRAWBARS] = ["16'", "5\u{2153}'", "8'", "4'", "2\u{2154}'", "2'", "1\u{2157}'", "1\u{2153}'", "1'"];
const PEDAL_FOOTAGES: [&str; 2] = ["16'", "8'"];

/// A set of drawbars on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    UpperA,
    UpperB,
    LowerA,
    LowerB,
    Pedal,
}

impl Set {
    /// In the order the face shows them: each manual's two sets as they sit
    /// on the console, the A# set left of the B, the upper manual first, and
    /// the pedals last, as organ clones list their parts (the console
    /// has the pedals' two bars between the manuals', within reach of both
    /// hands, which is about reach rather than reading).
    pub const ALL: [Self; 5] = [Self::UpperA, Self::UpperB, Self::LowerA, Self::LowerB, Self::Pedal];

    /// Its first control on the panel.
    #[must_use]
    pub const fn first(self) -> usize {
        match self {
            Self::UpperB => P_UPPER_B,
            Self::UpperA => P_UPPER_A,
            Self::LowerB => P_LOWER_B,
            Self::LowerA => P_LOWER_A,
            Self::Pedal => P_PEDAL_16,
        }
    }

    /// How many bars it has.
    #[must_use]
    pub const fn bars(self) -> usize {
        match self {
            Self::Pedal => 2,
            _ => DRAWBARS,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::UpperB => "UPPER B",
            Self::UpperA => "UPPER A#",
            Self::LowerB => "LOWER B",
            Self::LowerA => "LOWER A#",
            Self::Pedal => "PEDAL",
        }
    }

    /// The footage over each bar.
    #[must_use]
    pub fn footages(self) -> &'static [&'static str] {
        match self {
            Self::Pedal => &PEDAL_FOOTAGES,
            _ => &FOOTAGES,
        }
    }

    /// The set control `index` is a bar of.
    #[must_use]
    pub fn of(index: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|set| (set.first()..set.first() + set.bars()).contains(&index))
    }

    /// Whether its manual is playing it: the adjust key a manual's set
    /// switch has chosen. The pedals have one set and always play it.
    #[must_use]
    pub fn in_use(self, params: &[f32]) -> bool {
        let on_b = |switch: usize| is_on(params.get(switch).copied().unwrap_or(1.0));
        match self {
            Self::UpperB => on_b(P_UPPER_SET),
            Self::UpperA => !on_b(P_UPPER_SET),
            Self::LowerB => on_b(P_LOWER_SET),
            Self::LowerA => !on_b(P_LOWER_SET),
            Self::Pedal => true,
        }
    }

    /// Each bar's position, 0-8, part way where it is part way.
    #[must_use]
    pub fn positions(self, params: &[f32]) -> Vec<f64> {
        (self.first()..self.first() + self.bars()).map(|i| drawbar_position(params.get(i).copied().unwrap_or(0.0))).collect()
    }

    /// The set as organists write it: `88 8000 000`.
    #[must_use]
    pub fn registration(self, params: &[f32]) -> String {
        registration::text(&self.positions(params))
    }

    /// The bar the percussion has taken from this set, if any: with the
    /// percussion on, the upper B set's 1' is its key sensor and silent.
    #[must_use]
    pub fn silenced(self, params: &[f32]) -> Option<usize> {
        (self == Self::UpperB && percussion_on(params)).then_some(SENSOR_BUS)
    }
}
