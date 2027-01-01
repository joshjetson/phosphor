//! MIDI I/O, controller detection, and message routing.
//!
//! Uses midir for cross-platform MIDI port access and wmidi for
//! zero-allocation message parsing in the audio thread.

pub mod book;
pub mod clock;
pub mod clock_in;
pub mod echo;
pub mod message;
pub mod note;
pub mod out;
pub mod ports;
pub mod ring;

pub use message::{MidiMessage, MidiMessageType};
pub use ring::MidiRingBuffer;
