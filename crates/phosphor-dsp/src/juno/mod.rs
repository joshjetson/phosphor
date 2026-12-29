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
mod noise;
mod ramp;
mod switches;

pub use j60::*;
pub(crate) use j60::JUNO_60_CHORUS;

const TWO_PI: f64 = std::f64::consts::TAU;

/// The corner of the capacitor both Junos' summed voices leave through.
///
/// The ladder bends the mix through a curve that is the same both ways up,
/// but a saw and a sub locked to its reset are not, so a hard-driven voice
/// comes out of the filter a little off centre, and the VCA shapes that
/// offset with the envelope. On the instruments the output stages are
/// capacitor coupled (E: per voice after the filter and again before the
/// HPF, as the clones measure the boards); one stage on the sum takes the
/// same offset out. At the house's 12 Hz, as the Prophet-6's and the
/// TEO-5's blockers sit: −0.2 dB at the 106's lowest shelf corner, 59 Hz.
const COUPLING_HZ: f64 = 12.0;
