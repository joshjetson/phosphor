//! Which of an instrument's own functions draw its pictures.
//!
//! Each instrument answers for its own sound beside its voice in
//! `phosphor-dsp`, tested there against the voice it describes; this is
//! only the table that finds them by instrument, so a panel asks one
//! question and never names an instrument.

use phosphor_dsp::osc_picture::OscPicture;
use phosphor_dsp::synth::{EnvShape, LfoPicture};

use crate::state::InstrumentType;

/// A subtractive instrument's four pictures, as functions of its panel.
#[derive(Debug)]
pub struct Subtractive {
    pub filter_env: fn(&[f32]) -> EnvShape,
    pub amp_env: fn(&[f32]) -> EnvShape,
    /// Where the cutoff knob puts the corner, in hertz.
    pub corner_hz: fn(&[f32]) -> f64,
    /// The filter path's response at a frequency, at a sample rate, in dB.
    pub filter_db: fn(&[f32], f64, f64) -> f64,
    pub lfo: fn(&[f32]) -> LfoPicture,
    /// Oscillator `n`'s wave, played by the oscillator itself: where the
    /// instrument's oscillator pages draw one (`sections::Picture::Osc`).
    pub osc: Option<fn(&[f32], usize) -> OscPicture>,
}

/// What an instrument's pictures are.
#[derive(Debug, Clone, Copy)]
pub enum Pictures {
    /// An envelope, a filter and an LFO.
    Subtractive(&'static Subtractive),
    /// The DX7: the algorithm's operators, and their envelopes.
    Fm,
    /// The organ: its drawbars, which are its sound (see
    /// `phosphor_dsp::organ::Set`).
    Organ,
}

macro_rules! subtractive {
    ($name:ident, $module:path) => {
        static $name: Subtractive = {
            use $module as m;
            Subtractive {
                filter_env: m::filter_env,
                amp_env: m::amp_env,
                corner_hz: m::filter_corner_hz,
                filter_db: m::filter_db,
                lfo: m::lfo_picture,
                osc: Some(m::osc_picture),
            }
        };
    };
}

subtractive!(SYNTH, phosphor_dsp::synth);
subtractive!(JUNO, phosphor_dsp::juno);
subtractive!(JUNO106, phosphor_dsp::juno::j106);
subtractive!(JUPITER, phosphor_dsp::jupiter);
subtractive!(ODYSSEY, phosphor_dsp::odyssey);
subtractive!(PHATTY, phosphor_dsp::phatty);
subtractive!(PROPHET6, phosphor_dsp::prophet6);
subtractive!(TEO5, phosphor_dsp::teo5);
/// Which of the wavetable synth's blocks a page of each layer draws (its
/// pages find their layers here: `sections/wavetable.rs`), counted from 0:
/// the envelope it draws
/// as the amplifier's, the one it draws as the filter's, its filter and its
/// LFO. Layer 0 is oscillator A, filter 1, ENV 1 and 2 and LFO 1; layer 1
/// oscillator B, filter 2 and LFO 2; layer 2 ENV 3 and LFO 3; layer 3
/// LFO 4. Its oscillator pages draw the table itself (see
/// `sections::Picture::Table`).
pub const WAVETABLE_LAYERS: [WavetableLayer; 4] = [
    WavetableLayer { amp_env: 0, filter_env: 1, filter: 0, lfo: 0 },
    WavetableLayer { amp_env: 0, filter_env: 1, filter: 1, lfo: 1 },
    WavetableLayer { amp_env: 2, filter_env: 1, filter: 1, lfo: 2 },
    WavetableLayer { amp_env: 0, filter_env: 1, filter: 1, lfo: 3 },
];

/// Which row of [`WAVETABLE_LAYERS`] a page of layer `layer` draws: its
/// own, or the last for a layer past them.
const fn wavetable_row(layer: usize) -> usize {
    if layer < WAVETABLE_LAYERS.len() { layer } else { WAVETABLE_LAYERS.len() - 1 }
}

/// The blocks a wavetable page of layer `layer` draws.
#[must_use]
pub const fn wavetable_layer(layer: usize) -> WavetableLayer {
    WAVETABLE_LAYERS[wavetable_row(layer)]
}

/// One row of [`WAVETABLE_LAYERS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavetableLayer {
    pub amp_env: usize,
    pub filter_env: usize,
    pub filter: usize,
    pub lfo: usize,
}

macro_rules! wavetable_set {
    ($name:ident, $layer:literal) => {
        static $name: Subtractive = {
            use phosphor_dsp::wavetable::pictures as m;
            const L: WavetableLayer = WAVETABLE_LAYERS[$layer];
            Subtractive {
                filter_env: m::env_picture::<{ L.filter_env }>,
                amp_env: m::env_picture::<{ L.amp_env }>,
                corner_hz: m::filter_corner_hz::<{ L.filter }>,
                filter_db: m::filter_db::<{ L.filter }>,
                lfo: m::lfo_picture::<{ L.lfo }>,
                // Its oscillator pages draw their tables instead.
                osc: None,
            }
        };
    };
}

wavetable_set!(WAVETABLE_0, 0);
wavetable_set!(WAVETABLE_1, 1);
wavetable_set!(WAVETABLE_2, 2);
wavetable_set!(WAVETABLE_3, 3);
static WAVETABLE: [&Subtractive; WAVETABLE_LAYERS.len()] = [&WAVETABLE_0, &WAVETABLE_1, &WAVETABLE_2, &WAVETABLE_3];

/// The CS-80's two channels, each a full set: Channel I's pages draw the
/// first, Channel II's the second; the sub oscillator is the same on both.
macro_rules! cs80_channel {
    ($name:ident, $channel:literal) => {
        static $name: Subtractive = {
            use phosphor_dsp::cs80 as m;
            Subtractive {
                filter_env: m::filter_env::<$channel>,
                amp_env: m::amp_env::<$channel>,
                corner_hz: m::filter_corner_hz::<$channel>,
                filter_db: m::filter_db::<$channel>,
                lfo: m::lfo_picture,
                osc: None,
            }
        };
    };
}

cs80_channel!(CS80_I, 0);
cs80_channel!(CS80_II, 1);

/// `instrument`'s pictures, or `None` where it has none to draw. `layer` is
/// the section's (`Section::layer`): which of the CS-80's channels the page
/// under the cursor is, or which row of [`WAVETABLE_LAYERS`]; every other
/// instrument has one layer.
#[must_use]
pub fn pictures(instrument: InstrumentType, layer: usize) -> Option<Pictures> {
    Some(match instrument {
        InstrumentType::Cs80 if layer == 1 => Pictures::Subtractive(&CS80_II),
        InstrumentType::Cs80 => Pictures::Subtractive(&CS80_I),
        InstrumentType::Synth => Pictures::Subtractive(&SYNTH),
        InstrumentType::Juno60 => Pictures::Subtractive(&JUNO),
        InstrumentType::Juno106 => Pictures::Subtractive(&JUNO106),
        InstrumentType::Jupiter8 => Pictures::Subtractive(&JUPITER),
        InstrumentType::Odyssey => Pictures::Subtractive(&ODYSSEY),
        InstrumentType::LittlePhatty => Pictures::Subtractive(&PHATTY),
        InstrumentType::Prophet6 => Pictures::Subtractive(&PROPHET6),
        InstrumentType::Teo5 => Pictures::Subtractive(&TEO5),
        InstrumentType::Wavetable => Pictures::Subtractive(WAVETABLE[wavetable_row(layer)]),
        InstrumentType::DX7 => Pictures::Fm,
        InstrumentType::B3 => Pictures::Organ,
        _ => return None,
    })
}
