//! The Hammond B-3 organ and its Leslie speaker.
//!
//! Built the way the instrument is: a generator of 91 wheels turning all
//! the time, phase-locked through their gears; keys that close nine
//! contacts each onto nine busbars; drawbars that tap those busbars on a
//! transformer; then the percussion, the scanner vibrato, the preamp and
//! the rotating speaker.
//!
//! # Sources
//!
//! - Hammond Organ Service Manual, models A to B-3, C-3, RT-3, A-100 (the
//!   generator, the contacts, the drawbar taps, the percussion and vibrato
//!   circuits).
//! - The tonewheel gear table, goodeveca.net/RotorOrgan/ToneWheelSpec.html,
//!   and HammondWiki's pages on the generator, drawbars, key click,
//!   percussion and the scanner.
//! - Leslie 122 user and service manuals (crossover, rotors, motors).
//! - Smith, Serafin, Abel and Berners, "Doppler Simulation and the
//!   Leslie", DAFx-02 (the rotating horn as a moving read point).
//! - setBfree's published defaults where no measurement was found; every
//!   such number says so where it is used. Facts only: no code or table of
//!   setBfree's is in this one.

#![cfg_attr(not(test), allow(dead_code))]

mod tonewheel;

#[cfg(test)]
mod tests;
