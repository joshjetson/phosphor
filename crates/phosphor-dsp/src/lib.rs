//! Built-in DSP: oscillators, filters, effects.
//!
//! Every DSP component implements the `Plugin` trait from phosphor-plugin.
//! These are the same plugins users can build — no special treatment.

mod delay_line;
pub mod drum_rack;
pub mod dx7;
pub mod filter;
pub mod fx;
mod glide;
pub mod juno;
pub mod jupiter;
pub mod level;
pub mod memo;
pub mod meter;
mod midi;
mod noise;
pub mod note_voices;
pub mod odyssey;
pub mod organ;
pub mod oscillator;
mod oversample;
pub mod phatty;
pub mod prophet6;
pub mod rhodes;
pub mod sampler;
pub mod stretch;
mod switch;
pub mod synth;
pub mod teo5;
#[cfg(test)]
mod testkit;
mod word;
