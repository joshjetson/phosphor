//! Built-in DSP: oscillators, filters, effects.
//!
//! Every DSP component implements the `Plugin` trait from phosphor-plugin.
//! These are the same plugins users can build — no special treatment.

mod bbd_chorus;
mod blep;
mod blit;
mod bucket;
mod clock_kernel;
pub mod cs80;
mod dc_block;
mod delay_line;
pub mod drum_rack;
pub mod dx7;
pub mod filter;
mod frame_delay;
pub mod fx;
mod glide;
mod held_bypass;
pub mod juno;
pub mod jupiter;
mod knob;
mod ladder;
pub mod level;
pub mod memo;
pub mod meter;
mod midi;
mod min_deque;
mod noise;
mod note_voices;
pub mod odyssey;
pub mod onset;
pub mod organ;
pub mod osc_picture;
pub mod oscillator;
mod oversample;
pub mod phatty;
mod pitch;
pub mod prophet6;
pub mod reading;
pub mod resample;
pub mod retune;
#[cfg(test)]
mod rest_check;
pub mod rhodes;
mod sample_clock;
pub mod sampler;
mod slop;
pub mod spectrum;
pub mod stretch;
// The synthetic singer: this crate's tests, and the app's tests of the
// take editor, sing with it.
#[doc(hidden)]
pub mod sung;
mod switch;
pub mod synth;
pub mod teo5;
#[cfg(test)]
mod testkit;
mod turns;
pub mod wavetable;
mod word;
