//! The tables themselves: building a band-limited pyramid from frames
//! ([`build`]), reading it at a pitch and a position ([`read`]), and the
//! factory's own tables ([`factory`]). The pyramid type is
//! [`phosphor_plugin::wavetable::Wavetable`], shared with the app.

pub mod build;
pub mod factory;
pub mod read;

#[cfg(test)]
mod tests;
