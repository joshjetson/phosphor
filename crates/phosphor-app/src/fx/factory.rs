//! Factory presets for the built-in effects that have no named settings of
//! their own — the EQ, the reverb, the delay, the tape, the vintage sampler
//! and the utility. The rest already carry theirs on their first row (a
//! compressor's characters, a filter's sounds), and those are their factory
//! presets: see [`crate::sound_search::effects`], which lists both kinds
//! side by side.
//!
//! Each is a starting point a mixing engineer would reach for first, written
//! as the controls it moves from the effect's own defaults, in the effect's
//! own units. Loading one sets every control: the defaults first, then
//! these, so what is heard never depends on what the slot was before.

use super::default_params;
use crate::state::FxType;
use phosphor_dsp::fx::eq::{BandParam, BandType, PARAM_OUTPUT_TRIM};
use phosphor_dsp::fx::{delay, reverb, tape, utility, vintage_sampler as vs};

/// One factory preset.
pub struct Preset {
    pub name: &'static str,
    /// A few words about it, for the library's search and its card.
    pub note: &'static str,
    /// The controls it moves, and where to.
    pub set: &'static [(usize, f32)],
}

/// Write `preset` into `params`, every control: the effect's defaults,
/// then the preset's own.
pub fn recall(fx: FxType, preset: &Preset, params: &mut [f32]) {
    for (at, value) in params.iter_mut().zip(default_params(fx)) {
        *at = value;
    }
    for &(index, value) in preset.set {
        if let Some(at) = params.get_mut(index) {
            *at = value;
        }
    }
}

/// Control `param` of EQ band `band` (from nought).
const fn band(band: usize, param: BandParam) -> usize {
    param.index(band)
}

const HP: f32 = BandType::HighPass as usize as f32;
const LP: f32 = BandType::LowPass as usize as f32;
const BELL: f32 = BandType::Bell as usize as f32;
const SHELF_HI: f32 = BandType::HighShelf as usize as f32;
const BUTTERWORTH: f32 = std::f32::consts::FRAC_1_SQRT_2;

use BandParam::{Enabled as ON, Freq as HZ, Gain as DB, Q, Slope as SLOPE, Type as TYPE};

pub const EQ: &[Preset] = &[
    Preset {
        name: "low cut",
        note: "clears rumble below the voice",
        set: &[(band(0, TYPE), HP), (band(0, HZ), 90.0), (band(0, Q), BUTTERWORTH), (band(0, SLOPE), 24.0), (band(0, ON), 1.0)],
    },
    Preset {
        name: "vocal presence",
        note: "a voice forward in the mix",
        set: &[
            (band(0, TYPE), HP),
            (band(0, HZ), 100.0),
            (band(0, SLOPE), 12.0),
            (band(0, ON), 1.0),
            (band(2, TYPE), BELL),
            (band(2, HZ), 300.0),
            (band(2, DB), -2.0),
            (band(2, Q), 1.0),
            (band(4, TYPE), BELL),
            (band(4, HZ), 3000.0),
            (band(4, DB), 3.0),
            (band(4, Q), 1.0),
            (band(6, TYPE), SHELF_HI),
            (band(6, HZ), 10_000.0),
            (band(6, DB), 2.0),
        ],
    },
    Preset {
        name: "air",
        note: "a lift on the top end",
        set: &[(band(6, TYPE), SHELF_HI), (band(6, HZ), 12_000.0), (band(6, DB), 4.0)],
    },
    Preset {
        name: "de-mud",
        note: "takes the boxy low mids out",
        set: &[(band(2, TYPE), BELL), (band(2, HZ), 350.0), (band(2, DB), -4.0), (band(2, Q), 1.4)],
    },
    Preset {
        name: "telephone",
        note: "a small narrow speaker",
        set: &[
            (band(0, TYPE), HP),
            (band(0, HZ), 400.0),
            (band(0, SLOPE), 24.0),
            (band(0, ON), 1.0),
            (band(7, TYPE), LP),
            (band(7, HZ), 3000.0),
            (band(7, SLOPE), 24.0),
            (band(7, ON), 1.0),
            (band(4, TYPE), BELL),
            (band(4, HZ), 1500.0),
            (band(4, DB), 4.0),
            (band(4, Q), 1.0),
            (PARAM_OUTPUT_TRIM, 2.0),
        ],
    },
];

/// Every one of an effect's `N` controls, in its own order — `N` named at
/// the call, so a table a control short does not build.
const fn every<const N: usize>(values: [f32; N]) -> [(usize, f32); N] {
    let mut out = [(0, 0.0); N];
    let mut i = 0;
    while i < N {
        out[i] = (i, values[i]);
        i += 1;
    }
    out
}

const fn space(values: [f32; reverb::PARAM_COUNT]) -> [(usize, f32); reverb::PARAM_COUNT] {
    every(values)
}

// alg predly decay size damp locut early diff mrate mdepth width mix;
// alg 0 plate, 1 room, 2 hall, 3 spring.
pub const REVERB: &[Preset] = &[
    Preset {
        name: "small room",
        note: "a close room, short and tight",
        set: &space([1.0, 5.0, 0.6, 0.6, 7000.0, 100.0, 50.0, 100.0, 0.8, 15.0, 80.0, 20.0]),
    },
    Preset {
        name: "big hall",
        note: "a concert hall, long and wide",
        set: &space([2.0, 30.0, 3.2, 1.6, 5000.0, 80.0, 50.0, 100.0, 0.6, 30.0, 100.0, 25.0]),
    },
    Preset {
        name: "plate",
        note: "the studio plate, bright and smooth",
        set: &space([0.0, 20.0, 1.8, 1.0, 6000.0, 60.0, 0.0, 100.0, 1.0, 35.0, 100.0, 25.0]),
    },
    Preset {
        name: "vocal plate",
        note: "a plate that leaves the words clear",
        set: &space([0.0, 60.0, 1.4, 0.8, 8000.0, 200.0, 0.0, 85.0, 1.0, 30.0, 100.0, 18.0]),
    },
    Preset {
        name: "ambient wash",
        note: "a long dark tail for pads",
        set: &space([2.0, 80.0, 9.0, 2.0, 3500.0, 150.0, 20.0, 100.0, 0.3, 70.0, 100.0, 45.0]),
    },
    Preset {
        name: "spring",
        note: "a guitar amp's spring tank",
        set: &space([3.0, 0.0, 2.2, 1.0, 4500.0, 150.0, 0.0, 100.0, 1.0, 20.0, 60.0, 25.0]),
    },
];

const fn echo(values: [f32; delay::PARAM_COUNT]) -> [(usize, f32); delay::PARAM_COUNT] {
    every(values)
}

// mode route sync div time offset tmode fb freeze locut hicut duck width
// heads wander mix; mode 0 digital, 2 tape; route 0 stereo, 1 ping-pong;
// div 6 1/8, 7 1/8D, 9 1/4, 10 1/4D.
pub const DELAY: &[Preset] = &[
    Preset {
        name: "slapback",
        note: "one quick tape echo, rockabilly",
        set: &echo([2.0, 2.0, 0.0, 7.0, 110.0, 0.0, 0.0, 5.0, 0.0, 150.0, 5000.0, 0.0, 100.0, 0.0, 100.0, 25.0]),
    },
    Preset {
        name: "dotted eighth",
        note: "echoes on the dotted eighth, ducked",
        set: &echo([0.0, 0.0, 1.0, 7.0, 375.0, 0.0, 0.0, 35.0, 0.0, 250.0, 6000.0, 30.0, 100.0, 0.0, 100.0, 22.0]),
    },
    Preset {
        name: "ping-pong",
        note: "eighths bouncing left and right",
        set: &echo([0.0, 1.0, 1.0, 6.0, 375.0, 0.0, 0.0, 40.0, 0.0, 300.0, 7000.0, 0.0, 100.0, 0.0, 100.0, 25.0]),
    },
    Preset {
        name: "quarter echo",
        note: "a repeat on every beat",
        set: &echo([0.0, 0.0, 1.0, 9.0, 375.0, 0.0, 0.0, 30.0, 0.0, 200.0, 6000.0, 20.0, 100.0, 0.0, 100.0, 20.0]),
    },
    Preset {
        name: "dub",
        note: "dark tape repeats that run on",
        set: &echo([2.0, 0.0, 1.0, 10.0, 375.0, 0.0, 0.0, 75.0, 0.0, 300.0, 2500.0, 0.0, 100.0, 0.0, 100.0, 35.0]),
    },
];

const fn reel(values: [f32; tape::PARAM_COUNT]) -> [(usize, f32); tape::PARAM_COUNT] {
    every(values)
}

// speed drive sat bias wow flutr bump azimth hiss trim mkauto mix;
// speed 0 is 7.5 ips, 1 is 15.
pub const TAPE: &[Preset] = &[
    Preset {
        name: "reel to reel",
        note: "a studio machine at 15 ips",
        set: &reel([1.0, 55.0, 50.0, 50.0, 40.0, 45.0, 1.5, 0.0, 5.0, 0.0, 1.0, 100.0]),
    },
    Preset {
        name: "cassette",
        note: "a tape deck, soft and wobbly",
        set: &reel([0.0, 60.0, 60.0, 45.0, 65.0, 70.0, 2.0, 0.3, 25.0, 0.0, 1.0, 100.0]),
    },
    Preset {
        name: "worn tape",
        note: "an old tape, warped and hissy",
        set: &reel([0.0, 70.0, 70.0, 25.0, 85.0, 80.0, 2.5, 0.8, 40.0, 0.0, 1.0, 100.0]),
    },
    Preset {
        name: "tape glue",
        note: "a light touch for the mix bus",
        set: &reel([1.0, 40.0, 40.0, 55.0, 20.0, 20.0, 1.0, 0.0, 0.0, 0.0, 1.0, 100.0]),
    },
];

const fn grain(values: [f32; vs::PARAM_COUNT]) -> [(usize, f32); vs::PARAM_COUNT] {
    every(values)
}

// input bw filter brill hiss mono output mix.
pub const VINTAGE: &[Preset] = &[
    Preset {
        name: "12-bit classic",
        note: "the late-80s sampler sound",
        set: &grain([0.0, 10_000.0, 99.0, 0.0, -80.0, 0.0, 0.0, 100.0]),
    },
    Preset {
        name: "crunchy drums",
        note: "driven in, mono, gritty",
        set: &grain([6.0, 7500.0, 99.0, 10.0, -80.0, 1.0, -4.0, 100.0]),
    },
    Preset {
        name: "dusty",
        note: "a record sampled through a dark filter",
        set: &grain([3.0, 5000.0, 55.0, -10.0, -66.0, 1.0, -2.0, 100.0]),
    },
    Preset {
        name: "muffled",
        note: "from the next room",
        set: &grain([0.0, 3000.0, 50.0, 0.0, -75.0, 1.0, 0.0, 100.0]),
    },
    Preset {
        name: "clean grain",
        note: "full bandwidth, only the bits",
        set: &grain([0.0, 19_200.0, 99.0, 0.0, -90.0, 0.0, 0.0, 100.0]),
    },
];

const fn trim(values: [f32; utility::PARAM_COUNT]) -> [(usize, f32); utility::PARAM_COUNT] {
    every(values)
}

// gain pan law width bass mono chans invl invr dc.
pub const UTILITY: &[Preset] = &[
    Preset { name: "mono", note: "both sides summed", set: &trim([0.0, 0.0, 0.0, 0.0, 120.0, 0.0, 0.0, 0.0, 0.0, 0.0]) },
    Preset {
        name: "mono bass",
        note: "the low end in the middle",
        set: &trim([0.0, 0.0, 0.0, 100.0, 120.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
    },
    Preset {
        name: "wide",
        note: "wider sides, the bass kept mono",
        set: &trim([0.0, 0.0, 0.0, 150.0, 150.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
    },
    Preset { name: "-6 dB", note: "six decibels down", set: &trim([-6.0, 0.0, 0.0, 100.0, 120.0, 0.0, 0.0, 0.0, 0.0, 0.0]) },
    Preset {
        name: "polarity flip",
        note: "both sides upside down",
        set: &trim([0.0, 0.0, 0.0, 100.0, 120.0, 0.0, 0.0, 1.0, 1.0, 0.0]),
    },
];

/// The factory presets of `fx`, where this file has them.
#[must_use]
pub fn of(fx: FxType) -> Option<&'static [Preset]> {
    Some(match fx {
        FxType::Eq => EQ,
        FxType::Reverb => REVERB,
        FxType::Delay => DELAY,
        FxType::Tape => TAPE,
        FxType::VintageSampler => VINTAGE,
        FxType::Utility => UTILITY,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every value a preset sets is one its control can take, on a control
    /// the effect has, and no preset sets a control twice — a slip in a
    /// table is a wrong sound with nothing to say so.
    #[test]
    fn every_value_is_in_range() {
        for &fx in FxType::ALL {
            let Some(table) = of(fx) else { continue };
            for preset in table {
                let mut seen = Vec::new();
                for &(index, value) in preset.set {
                    let info = super::super::param_info(fx, index).unwrap_or_else(|| panic!("{fx:?} {}: no control {index}", preset.name));
                    assert!((info.min..=info.max).contains(&value), "{fx:?} {} {}: {value} out of range", preset.name, info.name);
                    assert!(!seen.contains(&index), "{fx:?} {}: {} set twice", preset.name, info.name);
                    seen.push(index);
                }
            }
        }
    }

    /// A preset loaded over a slot that was moved is the same as one loaded
    /// over a fresh slot: every control is written.
    #[test]
    fn a_preset_sets_every_control() {
        let mut moved = default_params(FxType::Reverb);
        moved.iter_mut().for_each(|v| *v += 1.0);
        let mut fresh = default_params(FxType::Reverb);
        recall(FxType::Reverb, &REVERB[1], &mut moved);
        recall(FxType::Reverb, &REVERB[1], &mut fresh);
        assert_eq!(moved, fresh);
        assert_eq!(fresh[reverb::PARAM_ALGORITHM], 2.0);
    }
}
