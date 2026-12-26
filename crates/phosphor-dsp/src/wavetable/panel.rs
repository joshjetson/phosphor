//! The front panel: where every control is, what kind of control it is,
//! what it is called and where it starts.
//!
//! Laid out in blocks — an oscillator, a filter, an envelope, an LFO, a
//! slot of the matrix — each block's controls named by their offset from
//! its first, so a second oscillator or another envelope is the same block
//! again further along. Front-panel order is index order; the sections the
//! app groups them in (`OSC A`, `OSC A UNI`, …) are runs of these.

use crate::switch::knob_for;

use super::bank;
use super::matrix::SOURCE_COUNT;
use super::table::factory;

/// One oscillator's controls, as offsets from its first. The first page is
/// what a player reaches for first, the warp beside the position as on the
/// other wavetable synths; then the unison stack and where it sits; then
/// what is set once a patch: the tuning, the frames, the oversampling and
/// which filter it feeds.
pub mod osc {
    pub const ON: usize = 0;
    pub const TABLE: usize = 1;
    pub const POS: usize = 2;
    pub const WARP: usize = 3;
    pub const WARP_AMOUNT: usize = 4;
    pub const UNISON: usize = 5;
    pub const DETUNE: usize = 6;
    pub const LEVEL: usize = 7;
    pub const BLEND: usize = 8;
    pub const SPREAD: usize = 9;
    pub const WIDTH: usize = 10;
    pub const PAN: usize = 11;
    pub const PHASE: usize = 12;
    pub const PHASE_RAND: usize = 13;
    pub const OCT: usize = 14;
    pub const SEMI: usize = 15;
    pub const FINE: usize = 16;
    pub const FRAMES: usize = 17;
    pub const HQ: usize = 18;
    pub const ROUTE: usize = 19;
    pub const COUNT: usize = 20;
}

/// One filter's controls.
pub mod filt {
    pub const ON: usize = 0;
    pub const TYPE: usize = 1;
    pub const CUTOFF: usize = 2;
    pub const RES: usize = 3;
    pub const DRIVE: usize = 4;
    pub const KEY: usize = 5;
    pub const MIX: usize = 6;
    pub const PAN: usize = 7;
    pub const COUNT: usize = 8;
}

/// One envelope's controls.
pub mod env {
    pub const DELAY: usize = 0;
    pub const ATTACK: usize = 1;
    pub const HOLD: usize = 2;
    pub const DECAY: usize = 3;
    pub const SUSTAIN: usize = 4;
    pub const RELEASE: usize = 5;
    pub const ATTACK_CURVE: usize = 6;
    pub const FALL_CURVE: usize = 7;
    pub const COUNT: usize = 8;
}

/// One LFO's controls.
pub mod lfo {
    pub const SHAPE: usize = 0;
    pub const RATE: usize = 1;
    pub const SYNC: usize = 2;
    pub const DIVISION: usize = 3;
    pub const MODE: usize = 4;
    pub const PHASE: usize = 5;
    pub const RISE: usize = 6;
    pub const SMOOTH: usize = 7;
    pub const COUNT: usize = 8;
}

/// One slot of the matrix.
pub mod slot {
    pub const SOURCE: usize = 0;
    pub const DEST: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const VIA: usize = 3;
    pub const VIA_AMOUNT: usize = 4;
    pub const POLARITY: usize = 5;
    pub const ON: usize = 6;
    pub const COUNT: usize = 7;
}

pub const OSCS: usize = 2;
pub const FILTERS: usize = 2;
pub const ENVS: usize = 3;
pub const LFOS: usize = 4;
pub const MACROS: usize = 4;
pub const SLOTS: usize = 32;

// ── Where each block starts ──

pub const P_PATCH: usize = 0;
const OSC_FIRST: usize = 1;
pub const P_SUB_ON: usize = OSC_FIRST + OSCS * osc::COUNT;
pub const P_SUB_SHAPE: usize = P_SUB_ON + 1;
pub const P_SUB_OCT: usize = P_SUB_ON + 2;
pub const P_SUB_LEVEL: usize = P_SUB_ON + 3;
pub const P_SUB_PAN: usize = P_SUB_ON + 4;
pub const P_SUB_ROUTE: usize = P_SUB_ON + 5;
pub const P_NOISE_ON: usize = P_SUB_ON + 6;
pub const P_NOISE_TYPE: usize = P_NOISE_ON + 1;
pub const P_NOISE_COLOUR: usize = P_NOISE_ON + 2;
pub const P_NOISE_LEVEL: usize = P_NOISE_ON + 3;
pub const P_NOISE_PAN: usize = P_NOISE_ON + 4;
pub const P_NOISE_ROUTE: usize = P_NOISE_ON + 5;
const FILTER_FIRST: usize = P_NOISE_ON + 6;
/// How the two filters are joined, and their balance when side by side.
pub const P_FILTER_MODE: usize = FILTER_FIRST + FILTERS * filt::COUNT;
pub const P_FILTER_BALANCE: usize = P_FILTER_MODE + 1;
const ENV_FIRST: usize = P_FILTER_BALANCE + 1;
const LFO_FIRST: usize = ENV_FIRST + ENVS * env::COUNT;
/// The four macros: plain knobs a player turns, and sources the matrix
/// reads.
const MACRO_FIRST: usize = LFO_FIRST + LFOS * lfo::COUNT;
const SLOT_FIRST: usize = MACRO_FIRST + MACROS;
pub const P_POLY: usize = SLOT_FIRST + SLOTS * slot::COUNT;
pub const P_VOICE_MODE: usize = P_POLY + 1;
pub const P_GLIDE: usize = P_POLY + 2;
pub const P_GLIDE_MODE: usize = P_POLY + 3;
pub const P_BEND: usize = P_POLY + 4;
pub const P_VEL_AMP: usize = P_POLY + 5;
pub const P_VOLUME: usize = P_POLY + 6;
pub const PARAM_COUNT: usize = P_VOLUME + 1;

/// Control `field` of oscillator `osc` (0 is A).
#[must_use]
pub const fn osc_param(osc: usize, field: usize) -> usize {
    OSC_FIRST + osc * osc::COUNT + field
}

/// Control `field` of filter `filter` (0 is filter 1).
#[must_use]
pub const fn filter_param(filter: usize, field: usize) -> usize {
    FILTER_FIRST + filter * filt::COUNT + field
}

/// Control `field` of envelope `env` (0 is ENV 1, the amplifier's).
#[must_use]
pub const fn env_param(env: usize, field: usize) -> usize {
    ENV_FIRST + env * env::COUNT + field
}

/// Control `field` of LFO `lfo` (0 is LFO 1).
#[must_use]
pub const fn lfo_param(lfo: usize, field: usize) -> usize {
    LFO_FIRST + lfo * lfo::COUNT + field
}

/// Macro `m` (0 is macro 1).
#[must_use]
pub const fn macro_param(m: usize) -> usize {
    MACRO_FIRST + m
}

/// Control `field` of matrix slot `slot` (0 is MOD 1).
#[must_use]
pub const fn slot_param(slot: usize, field: usize) -> usize {
    SLOT_FIRST + slot * slot::COUNT + field
}

/// Which of `blocks` blocks of `size` controls, the first starting at
/// `first`, control `index` falls in, and which field of it.
const fn block_of(index: usize, first: usize, blocks: usize, size: usize) -> Option<(usize, usize)> {
    if index < first || index >= first + blocks * size {
        return None;
    }
    let at = index - first;
    Some((at / size, at % size))
}

/// Which oscillator and field control `index` is, if it is one.
#[must_use]
pub const fn osc_of(index: usize) -> Option<(usize, usize)> {
    block_of(index, OSC_FIRST, OSCS, osc::COUNT)
}

/// Which filter and field control `index` is, if it is one.
#[must_use]
pub const fn filter_of(index: usize) -> Option<(usize, usize)> {
    block_of(index, FILTER_FIRST, FILTERS, filt::COUNT)
}

/// Which envelope and field control `index` is, if it is one.
#[must_use]
pub const fn env_of(index: usize) -> Option<(usize, usize)> {
    block_of(index, ENV_FIRST, ENVS, env::COUNT)
}

/// Which LFO and field control `index` is, if it is one.
#[must_use]
pub const fn lfo_of(index: usize) -> Option<(usize, usize)> {
    block_of(index, LFO_FIRST, LFOS, lfo::COUNT)
}

/// Which matrix slot and field control `index` is, if it is one.
#[must_use]
pub const fn slot_of(index: usize) -> Option<(usize, usize)> {
    block_of(index, SLOT_FIRST, SLOTS, slot::COUNT)
}

// ── What kind each control is ──

/// The panel's selectors' sizes, by the control they size.
pub const UNISON_MAX: usize = super::unison::MAX_UNISON;
pub const OCTAVES: usize = 7;
pub const SEMITONES: usize = 25;
pub const SUB_SHAPES: usize = 4;
pub const SUB_OCTAVES: usize = 2;
pub const NOISE_TYPES: usize = 5;
pub const WARPS: usize = super::warp::Warp::ALL.len();
pub const HQ_MODES: usize = super::warp::Hq::ALL.len();
pub const ROUTES: usize = super::route::Route::ALL.len();
pub const FILTER_MODES: usize = super::route::Mode::ALL.len();
pub const FILTER_TYPES: usize = super::filter::Kind::ALL.len();
pub const MAX_POLY: usize = 16;
pub const VOICE_MODES: usize = 3;
pub const BEND_MAX: usize = 24;

/// How many positions control `index` has, or `None` for a knob. The
/// destinations count the panel itself, and "none".
#[must_use]
pub const fn steps(index: usize) -> Option<usize> {
    if let Some((_, field)) = slot_of(index) {
        return match field {
            slot::SOURCE | slot::VIA => Some(SOURCE_COUNT),
            slot::DEST => Some(PARAM_COUNT + 1),
            slot::POLARITY | slot::ON => Some(2),
            _ => None,
        };
    }
    if let Some((_, field)) = osc_of(index) {
        return match field {
            osc::ON | osc::FRAMES => Some(2),
            osc::TABLE => Some(factory::COUNT),
            osc::WARP => Some(WARPS),
            osc::UNISON => Some(UNISON_MAX),
            osc::OCT => Some(OCTAVES),
            osc::SEMI => Some(SEMITONES),
            osc::HQ => Some(HQ_MODES),
            osc::ROUTE => Some(ROUTES),
            _ => None,
        };
    }
    if let Some((_, field)) = filter_of(index) {
        return match field {
            filt::ON => Some(2),
            filt::TYPE => Some(FILTER_TYPES),
            _ => None,
        };
    }
    if let Some((_, field)) = lfo_of(index) {
        return match field {
            lfo::SHAPE => Some(super::lfo::Shape::ALL.len()),
            lfo::SYNC => Some(2),
            lfo::DIVISION => Some(super::lfo::DIVISIONS.len()),
            lfo::MODE => Some(super::lfo::Mode::ALL.len()),
            _ => None,
        };
    }
    match index {
        P_PATCH => Some(bank::PATCH_COUNT),
        P_SUB_ON | P_NOISE_ON | P_GLIDE_MODE => Some(2),
        P_SUB_SHAPE => Some(SUB_SHAPES),
        P_SUB_OCT => Some(SUB_OCTAVES),
        P_NOISE_TYPE => Some(NOISE_TYPES),
        P_SUB_ROUTE | P_NOISE_ROUTE => Some(ROUTES),
        P_FILTER_MODE => Some(FILTER_MODES),
        P_POLY => Some(MAX_POLY),
        P_VOICE_MODE => Some(VOICE_MODES),
        P_BEND => Some(BEND_MAX + 1),
        _ => None,
    }
}

/// Whether control `index` is a switch or a selector.
#[must_use]
pub const fn is_discrete(index: usize) -> bool {
    steps(index).is_some()
}

/// The knob positions control `index` steps in, when it is a knob with
/// notches: a table's position, a frame of 256 at a press.
#[must_use]
pub const fn notches(index: usize) -> Option<u16> {
    match osc_of(index) {
        Some((_, osc::POS)) => Some(phosphor_plugin::wavetable::MAX_FRAMES as u16),
        _ => None,
    }
}

/// The knob position one step up or down from `value` on control `index`;
/// a knob is left where it is. A slot's destination steps over the
/// switches, which it cannot name, from knob to knob.
#[must_use]
pub fn step_discrete(index: usize, value: f32, up: bool) -> f32 {
    let Some(count) = steps(index) else { return value };
    if !matches!(slot_of(index), Some((_, slot::DEST))) {
        return crate::switch::step(value, Some(count), up);
    }
    let mut at = crate::switch::selector(value, count);
    loop {
        let next = if up { at + 1 } else { at.wrapping_sub(1) };
        // Past either end the knob stays; "none" is position 0.
        if next >= count {
            return value;
        }
        at = next;
        if at == 0 || is_destination(at - 1) {
            return knob_for(at, count);
        }
    }
}

/// Whether control `index` can be modulated: every knob but the matrix's
/// own, and no switch or selector — a selector has no travel between its
/// positions to swing along, and a slot's amount moved by another slot is
/// a matrix the plan does not read. What a matrix slot's destination can
/// name.
#[must_use]
pub const fn is_destination(index: usize) -> bool {
    index < PARAM_COUNT && !is_discrete(index) && slot_of(index).is_none()
}

/// A selector's knob at position `index` of `count`, for the panel tables.
#[must_use]
pub const fn at(index: usize, count: usize) -> f32 {
    knob_for(index, count)
}

/// Whether a switch is on, read as every switch is.
#[must_use]
pub const fn on(value: f32) -> bool {
    crate::switch::selector(value, 2) == 1
}

/// The selector `index` of `params` at its position among `count` — the
/// first where a short panel has no such control.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    crate::switch::selector(params.get(index).copied().unwrap_or(0.0), count)
}

/// Oscillator `o`'s warp on `params`.
#[must_use]
pub fn warp_of(params: &[f32], o: usize) -> super::warp::Warp {
    super::warp::Warp::ALL[position(params, osc_param(o, osc::WARP), WARPS)]
}

/// Filter `n`'s type on `params`.
#[must_use]
pub fn kind_of(params: &[f32], n: usize) -> super::filter::Kind {
    super::filter::Kind::ALL[position(params, filter_param(n, filt::TYPE), FILTER_TYPES)]
}

/// How the two filters are joined on `params`.
#[must_use]
pub fn filter_mode(params: &[f32]) -> super::route::Mode {
    super::route::Mode::ALL[position(params, P_FILTER_MODE, FILTER_MODES)]
}

/// A switch's knob.
#[must_use]
pub const fn switch(on: bool) -> f32 {
    if on { knob_for(1, 2) } else { knob_for(0, 2) }
}
