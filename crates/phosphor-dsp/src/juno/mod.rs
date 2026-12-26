//! The Roland Junos: the parts their voices share, and each instrument.
//!
//! The Juno-60 is [`j60`], re-exported here so `phosphor_dsp::juno::*` is
//! the Juno-60 for every caller, as it always has been. The Juno-106 is
//! [`j106`].
//!
//! The analog parts of a Juno voice live beside the instruments, one file
//! each, because both Junos are built from them: the DCO, the IR3109 ladder,
//! the high-pass, the BBD chorus and the noise source, the bender both read
//! a keyboard's wheels through, and the switch arithmetic both panels step
//! their switches with.

mod bender;
mod chorus;
mod dco;
mod hpf;
pub mod j106;
mod j60;
mod ladder;
mod noise;
mod ramp;
mod switches;

pub use j60::*;

const TWO_PI: f64 = std::f64::consts::TAU;

#[inline]
fn tanh_approx(x: f64) -> f64 {
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}
