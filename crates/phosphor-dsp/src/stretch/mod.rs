//! Time-stretch: a recording laid out along a [`Warp`] so that it lasts as
//! long as the song now wants it to.
//!
//! Three ways to do it, one per kind of sound:
//!
//! - [`beats`] cuts at the hits and moves them, playing each at its own
//!   speed — drum loops, anything percussive. Attacks are never touched.
//! - [`smooth`] stretches the spectrum — pads, chords, voices, anything
//!   held, where cutting would be heard.
//! - [`repitch`] reads faster or slower and lets the pitch move — the
//!   turntable. A sampler pad does this in its voice's rate with no render;
//!   [`repitch::render`] is for audio clips, which the mixer reads at their
//!   own speed.
//!
//! Every function here is offline and pure: the same recording, warp and
//! slice points give the same samples on any thread, every time, which is
//! what lets an export equal what played. None of them is ever called on
//! the audio thread — a render is made beside the song and handed to the
//! engine as a buffer like any other.

pub mod beats;
pub mod repitch;
pub mod smooth;
mod warp;

#[cfg(test)]
mod testkit;

pub use warp::Warp;
