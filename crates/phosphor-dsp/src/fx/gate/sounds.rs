//! The sounds: whole settings a player recalls from the `sound` row, one a
//! job a gate is put to.
//!
//! Recalling one writes every control — a gate has no output to stage —
//! and is the front end's job, as every other effect's sounds are.

use super::super::sound_table;
use super::params::*;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    threshold: f32,
    ret: f32,
    range: f32,
    flip: bool,
    attack: f32,
    hold: f32,
    release: f32,
    /// The lookahead's place in [`LOOKAHEADS_MS`].
    ahead: usize,
    high_pass: f32,
    low_pass: f32,
}

/// The factory setting, and shorthand for the table.
const DRUMS: Sound = Sound {
    name: "drums",
    threshold: -40.0,
    ret: 3.0,
    range: RANGE_SHUT_DB,
    flip: false,
    attack: 0.5,
    hold: 20.0,
    release: 100.0,
    ahead: 0,
    high_pass: HIGH_PASS_OFF_HZ,
    low_pass: LOW_PASS_OFF_HZ,
};

/// Every sound, in the order of the `sound` row.
pub const SOUNDS: [Sound; 8] = [
    DRUMS,
    // Hears only the kick's low end, opens 2 ms early so its click stays.
    Sound { name: "kick", threshold: -30.0, ret: 4.0, attack: 0.2, hold: 40.0, release: 120.0, ahead: 2, low_pass: 200.0, ..DRUMS },
    // Keyed on the snare's body and crack, the hi-hat's spill left out.
    Sound { name: "snare", threshold: -28.0, ret: 4.0, attack: 0.2, hold: 30.0, release: 150.0, ahead: 1, high_pass: 150.0, low_pass: 8_000.0, ..DRUMS },
    Sound { name: "toms long", threshold: -35.0, ret: 6.0, attack: 1.0, hold: 80.0, release: 600.0, high_pass: 60.0, low_pass: 4_000.0, ..DRUMS },
    // The eighties: a long hold, then shut at once.
    Sound { name: "big gate", threshold: -36.0, attack: 0.1, hold: 250.0, release: 10.0, ..DRUMS },
    // An expander: 15 dB down between phrases, never silent.
    Sound { name: "vocal soft", threshold: -45.0, ret: 6.0, range: -15.0, attack: 5.0, hold: 50.0, release: 250.0, ..DRUMS },
    Sound { name: "guitar hum", threshold: -50.0, ret: 8.0, range: -24.0, attack: 2.0, hold: 100.0, release: 400.0, high_pass: 120.0, ..DRUMS },
    // Flipped: 12 dB quieter while the key sounds — a ducker.
    Sound { name: "duck", threshold: -30.0, ret: 6.0, range: -12.0, flip: true, attack: 5.0, hold: 30.0, release: 200.0, ..DRUMS },
];

impl Sound {
    /// Every control this sound sets, with its value.
    fn settings(&self) -> [(usize, f32); 10] {
        [
            (PARAM_THRESHOLD, self.threshold),
            (PARAM_RETURN, self.ret),
            (PARAM_RANGE, self.range),
            (PARAM_FLIP, f32::from(u8::from(self.flip))),
            (PARAM_ATTACK, self.attack),
            (PARAM_HOLD, self.hold),
            (PARAM_RELEASE, self.release),
            (PARAM_LOOKAHEAD, self.ahead as f32),
            (PARAM_HIGH_PASS, self.high_pass),
            (PARAM_LOW_PASS, self.low_pass),
        ]
    }
}

/// Write sound `index` into a parameter vector: its row, and every control
/// it sets.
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
