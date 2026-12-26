//! The Roland Junos: the parts their voices share, and each instrument.
//!
//! The Juno-60 is [`j60`], re-exported here so `phosphor_dsp::juno::*` is
//! the Juno-60 for every caller, as it always has been. The Juno-106 is
//! [`j106`].
//!
//! The analog parts of a Juno voice live beside the instruments, one file
//! each, because both Junos are built from them: the DCO, the IR3109 ladder,
//! the high-pass and the noise source, the bender both read a keyboard's
//! wheels through, and the words both panels print on the switches they
//! share. The BBD chorus they both sweep is the crate's (`bbd_chorus.rs`),
//! shared with the CS-80.

mod bender;
mod dco;
mod hpf;
pub mod j106;
mod j60;
pub(crate) mod ladder;
mod noise;
mod ramp;
mod switches;

pub use j60::*;

const TWO_PI: f64 = std::f64::consts::TAU;
