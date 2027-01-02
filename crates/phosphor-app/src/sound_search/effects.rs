//! The effects whose first row recalls a whole setting by name — a time
//! processor's `flange`, a limiter's `punch`, a compressor's character —
//! and how each writes one into a slot's controls.
//!
//! Each table and each recall is the effect's own, in `phosphor-dsp`; this
//! only lists them side by side, so the library can find every one and
//! put it on a slot the way turning that row would.
//!
//! Beside them, the factory presets of the effects that have no such row
//! ([`PRESETS`]). Together they are each effect's factory sounds: what its
//! preset window lists under the player's own, what the library finds and
//! what a favourite can name.

use crate::state::FxType;
use phosphor_dsp::fx::{compressor, filter, gate, limiter, pitch, saturator, time_processor, tune, vocoder};

/// One effect's named settings.
pub struct EffectSounds {
    pub fx: FxType,
    /// What the effect calls one: a sound, a style, a character.
    pub word: &'static str,
    /// How many it has.
    pub count: usize,
    /// The name of setting `index`, and a few words about it where the
    /// effect has them.
    pub name: fn(usize) -> (&'static str, &'static str),
    /// Write setting `index` into a slot's controls, row and all.
    pub recall: fn(usize, &mut [f32]),
}

fn time_name(i: usize) -> (&'static str, &'static str) {
    (time_processor::SOUNDS[i].name, "")
}
fn pitch_name(i: usize) -> (&'static str, &'static str) {
    (pitch::SOUNDS[i].name, "")
}
fn saturator_name(i: usize) -> (&'static str, &'static str) {
    (saturator::SOUNDS[i].name, "")
}
fn gate_name(i: usize) -> (&'static str, &'static str) {
    (gate::SOUNDS[i].name, "")
}
fn filter_name(i: usize) -> (&'static str, &'static str) {
    (filter::SOUNDS[i].name, "")
}
fn vocoder_name(i: usize) -> (&'static str, &'static str) {
    (vocoder::SOUNDS[i].name, "")
}
fn tune_name(i: usize) -> (&'static str, &'static str) {
    (tune::SOUNDS[i].name, "")
}
fn limiter_name(i: usize) -> (&'static str, &'static str) {
    (limiter::STYLES[i].name, "")
}
fn character_name(i: usize) -> (&'static str, &'static str) {
    (compressor::CHARACTERS[i].name, compressor::CHARACTERS[i].note)
}

/// A character is every one of the compressor's controls at once, as the
/// panel's `char` row writes it.
fn recall_character(index: usize, params: &mut [f32]) {
    for (at, value) in params.iter_mut().zip(compressor::character_params(index)) {
        *at = value;
    }
}

/// Every effect with named settings, in the add-effect menu's order.
pub const EFFECTS: &[EffectSounds] = &[
    EffectSounds {
        fx: FxType::Compressor,
        word: "character",
        count: compressor::CHARACTERS.len(),
        name: character_name,
        recall: recall_character,
    },
    EffectSounds {
        fx: FxType::TimeProcessor,
        word: "sound",
        count: time_processor::SOUNDS.len(),
        name: time_name,
        recall: time_processor::recall,
    },
    EffectSounds { fx: FxType::PitchShifter, word: "sound", count: pitch::SOUNDS.len(), name: pitch_name, recall: pitch::recall },
    EffectSounds { fx: FxType::Limiter, word: "style", count: limiter::STYLES.len(), name: limiter_name, recall: limiter::recall },
    EffectSounds { fx: FxType::Vocoder, word: "sound", count: vocoder::SOUNDS.len(), name: vocoder_name, recall: vocoder::recall },
    EffectSounds { fx: FxType::Filter, word: "sound", count: filter::SOUNDS.len(), name: filter_name, recall: filter::recall },
    EffectSounds {
        fx: FxType::Saturator,
        word: "sound",
        count: saturator::SOUNDS.len(),
        name: saturator_name,
        recall: saturator::recall,
    },
    EffectSounds { fx: FxType::Gate, word: "sound", count: gate::SOUNDS.len(), name: gate_name, recall: gate::recall },
    EffectSounds { fx: FxType::Tune, word: "sound", count: tune::SOUNDS.len(), name: tune_name, recall: tune::recall },
];

/// The factory presets of the effects with no named row of their own
/// ([`crate::fx::factory`]): a whole setting each, every control written.
macro_rules! presets {
    ($fx:expr, $table:path) => {
        EffectSounds {
            fx: $fx,
            word: "preset",
            count: $table.len(),
            name: |i| ($table[i].name, $table[i].note),
            recall: |i, params| crate::fx::factory::recall($fx, &$table[i], params),
        }
    };
}

/// Every effect with factory presets, in the add-effect menu's order.
pub const PRESETS: &[EffectSounds] = {
    use crate::fx::factory::{DELAY, EQ, REVERB, TAPE, UTILITY, VINTAGE};
    &[
        presets!(FxType::Eq, EQ),
        presets!(FxType::Tape, TAPE),
        presets!(FxType::Delay, DELAY),
        presets!(FxType::Reverb, REVERB),
        presets!(FxType::VintageSampler, VINTAGE),
        presets!(FxType::Utility, UTILITY),
    ]
};

/// The factory sounds for `fx` — its named settings, or its factory
/// presets; no effect has both.
#[must_use]
pub fn of(fx: FxType) -> Option<&'static EffectSounds> {
    all().find(|e| e.fx == fx)
}

/// Every effect's factory sounds: the named settings, then the presets.
pub fn all() -> impl Iterator<Item = &'static EffectSounds> {
    EFFECTS.iter().chain(PRESETS)
}

impl EffectSounds {
    /// Which of them is called `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        (0..self.count).find(|&i| (self.name)(i).0 == name)
    }

    /// Whether they are whole presets rather than places on a row.
    #[must_use]
    pub fn are_presets(&self) -> bool {
        PRESETS.iter().any(|p| p.fx == self.fx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every setting writes its own place into the row it is recalled
    /// by, from a slot's own defaults — what the panel reads back as the
    /// setting's name.
    #[test]
    fn every_setting_recalls_itself() {
        for effect in EFFECTS {
            let fresh = crate::fx::build(effect.fx).expect("a built-in effect");
            for index in 0..effect.count {
                let mut params = crate::fx::params_of(fresh.as_ref());
                (effect.recall)(index, &mut params);
                assert_eq!(params[0], index as f32, "{:?} {index}: the row is not on it", effect.fx);
                assert!(!(effect.name)(index).0.is_empty());
            }
        }
    }
}
