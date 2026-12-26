//! Built-in DSP: oscillators, filters, effects.
//!
//! Every DSP component implements the `Plugin` trait from phosphor-plugin.
//! These are the same plugins users can build — no special treatment.

pub mod drum_rack;
pub mod dx7;
pub mod filter;
pub mod fx;
pub mod juno;
pub mod jupiter;
pub mod level;
pub mod memo;
pub mod meter;
mod midi;
mod noise;
pub mod note_voices;
pub mod odyssey;
pub mod oscillator;
pub mod phatty;
pub mod prophet6;
pub mod rhodes;
pub mod sampler;
pub mod stretch;
pub mod synth;
pub mod teo5;
mod word;
