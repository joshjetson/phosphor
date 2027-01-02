//! Mixer effects.
//!
//! These are the processors that sit in a track, bus or master insert chain,
//! as distinct from the instruments in the crate root. They share three
//! properties that the instruments do not need:
//!
//! * **Zero latency, with six exceptions.** Nothing else here reports a
//!   delay, so the mixer never has to compensate for one. That rules out
//!   linear-phase filtering and lookahead, and both were given up
//!   deliberately. The pitch shifter is one exception: moving a pitch while
//!   keeping time cannot be done without looking ahead, so it declares its
//!   delay — a constant per mode, worked out from its settings alone — and
//!   the mixer holds every other path back to match. The limiter is
//!   another: a ceiling that holds cannot be kept without seeing the peak
//!   coming, so it declares one fixed delay at every setting. The gate is
//!   the third, and only when asked: its lookahead switch, off to start,
//!   opens it before a drum's front arrives, and the delay it declares is
//!   the switch's. The saturator and the vintage sampler are the last two:
//!   their oversampling and converter kernels hold the sound back a fixed
//!   fraction of a millisecond, which each declares, so a dry copy beside
//!   them lines up rather than combing. Tune is a sixth: its corrector
//!   reads the voice within half a period of a fixed delay, the range's
//!   longest period, which it declares.
//! * **Bit-exact bypass.** An effect that is bypassed, or whose wet/dry sits
//!   at zero, must return the input untouched — not "run with neutral
//!   settings", which is only neutral to within a rounding error. The dry
//!   path inside every effect therefore touches no filter and no gain stage.
//! * **No allocation, no locks, no logging in `process`.** Every buffer an
//!   effect needs is sized when it is constructed or when the sample rate
//!   changes.
//!
//! Each effect is a plain struct with inherent methods. The chain that runs
//! them lives in the mixer.

pub mod channel_eq;
pub mod compressor;
pub mod delay;
pub mod eq;
pub mod filter;
#[cfg(test)]
mod finite_tests;
pub mod gate;
pub mod limiter;
pub mod pitch;
pub mod reverb;
pub mod saturator;
mod song_phase;
mod sound_table;
pub mod tape;
pub mod time_processor;
pub mod tune;
pub mod utility;
pub mod vintage_sampler;
pub mod vocoder;
