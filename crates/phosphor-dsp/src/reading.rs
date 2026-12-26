//! What a knob reads, in its own units: the one vocabulary the instruments
//! that read their controls this way answer in, so the panel turns every
//! one of them into words the same way.
//!
//! Moved here out of the organ, which was first to read its controls in
//! units rather than as a percentage of travel; the wavetable synth reads
//! in the same words and adds the units it needs.

/// A continuous control's value in its own units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// A drawbar's position, 0-8, part way where it is part way.
    Drawbar(f64),
    Decibels(f64),
    Cents(f64),
    Degrees(f64),
    /// A multiple: the Leslie's ramp times.
    Times(f64),
    /// A MIDI note: a split point.
    Note(u8),
    /// At the bottom of its travel, switched out.
    Off,
    Seconds(f64),
    Hertz(f64),
    /// A share of something, −1 to 1 where it swings either way: a
    /// modulation's depth, a curve's bend.
    Signed(f64),
    /// Where something sits, −1 hard left to 1 hard right.
    Pan(f64),
    /// A place in a wavetable: frame `at` of `of`, counted from one.
    Frame { at: usize, of: usize },
    /// A share of a whole, 0 to 1: how much of the cycle a pulse fills.
    Share(f64),
    /// A count of steps: what a cycle is cut into.
    Steps(usize),
    /// Between two vowels, `toward` (0 to 1) of the way from the first.
    Vowel { from: char, to: char, toward: f64 },
}
