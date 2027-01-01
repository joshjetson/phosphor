//! MIDI clock in: following a drum machine, a sequencer or another DAW.
//!
//! The master sends 24 ticks a beat, Start, Stop, Continue and the song
//! position. Three things are read from them, each in its own place:
//!
//! * **When the beats are** ([`tick_clock`]). Ticks arrive with a
//!   millisecond or two of jitter — USB delivers MIDI in frames, drivers
//!   and schedulers add their own — so each arrival is a noisy reading of a
//!   steady pulse. A fresh clock is read by the best straight line through
//!   its first two beats; then a delay-locked loop follows the pulse, as
//!   the MIDI out's own [`crate::out::dll`] follows the sound card: it
//!   predicts each tick from the last and the spacing, and moves both a
//!   little towards each reading. So the tempo settles within a beat or
//!   two and then holds steady, and a real change of tempo — every reading
//!   late, or every one early — opens the loop up to catch it.
//! * **Where the master is** ([`follow`]): Start puts it at the top, a song
//!   position moves it, each tick moves it on a 24th of a beat, Stop holds
//!   it. What the engine should do about each — stop, locate, roll — comes
//!   out as an [`follow::Order`].
//! * **Whether it is still there**: no tick for a sixteenth's worth of them,
//!   or a quarter of a second, and the clock is lost. The song is not
//!   stopped for it — a cable knocked on stage is not a Stop — and when the
//!   ticks come back, the ones the gap swallowed are counted in.
//!
//! Nothing here reads a clock or touches a port: every time is handed in,
//! on [`crate::clock::now_micros`]'s clock, as the input callback stamped
//! it. So ten minutes of jittery clock are tested in a moment, and the
//! engine runs the same code on the audio thread — fixed-size state, no
//! allocation, a handful of arithmetic a tick.

mod fit;
pub mod follow;
pub mod tick_clock;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rough;

/// Song ticks (960 a beat) a clock tick moves the song on: 24 a beat.
pub const SONG_TICKS_PER_CLOCK: i64 = 40;

/// Song ticks in a MIDI beat — a sixteenth — the unit of the song position.
pub const SONG_TICKS_PER_SIXTEENTH: i64 = 240;

/// A clock message, as the follower reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Tick,
    Start,
    Continue,
    Stop,
    /// The song position, in sixteenths from the top.
    Position(u16),
}

/// Whether a status byte is one of the clock's: what the input callback
/// sends to the follower rather than to the instruments.
#[must_use]
pub const fn is_clock(status: u8) -> bool {
    matches!(status, 0xF2 | 0xF8 | 0xFA | 0xFB | 0xFC)
}

impl Heard {
    /// The clock message in `bytes`, if it is one. A song position needs
    /// both its data bytes.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match *bytes.first()? {
            0xF8 => Some(Self::Tick),
            0xFA => Some(Self::Start),
            0xFB => Some(Self::Continue),
            0xFC => Some(Self::Stop),
            0xF2 if bytes.len() >= 3 => {
                Some(Self::Position(u16::from(bytes[1] & 0x7F) | (u16::from(bytes[2] & 0x7F) << 7)))
            }
            _ => None,
        }
    }
}
