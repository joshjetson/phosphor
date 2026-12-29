//! The library banks, after banks A and B, each named for what it holds:
//! more patches from panel charts, then patches grouped by sound — brass,
//! strings, pads, leads, basses, keys, plucks, percussion, sequences and
//! effects.
//!
//! They are data, not code: `library.bin`, beside this file. Its layout,
//! little-endian:
//!
//! - one byte, the number of banks;
//! - each bank's name (eight bytes of ASCII, NUL padded) and its size (u16);
//! - every patch, bank by bank, in [`RECORD`] bytes: its name (32 bytes),
//!   its label (12 bytes), both ASCII and NUL padded, then the 88 controls
//!   in panel order as u16 — a lever in ten-thousandths of its travel, a
//!   switch as its position.
//!
//! The banks and the names are read when the crate is compiled; a panel is
//! decoded when it is loaded, 88 numbers read and scaled with nothing
//! allocated, so the patch knob can load one on the audio thread.

use crate::switch::knob_for;

use super::super::panel::{discrete_steps, PARAM_COUNT, P_PATCH};

const DATA: &[u8] = include_bytes!("library.bin");

/// How many library banks there are.
pub(super) const BANKS: usize = DATA[0] as usize;

/// Bytes a bank's entry takes in the table of banks.
const BANK_ENTRY: usize = 10;
const NAME_BYTES: usize = 32;
const LABEL_BYTES: usize = 12;
const BANK_NAME_BYTES: usize = 8;
/// Bytes a patch takes.
const RECORD: usize = NAME_BYTES + LABEL_BYTES + 2 * PARAM_COUNT;
const FIRST_RECORD: usize = 1 + BANKS * BANK_ENTRY;

const fn u16_at(at: usize) -> u16 {
    DATA[at] as u16 | (DATA[at + 1] as u16) << 8
}

/// Each library bank's size, in order.
pub(super) const SIZES: [usize; BANKS] = {
    let mut sizes = [0; BANKS];
    let mut b = 0;
    while b < BANKS {
        sizes[b] = u16_at(1 + b * BANK_ENTRY + BANK_NAME_BYTES) as usize;
        b += 1;
    }
    sizes
};

/// How many library patches there are.
pub(super) const COUNT: usize = {
    let mut total = 0;
    let mut b = 0;
    while b < BANKS {
        total += SIZES[b];
        b += 1;
    }
    total
};

// The file holds exactly the patches its table of banks counts.
const _: () = assert!(DATA.len() == FIRST_RECORD + COUNT * RECORD);

/// The ASCII text of `len` bytes at `at`, up to its first NUL.
const fn text(at: usize, len: usize) -> &'static str {
    let mut used = 0;
    while used < len && DATA[at + used] != 0 {
        used += 1;
    }
    let (_, rest) = DATA.split_at(at);
    let (bytes, _) = rest.split_at(used);
    match core::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => panic!("a library name is not text"),
    }
}

/// Each library bank's name, in order.
pub(super) const BANK_NAMES: [&str; BANKS] = {
    let mut names = [""; BANKS];
    let mut b = 0;
    while b < BANKS {
        names[b] = text(1 + b * BANK_ENTRY, BANK_NAME_BYTES);
        b += 1;
    }
    names
};

const fn record(index: usize) -> usize {
    FIRST_RECORD + index * RECORD
}

/// Library patch `index`'s full name.
pub(super) const fn name(index: usize) -> &'static str {
    text(record(index), NAME_BYTES)
}

/// Library patch `index`'s label on the patch knob: its place in its bank
/// and a short name, in twelve columns.
pub(super) const fn label(index: usize) -> &'static str {
    text(record(index) + NAME_BYTES, LABEL_BYTES)
}

/// Library patch `index` as a whole panel, its patch knob on `knob`.
pub(super) fn panel(index: usize, knob: f32) -> [f32; PARAM_COUNT] {
    let at = record(index) + NAME_BYTES + LABEL_BYTES;
    let mut panel = [0.0; PARAM_COUNT];
    for (control, value) in panel.iter_mut().enumerate() {
        let stored = u16_at(at + 2 * control);
        *value = match discrete_steps(control) {
            Some(steps) => knob_for(usize::from(stored).min(steps - 1), steps),
            None => f32::from(stored) / 10_000.0,
        };
    }
    panel[P_PATCH] = knob;
    panel
}
