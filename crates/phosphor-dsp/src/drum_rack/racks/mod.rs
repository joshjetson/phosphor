//! Per-kit drum synthesis modules.
//!
//! Each module extends `DrumVoice` with synthesis methods for one kit.

pub mod kit_808;
pub mod kit_909;
pub mod kit_707;
pub mod kit_606;
pub mod kit_777;
pub mod kit_tsty1;
pub mod kit_tsty2;
pub mod kit_tsty3;
pub mod kit_tsty4;
pub mod kit_tsty5;
pub mod kit_linn;
pub mod kit_dmx;
pub mod kit_sdsv;
pub mod kit_727;
pub mod kit_cr78;

// The three acoustic kits share one engine, because they are three sets of
// drums and not three synthesis methods.
pub mod acoustic;
pub mod acoustic_voice;
pub mod kit_jazz;
pub mod kit_funk;
pub mod kit_studio;

// The sampler-era kits: a recording per sound, played through one machine
// stage they share, in the room the recording was made in.
pub mod sampler_era;
pub mod room;
pub mod shapes;
pub mod kit_basement;
#[cfg(test)]
mod kit_basement_tests;

// The produced kits, on the studio chain they share. Platinum Era:
// eighty-eight produced, mastered sounds in five families, a file for each
// family (two for the snares).
pub mod stage;
#[cfg(test)]
mod produced_tests;
pub mod platinum;
// Platinum Backline: eighty-eight 808s, toms, percussion and metals in
// eleven families, on the same stage.
pub mod backline;
// The lo-fi kits: three moods on the same stage, each in its own module
// with a file per family, sharing their layout in `lofi`.
pub mod lofi;
pub mod tape;
pub mod dust;
pub mod paper;
