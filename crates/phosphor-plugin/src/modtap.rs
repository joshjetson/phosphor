//! What an instrument's modulation is doing now, for the screen: each
//! knob's push on the newest sounding note, written by the audio thread and
//! read by the front end, which draws a modulated knob's live value from it.
//!
//! One atomic a control, stores and loads relaxed: a knob's dot is a picture
//! of a moment, a frame or two late is no harm, and nothing is waited on
//! either side. The front end makes the tap — the allocation is its — and
//! hands it over; the instrument only writes into what it was given. The
//! front end reads only the knobs the matrix routes, so a push left from a
//! routing since taken away is never drawn.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Debug)]
pub struct ModTap {
    pushes: Box<[AtomicU32]>,
    sounding: AtomicBool,
}

impl ModTap {
    /// A tap for an instrument of `controls` controls, nothing sounding.
    #[must_use]
    pub fn new(controls: usize) -> Self {
        Self { pushes: (0..controls).map(|_| AtomicU32::new(0)).collect(), sounding: AtomicBool::new(false) }
    }

    /// The audio thread's write: control `index` is pushed by `push` of its
    /// travel on the newest note. A control past the end is ignored.
    #[inline]
    pub fn publish(&self, index: usize, push: f32) {
        if let Some(slot) = self.pushes.get(index) {
            slot.store(push.to_bits(), Ordering::Relaxed);
        }
    }

    /// Whether a note is sounding for the pushes to be of.
    #[inline]
    pub fn set_sounding(&self, sounding: bool) {
        self.sounding.store(sounding, Ordering::Relaxed);
    }

    /// Control `index`'s push on the newest note, or `None` with no note
    /// sounding.
    #[must_use]
    pub fn push(&self, index: usize) -> Option<f32> {
        if !self.sounding.load(Ordering::Relaxed) {
            return None;
        }
        self.pushes.get(index).map(|slot| f32::from_bits(slot.load(Ordering::Relaxed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is published is what is read, while a note sounds; with none,
    /// nothing is read; a control past the end is no harm either way.
    #[test]
    fn a_push_published_is_read() {
        let tap = ModTap::new(4);
        tap.publish(2, -0.35);
        assert_eq!(tap.push(2), None, "read with nothing sounding");
        tap.set_sounding(true);
        assert_eq!(tap.push(2), Some(-0.35));
        assert_eq!(tap.push(0), Some(0.0));
        tap.publish(9, 1.0);
        assert_eq!(tap.push(9), None);
    }
}
