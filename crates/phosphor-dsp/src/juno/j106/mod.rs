//! Roland Juno-106: six voices on the Juno's DCO, IR3109 ladder and BBD
//! chorus, every control voltage computed by one CPU on a 238 Hz tick.
//!
//! The factory bank is the instrument's own 128 patches in their own bytes
//! ([`patch`]), and the panel is laid out as the hardware's ([`panel`]).

mod curves;
mod env_digital;
mod firmware;
mod panel;
mod patch;

#[cfg(test)]
mod tests;

pub use panel::*;
pub use patch::{patch_hint, BANK_COUNT, PATCHES_PER_BANK, PATCH_COUNT, PATCH_LABELS, PATCH_NAMES, PATCH_NUMBERS};
