//! The sounds: whole settings a player recalls from the `sound` row — the
//! filter moves a mix is made of, each a starting point to turn from.
//!
//! Recalling one writes every control but the output — gain staging is the
//! player's — and is the front end's job, as every other effect's sounds
//! are: setting the `sound` control on the effect itself only records which
//! one it was.

use super::super::sound_table;
use super::params::*;
use crate::synth::Wave;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::DIVISIONS;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    kind: Kind,
    cutoff: f32,
    resonance: f32,
    drive: f32,
    lfo: f32,
    rate: f32,
    /// The synced division by its label, or `None` for a free rate.
    synced: Option<&'static str>,
    wave: Wave,
    phase: f32,
    env: f32,
    attack: f32,
    release: f32,
}

/// Shorthand for the table: an open filter with nothing moving it.
const OPEN: Sound = Sound {
    name: "open",
    kind: Kind::Lp24,
    cutoff: CUTOFF_MAX_HZ,
    resonance: 0.0,
    drive: 0.0,
    lfo: 0.0,
    rate: 1.0,
    synced: None,
    wave: Wave::Sine,
    phase: 0.0,
    env: 0.0,
    attack: 5.0,
    release: 150.0,
};

/// Every sound, in the order of the `sound` row.
pub const SOUNDS: [Sound; 9] = [
    OPEN,
    // Two bars down and up again under a pad: the build every dance record
    // has, at a resonance that sings without whistling.
    Sound { name: "slow sweep", cutoff: 900.0, resonance: 35.0, lfo: 3.0, synced: Some("2/1"), wave: Wave::Triangle, ..OPEN },
    Sound { name: "wobble 1/8", kind: Kind::Ladder, cutoff: 300.0, resonance: 60.0, drive: 6.0, lfo: 3.0, synced: Some("1/8"), ..OPEN },
    // The envelope filter: louder notes open it, a band-pass that talks.
    Sound { name: "auto wah", kind: Kind::Bp12, cutoff: 350.0, resonance: 55.0, env: 4.0, attack: 3.0, release: 120.0, ..OPEN },
    // The band a telephone line passes, roughly 300 Hz to 3.4 kHz.
    Sound { name: "telephone", kind: Kind::Bp24, cutoff: 1_000.0, resonance: 15.0, drive: 9.0, ..OPEN },
    Sound { name: "underwater", cutoff: 450.0, resonance: 40.0, lfo: 0.5, rate: 0.3, phase: 90.0, ..OPEN },
    // The high-pass leaps up on the beat and falls back through the bar:
    // the bass ducks out of the way of whatever is on the beat.
    Sound { name: "hp pump 1/4", kind: Kind::Hp24, cutoff: 60.0, resonance: 15.0, lfo: 3.0, synced: Some("1/4"), wave: Wave::SawDown, ..OPEN },
    Sound { name: "s&h burble", kind: Kind::Lp12, cutoff: 1_200.0, resonance: 70.0, lfo: 2.0, synced: Some("1/16"), wave: Wave::SampleHold, ..OPEN },
    // Shut until the key — or, with no key, the track itself — opens it.
    Sound { name: "key opens", cutoff: 150.0, resonance: 30.0, env: 6.0, attack: 1.0, release: 200.0, ..OPEN },
];

impl Sound {
    /// Every control this sound sets, with its value.
    fn settings(&self) -> [(usize, f32); 14] {
        let place = |found: Option<usize>| found.unwrap_or(0) as f32;
        let division = self.synced.and_then(|label| DIVISIONS.iter().position(|d| d.0 == label));
        [
            (PARAM_TYPE, place(TYPES.iter().position(|&k| k == self.kind))),
            (PARAM_CUTOFF, self.cutoff),
            (PARAM_RESONANCE, self.resonance),
            (PARAM_DRIVE, self.drive),
            (PARAM_LFO_AMOUNT, self.lfo),
            (PARAM_RATE, self.rate),
            (PARAM_SYNC, f32::from(u8::from(division.is_some()))),
            (PARAM_DIVISION, division.map_or(natural_param(PARAM_DIVISION).map_or(0.0, |p| p.default), |d| d as f32)),
            (PARAM_WAVE, place(WAVES.iter().position(|&w| w == self.wave))),
            (PARAM_PHASE, self.phase),
            (PARAM_ENV_AMOUNT, self.env),
            (PARAM_ATTACK, self.attack),
            (PARAM_RELEASE, self.release),
            (PARAM_MIX, 100.0),
        ]
    }
}

/// Write sound `index` into a parameter vector: its row, and every control
/// it sets. The output is left where it is.
pub fn recall(index: usize, params: &mut [f32]) {
    if let Some(sound) = SOUNDS.get(index) {
        sound_table::write(params, PARAM_SOUND, index, &sound.settings());
    }
}

/// Whether the controls are still exactly the sound the `sound` row names —
/// what lets the panel say `wobble 1/8` rather than `wobble 1/8 ·edited`.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    SOUNDS.get(sound_table::chosen(params, PARAM_SOUND)).is_some_and(|sound| sound_table::holds(params, &sound.settings()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first sound is the factory setting, so a new filter reads
    /// `open` and not `open ·edited`; every synced sound names a division
    /// that exists.
    #[test]
    fn the_first_sound_is_the_factory_setting() {
        assert!(matches_sound(&default_natural_params()));
        for sound in &SOUNDS {
            if let Some(label) = sound.synced {
                assert!(DIVISIONS.iter().any(|d| d.0 == label), "{}: no division {label}", sound.name);
            }
            let mut params = default_natural_params();
            recall(SOUNDS.iter().position(|s| s.name == sound.name).unwrap(), &mut params);
            assert!(matches_sound(&params), "{} does not hold after recall", sound.name);
            for (index, &value) in params.iter().enumerate() {
                let info = natural_param(index).unwrap();
                assert!((info.min..=info.max).contains(&value), "{}: {} out of range", sound.name, info.name);
            }
        }
    }
}
