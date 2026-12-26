//! Which of an instrument's own functions draw its pictures.
//!
//! Each instrument answers for its own sound beside its voice in
//! `phosphor-dsp`, tested there against the voice it describes; this is
//! only the table that finds them by instrument, so a panel asks one
//! question and never names an instrument.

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
/// The wavetable synth's two filters, a set each: filter 1's pages draw the
/// first, filter 2's (layer 1, with oscillator B's) the second. Its
/// oscillator pages draw the table itself (see `sections::Picture::Table`).
macro_rules! wavetable_filter {
    ($name:ident, $filter:literal) => {
        static $name: Subtractive = {
            use phosphor_dsp::wavetable::pictures as m;
            Subtractive {
                filter_env: m::filter_env,
                amp_env: m::amp_env,
                corner_hz: m::filter_corner_hz::<$filter>,
                filter_db: m::filter_db::<$filter>,
                lfo: m::lfo_picture,
            }
        };
    };
}

wavetable_filter!(WAVETABLE_1, 0);
wavetable_filter!(WAVETABLE_2, 1);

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
            }
        };
    };
}

cs80_channel!(CS80_I, 0);
cs80_channel!(CS80_II, 1);

/// `instrument`'s pictures, or `None` where it has none to draw. `layer` is
/// the section's (`Section::layer`): which of the CS-80's channels the page
/// under the cursor is, or which of the wavetable synth's oscillators and
/// filters; every other instrument has one layer.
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
        InstrumentType::Wavetable if layer == 1 => Pictures::Subtractive(&WAVETABLE_2),
        InstrumentType::Wavetable => Pictures::Subtractive(&WAVETABLE_1),
        InstrumentType::DX7 => Pictures::Fm,
        InstrumentType::B3 => Pictures::Organ,
        _ => return None,
    })
}
