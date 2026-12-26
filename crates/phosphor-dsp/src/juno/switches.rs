//! The words both Junos' panels print on the switches they share. How a
//! switch is stored and stepped is the crate's (`crate::switch`).

pub(super) const OFF_ON: [&str; 2] = ["off", "on"];
pub(super) const RANGE: [&str; 3] = ["16'", "8'", "4'"];
pub(super) const ENV_POLARITY: [&str; 2] = ["norm", "inv"];
pub(super) const VCA: [&str; 2] = ["ENV", "GATE"];
pub(super) const CHORUS: [&str; 4] = ["off", "I", "II", "I+II"];
