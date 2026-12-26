//! Which wheel each contact under each key closes onto.
//!
//! A manual key closes nine contacts, one on each busbar; busbar `b` of key
//! `k` carries wheel `k + BUS_SEMITONES[b]`. Where that runs off the
//! generator the wiring folds back an octave: the 16' of the bottom octave
//! repeats wheels 13-24 (wheels 1-12 are the pedals'), and the top
//! harmonics fall back into wheels 80-91. The furthest any contact folds is
//! two octaves: the 1' of the top six keys (the G's onto wheel 80, the top
//! C's onto 85) and the top C's 1⅓' (onto 80) (V: the service
//! manual's rule, which reproduces Electric Druid's table of each busbar's
//! wheel ranges).
//!
//! Built at compile time: a key press reads its row and nothing else.

use super::super::curves::{BUS_SEMITONES, PEDAL_16, PEDAL_8, PEDAL_CONTACTS};
use super::super::tonewheel::gears::{MANUAL_FIRST, WHEELS};

/// Keys on a manual, C to C, and pedals on the pedalboard, C to C.
pub(crate) const MANUAL_KEYS: usize = 61;
pub(crate) const PEDAL_KEYS: usize = 25;

/// Busbars under a manual: one per drawbar.
pub(crate) const BUSSES: usize = BUS_SEMITONES.len();

/// The wheel busbar `bus` of manual key `key` (1-61) is wired to.
const fn manual_wheel(key: usize, bus: usize) -> usize {
    let mut wheel = key + BUS_SEMITONES[bus];
    if wheel < MANUAL_FIRST {
        wheel += 12;
    }
    while wheel > WHEELS {
        wheel -= 12;
    }
    wheel
}

/// Every manual key's nine wheels, by key number 1-61 (row 0 is no key and
/// closes onto the silent slot).
pub(crate) const MANUAL: [[u8; BUSSES]; MANUAL_KEYS + 1] = {
    let mut table = [[0; BUSSES]; MANUAL_KEYS + 1];
    let mut key = 1;
    while key <= MANUAL_KEYS {
        let mut bus = 0;
        while bus < BUSSES {
            table[key][bus] = manual_wheel(key, bus) as u8;
            bus += 1;
        }
        key += 1;
    }
    table
};

/// Every pedal's contacts, by pedal number 1-25: the 16' bar's, then the
/// 8' bar's (see `curves::PEDAL_16`). Pedal 1's fundamental is wheel 1.
pub(crate) const PEDAL: [[u8; PEDAL_CONTACTS]; PEDAL_KEYS + 1] = {
    let mut table = [[0; PEDAL_CONTACTS]; PEDAL_KEYS + 1];
    let mut pedal = 1;
    while pedal <= PEDAL_KEYS {
        let mut i = 0;
        while i < PEDAL_16.len() {
            table[pedal][i] = (pedal + PEDAL_16[i].0) as u8;
            i += 1;
        }
        let mut j = 0;
        while j < PEDAL_8.len() {
            table[pedal][PEDAL_16.len() + j] = (pedal + PEDAL_8[j].0) as u8;
            j += 1;
        }
        pedal += 1;
    }
    table
};
