//! The time processor measured: each file one concern, each test one of the
//! plan's numbered measurements.

use std::f64::consts::{PI, TAU};

mod compander;
mod cpu;
mod modulation;
mod response;
mod sounds;
mod stereo;

/// The doubled rate a 48 kHz session runs the lines at.
const FS: f64 = 96_000.0;

fn ms(delay_ms: f64) -> f64 {
    delay_ms * FS / 1000.0
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1.0e-300).log10()
}

fn sine(hz: f64, amplitude: f64) -> impl Fn(usize) -> f64 {
    move |i| amplitude * (TAU * hz * i as f64 / FS).sin()
}

/// What the hold does to `hz` on a clock of `clock` ticks a second: the
/// sin(x)/x of a value held for one tick.
fn hold_db(hz: f64, clock: f64) -> f64 {
    let x = PI * hz / clock;
    if x == 0.0 { 0.0 } else { db((x.sin() / x).abs()) }
}

/// What the charge carry does to `hz`, a two-tap smear in the tick domain.
fn carry_db(hz: f64, clock: f64) -> f64 {
    let carry = crate::bucket::CARRY;
    let w = TAU * hz / clock;
    db(((1.0 - carry) + carry * w.cos()).hypot(carry * w.sin()))
}
