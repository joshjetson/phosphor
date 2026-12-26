//! The tables the oscillators play, and the fade when one is swapped.
//!
//! A table changed under a sounding note would be a click: the wave jumps
//! from one shape to another between two samples. So the table it replaces
//! is kept, and every sounding voice slides from it to the new one across
//! [`SWAP_TICKS`] control ticks. The old table stays here until the next
//! swap hands it back, which is how it goes home to be freed on the
//! interface thread instead of the audio one.

use std::sync::Arc;

use phosphor_plugin::wavetable::Wavetable;

use super::panel::{osc, osc_param, OSCS};
use super::table::factory;
use crate::switch::selector;

/// The factory table oscillator `o`'s selector names on `params`.
#[must_use]
pub fn factory_table(params: &[f32], o: usize) -> usize {
    selector(params.get(osc_param(o, osc::TABLE)).copied().unwrap_or(0.0), factory::COUNT)
}

/// Every oscillator's factory table, as `params` names them, built here if
/// no one has asked for it yet — so never on the audio thread.
#[must_use]
pub fn factory_tables(params: &[f32]) -> [Arc<Wavetable>; OSCS] {
    std::array::from_fn(|o| factory::table(factory_table(params, o)))
}

/// Control ticks a table swapped under a sounding note fades across: as
/// long as any other switch takes.
pub(super) const SWAP_TICKS: usize = super::tick::FADE_TICKS;

pub(super) struct Tables {
    current: [Arc<Wavetable>; OSCS],
    /// The table each oscillator played before its last swap, kept for the
    /// fade and until the next swap hands it back to be freed.
    previous: [Option<Arc<Wavetable>>; OSCS],
    ticks_left: [usize; OSCS],
    /// The old table's share at the end of the current tick, while it fades.
    fade: [Option<f32>; OSCS],
}

impl Tables {
    pub(super) fn new(current: [Arc<Wavetable>; OSCS]) -> Self {
        Self { current, previous: std::array::from_fn(|_| None), ticks_left: [0; OSCS], fade: [None; OSCS] }
    }

    /// The table oscillator `o` plays.
    pub(super) fn current(&self, o: usize) -> &Wavetable {
        &self.current[o]
    }

    /// The table oscillator `o` is fading out of, and its share of the sound
    /// at the end of this tick — `None` once the fade is over.
    pub(super) fn before(&self, o: usize) -> Option<(&Wavetable, f32)> {
        self.fade[o].zip(self.previous[o].as_deref()).map(|(share, table)| (table, share))
    }

    /// One control tick on: each fade a step nearer its end.
    pub(super) fn step(&mut self) {
        for (left, fade) in self.ticks_left.iter_mut().zip(&mut self.fade) {
            *fade = (*left > 0).then(|| {
                *left -= 1;
                *left as f32 / SWAP_TICKS as f32
            });
        }
    }

    /// Put `table` on oscillator `osc` and start the fade from the one it
    /// replaces. What comes back is the table the swap before this one
    /// replaced (no sounding voice reads it any more), or `table` itself
    /// for an oscillator there is not.
    ///
    /// A swap during a fade starts the new fade from the table that was
    /// fading in, so a knob turned quickly moves on from where it is heard.
    pub(super) fn swap(&mut self, osc: usize, table: Arc<Wavetable>) -> Option<Arc<Wavetable>> {
        if osc >= OSCS {
            return Some(table);
        }
        let before = std::mem::replace(&mut self.current[osc], table);
        self.ticks_left[osc] = SWAP_TICKS;
        self.previous[osc].replace(before)
    }

    /// No fade under way: the instrument is starting again.
    pub(super) fn settle(&mut self) {
        self.ticks_left = [0; OSCS];
        self.fade = [None; OSCS];
    }
}
