//! Which of an instrument's own functions draw its pictures.
//!
//! Each instrument answers for its own sound beside its voice in
//! `phosphor-dsp`, tested there against the voice it describes; this is
//! only the table that finds them by instrument, so a panel asks one
//! question and never names an instrument.

use phosphor_dsp::osc_picture::OscPicture;
use phosphor_dsp::synth::{EnvShape, LfoPicture, PictureControls};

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
    /// The panel controls behind the filter and envelope pictures, by index
    /// into the panel: what a handle dragged on a picture turns, the same
    /// control the keys turn with the cursor on it.
    pub controls: fn(&[f32]) -> PictureControls,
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
                controls: m::picture_controls,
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
                controls: m::picture_controls::<{ L.filter_env }, { L.amp_env }, { L.filter }>,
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
                controls: m::picture_controls::<$channel>,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Two places on a knob's travel, low and high, far enough apart that
    /// every taper moves between them.
    const LOW: f32 = 0.3;
    const HIGH: f32 = 0.7;

    const SAMPLE_RATE: f64 = 48_000.0;

    /// The four stages of a shape, attack to release.
    fn stages(shape: EnvShape) -> [f64; 4] {
        [shape.attack, shape.decay, shape.sustain, shape.release]
    }

    /// `params` with control `index` at `value`.
    fn with(params: &[f32], index: usize, value: f32) -> Vec<f32> {
        let mut p = params.to_vec();
        p[index] = value;
        p
    }

    /// Every control a picture names, checked on one panel: raising it moves
    /// its own part of the picture the way its handle is dragged — the
    /// cutoff raises the corner, the resonance the peak round the corner and
    /// not the corner itself, an envelope's time control lengthens that stage and
    /// no other, its sustain control lifts the sustain — and turning it
    /// leaves the list of controls as it was.
    fn check(set: &Subtractive, instrument: InstrumentType, params: &[f32], name: &str) {
        let controls = (set.controls)(params);
        let named = [controls.cutoff, controls.resonance].into_iter().chain(controls.filter_env).chain(controls.amp_env);
        for index in named.flatten() {
            assert!(index < params.len(), "{name}: control {index} is past the panel's {}", params.len());
            assert!(!crate::discrete::is_discrete(instrument, index), "{name}: control {index} is a selector");
            for value in [LOW, HIGH] {
                assert_eq!((set.controls)(&with(params, index, value)), controls, "{name}: turning {index} changed the list");
            }
        }
        for envelope in [controls.filter_env, controls.amp_env] {
            let listed: Vec<usize> = envelope.iter().flatten().copied().collect();
            let mut unique = listed.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), listed.len(), "{name}: one control on two stages of {envelope:?}");
        }
        if let Some(cutoff) = controls.cutoff {
            let (low, high) = ((set.corner_hz)(&with(params, cutoff, LOW)), (set.corner_hz)(&with(params, cutoff, HIGH)));
            assert!(high > low, "{name}: cutoff {cutoff} does not raise the corner ({low} Hz to {high} Hz)");
        }
        if let Some(resonance) = controls.resonance {
            assert_ne!(Some(resonance), controls.cutoff, "{name}");
            // How far the loudest point an octave either side of the corner
            // stands over the level three octaves under it. The peak sits a
            // little off the marked corner where the voice pulls it (the
            // Junos ring below theirs) or clamps it short of Nyquist, and
            // some instruments turn their input down as the resonance comes
            // up (the CS-80) or up (the 2040), so it is the peak's height
            // over the rest of the curve the knob raises. The cutoff is put
            // mid-travel first, since a ladder's corner up by Nyquist grows
            // no peak at all.
            let centred = controls.cutoff.map_or_else(|| params.to_vec(), |cutoff| with(params, cutoff, 0.5));
            let peak = |value: f32| {
                let p = with(&centred, resonance, value);
                let corner = (set.corner_hz)(&p);
                let top = (2.0 * corner).min(0.45 * SAMPLE_RATE);
                let loudest = (0..=64)
                    .map(|i| (corner / 2.0) * (top / (corner / 2.0)).powf(f64::from(i) / 64.0))
                    .map(|hz| (set.filter_db)(&p, hz, SAMPLE_RATE))
                    .fold(f64::NEG_INFINITY, f64::max);
                (corner, loudest - (set.filter_db)(&p, corner / 8.0, SAMPLE_RATE))
            };
            let ((low_hz, low), (high_hz, high)) = (peak(LOW), peak(HIGH));
            assert_eq!(low_hz, high_hz, "{name}: resonance {resonance} moves the corner");
            assert!(high > low, "{name}: resonance {resonance} does not lift the corner at {low_hz} Hz ({low} dB to {high} dB)");
        }
        for (envelope, picture, which) in
            [(controls.filter_env, set.filter_env, "filter"), (controls.amp_env, set.amp_env, "amp")]
        {
            // The sustain put mid-travel first, so there is a fall on each
            // side of it: an envelope whose falls are fitted to how far they
            // go (the Juno-106's) has no decay from a sustain at the top and
            // no release from one at the bottom.
            let centred = envelope[2].map_or_else(|| params.to_vec(), |sustain| with(params, sustain, 0.5));
            for (stage, index) in envelope.iter().enumerate() {
                let Some(index) = *index else { continue };
                let low = stages(picture(&with(&centred, index, LOW)));
                let high = stages(picture(&with(&centred, index, HIGH)));
                assert!(high[stage] > low[stage], "{name}: {which} stage {stage} control {index}: {low:?} to {high:?}");
                // A time is that stage's alone. A sustain may move the falls
                // too: an envelope whose falls are fitted to the level they
                // fall from (the Juno-106's) times them by it.
                if stage != 2 {
                    for other in (0..4).filter(|&s| s != stage) {
                        assert_eq!(low[other], high[other], "{name}: {which} control {index} moves stage {other} too");
                    }
                }
            }
        }
    }

    /// How many sets of pictures an instrument's pages draw.
    fn layers(instrument: InstrumentType) -> usize {
        match instrument {
            InstrumentType::Cs80 => 2,
            InstrumentType::Wavetable => WAVETABLE_LAYERS.len(),
            _ => 1,
        }
    }

    /// A selector's value in the middle of position `position` of `count`.
    fn position(position: usize, count: usize) -> f32 {
        (position as f32 + 0.5) / count as f32
    }

    /// Changes to an instrument's default panel that put each switch its
    /// list of controls reads — and, on the wavetable, each filter type with
    /// that filter on — in each of its positions, so every position is
    /// proved whether a factory sound sits on it or not.
    fn variants(instrument: InstrumentType) -> Vec<Vec<(usize, f32)>> {
        use phosphor_dsp::wavetable::panel::{filt, filter_param, FILTER_TYPES};
        let each = |switch: usize, count: usize| (0..count).map(move |p| vec![(switch, position(p, count))]);
        match instrument {
            InstrumentType::Odyssey => {
                each(phosphor_dsp::odyssey::P_VCF_ENV_SRC, 2).chain(each(phosphor_dsp::odyssey::P_VCA_ENV, 2)).collect()
            }
            InstrumentType::LittlePhatty => each(phosphor_dsp::phatty::P_EGR_REL, 2).collect(),
            InstrumentType::Teo5 => each(phosphor_dsp::teo5::P_ENV_ROUTE, 3).collect(),
            InstrumentType::Wavetable => (0..2)
                .flat_map(|n| {
                    let off = vec![(filter_param(n, filt::ON), 0.0)];
                    let types = (0..FILTER_TYPES).map(move |kind| {
                        vec![(filter_param(n, filt::ON), 1.0), (filter_param(n, filt::TYPE), position(kind, FILTER_TYPES))]
                    });
                    std::iter::once(off).chain(types)
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Every index each instrument names behind its pictures, on every set
    /// of pictures it has, proved on its default panel, on it with each
    /// switch the list reads in each of its positions (an Odyssey's AR or
    /// ADSR, a TEO-5's routing, a Phatty's release switch, a wavetable
    /// filter on or off), and on every factory sound.
    #[test]
    fn every_picture_control_moves_its_own_part_of_the_picture() {
        let mut checked = 0;
        for &instrument in InstrumentType::ALL {
            for layer in 0..layers(instrument) {
                let Some(Pictures::Subtractive(set)) = pictures(instrument, layer) else { continue };
                let defaults = crate::preset::defaults(instrument);
                assert_eq!(defaults.len(), crate::preset::param_count(instrument));
                let controls = (set.controls)(&defaults);
                assert!(controls.cutoff.is_some(), "{} layer {layer} names no cutoff", instrument.label());
                assert!(controls.amp_env.iter().any(Option::is_some), "{} layer {layer} names no envelope", instrument.label());
                check(set, instrument, &defaults, &format!("{} layer {layer} defaults", instrument.label()));
                for changes in variants(instrument) {
                    let panel = changes.iter().fold(defaults.clone(), |p, &(index, value)| with(&p, index, value));
                    check(set, instrument, &panel, &format!("{} layer {layer} with {changes:?}", instrument.label()));
                }
                for sound in crate::factory::sounds(instrument) {
                    check(set, instrument, &sound.params, &format!("{} layer {layer}", sound.name(instrument)));
                }
                checked += 1;
            }
        }
        // Synth, both Junos, Jupiter, Odyssey, Phatty, Prophet-6, TEO-5, the
        // CS-80's two channels and the wavetable's four layers.
        assert_eq!(checked, 14);
    }
}
