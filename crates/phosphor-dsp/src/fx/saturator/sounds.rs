//! The sounds: whole settings a player recalls from the `sound` row, from
//! a touch of warmth to a smashed drum bus.
//!
//! Recalling one writes every control but the output — gain staging is the
//! player's — and is the front end's job, as every other effect's sounds
//! are: setting the `sound` control on the effect itself only records which
//! one it was.

use super::super::sound_table;
use super::params::*;
use super::shapes::Mode;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    mode: Mode,
    drive: f32,
    bias: f32,
    tone: f32,
    bits: f32,
    rate: f32,
    mix: f32,
}

/// The factory setting, and shorthand for the table.
const GLOW: Sound =
    Sound { name: "tube glow", mode: Mode::Tube, drive: 6.0, bias: 0.0, tone: 0.0, bits: BITS_OFF, rate: RATE_OFF_HZ, mix: 100.0 };

/// Every sound, in the order of the `sound` row.
pub const SOUNDS: [Sound; 10] = [
    GLOW,
    Sound { name: "warm tape", mode: Mode::Tape, drive: 9.0, tone: -1.5, ..GLOW },
    // A desk's line stage pushed a little: a touch of glue and air.
    Sound { name: "console", mode: Mode::Transistor, drive: 8.0, bias: 10.0, tone: 1.5, ..GLOW },
    Sound { name: "hot transistor", mode: Mode::Transistor, drive: 18.0, tone: 1.0, ..GLOW },
    Sound { name: "fuzz box", mode: Mode::Fuzz, drive: 30.0, bias: 20.0, tone: -2.0, ..GLOW },
    Sound { name: "wavefolder", mode: Mode::Fold, drive: 15.0, tone: -1.0, ..GLOW },
    // Thin and crunchy: a small speaker's tilt over a coarse word.
    Sound { name: "radio", mode: Mode::Transistor, drive: 12.0, tone: 5.0, bits: 10.0, ..GLOW },
    Sound { name: "8-bit", mode: Mode::Tape, drive: 3.0, bits: 8.0, rate: 11_025.0, ..GLOW },
    // The classic drum sampler's twelve bits at its 26.04 kHz.
    Sound { name: "lo-fi 12", drive: 6.0, bits: 12.0, rate: 26_040.0, ..GLOW },
    // Parallel destruction: the fuzz flat out, the dry under it.
    Sound { name: "smash", mode: Mode::Fuzz, drive: 36.0, mix: 60.0, ..GLOW },
];

impl Sound {
    /// Every control this sound sets, with its value.
    fn settings(&self) -> [(usize, f32); 8] {
        [
            (PARAM_MODE, Mode::ALL.iter().position(|&m| m == self.mode).unwrap_or(0) as f32),
            (PARAM_DRIVE, self.drive),
            (PARAM_BIAS, self.bias),
            (PARAM_TONE, self.tone),
            (PARAM_AUTO, 1.0),
            (PARAM_BITS, self.bits),
            (PARAM_RATE, self.rate),
            (PARAM_MIX, self.mix),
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

/// Whether the controls are still exactly the sound the `sound` row names.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    SOUNDS.get(sound_table::chosen(params, PARAM_SOUND)).is_some_and(|sound| sound_table::holds(params, &sound.settings()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first sound is the factory setting, and every sound holds
    /// after recall with every control in range.
    #[test]
    fn the_first_sound_is_the_factory_setting() {
        assert!(matches_sound(&default_natural_params()));
        for (index, sound) in SOUNDS.iter().enumerate() {
            let mut params = default_natural_params();
            recall(index, &mut params);
            assert!(matches_sound(&params), "{} does not hold", sound.name);
            for (control, &value) in params.iter().enumerate() {
                let info = natural_param(control).unwrap();
                assert!((info.min..=info.max).contains(&value), "{}: {} out of range", sound.name, info.name);
            }
        }
    }
}
