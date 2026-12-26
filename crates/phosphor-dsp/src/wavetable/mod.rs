//! Phosphor's wavetable synth.
//!
//! An instrument of our own in the class of the modern wavetable synths:
//! oscillators that sweep through tables of single-cycle frames, kept free
//! of aliasing across the keyboard by a band-limited pyramid of every frame
//! ([`table`]).

pub mod table;
