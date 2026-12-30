//! Built-in Juno-106 library banks, after factory groups A and B (A11..B88),
//! each named for what it holds: bass, lead, pad, strings, brass, keys,
//! organ, pluck, bells, synth, arp/seq and perc/fx.
//!
//! They are data, not code: `library.bin`, beside this file. Its layout,
//! little-endian:
//!
//! - one byte, the number of library banks;
//! - each bank's name (eight bytes of ASCII, NUL padded) and its size (u16);
//! - every patch, bank by bank, in [`RECORD`] bytes: its name (32 bytes),
//!   its label (12 bytes), both ASCII and NUL padded, then the 18-byte
//!   Juno-106 patch payload (16 sliders 0..127 and two switch bytes).
//!
//! The banks and the names are read when the crate is compiled; a panel is
//! decoded when it is loaded with nothing allocated, so the patch knob can
//! load one on the audio thread.

use crate::switch::knob_for;

use super::panel::{
    PARAM_COUNT, P_CHORUS, P_ENV_POLARITY, P_HPF, P_PATCH, P_PULSE, P_PWM_MODE, P_RANGE, P_SAW,
    P_VCA_MODE,
};
use super::patch::{
    chorus_of, range_of, PATCH_BYTES, SLIDERS, SW1_PULSE, SW1_SAW, SW2_ENV_INVERT, SW2_HPF_SHIFT,
    SW2_PWM_MANUAL, SW2_VCA_GATE,
};

const DATA: &[u8] = include_bytes!("library.bin");

/// How many library banks there are.
pub(super) const BANKS: usize = DATA[0] as usize;

/// Bytes a bank's entry takes in the table of banks.
const BANK_ENTRY: usize = 10;
const BANK_NAME_BYTES: usize = 8;
const NAME_BYTES: usize = 32;
const LABEL_BYTES: usize = 12;
/// Bytes a patch takes.
const RECORD: usize = NAME_BYTES + LABEL_BYTES + PATCH_BYTES;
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
    let mut panel = [0.0f32; PARAM_COUNT];
    panel[P_PATCH] = knob;
    for (slider, &param) in SLIDERS.iter().enumerate() {
        panel[param] = f32::from(DATA[at + slider]) / 127.0;
    }
    let (sw1, sw2) = (DATA[at + 16], DATA[at + 17]);
    panel[P_RANGE] = knob_for(range_of(sw1), 3);
    panel[P_PULSE] = knob_for(usize::from(sw1 & SW1_PULSE != 0), 2);
    panel[P_SAW] = knob_for(usize::from(sw1 & SW1_SAW != 0), 2);
    panel[P_CHORUS] = knob_for(chorus_of(sw1), 4);
    panel[P_PWM_MODE] = knob_for(usize::from(sw2 & SW2_PWM_MANUAL != 0), 2);
    panel[P_ENV_POLARITY] = knob_for(usize::from(sw2 & SW2_ENV_INVERT != 0), 2);
    panel[P_VCA_MODE] = knob_for(usize::from(sw2 & SW2_VCA_GATE != 0), 2);
    panel[P_HPF] = knob_for(3 - usize::from((sw2 >> SW2_HPF_SHIFT) & 3), 4);
    panel
}
