//! The sounds: whole settings a player recalls from the `sound` row.
//!
//! Recalling one writes every control, the mode and the mix included — a
//! doubler is half dry, an octave down is all wet — and is the front end's
//! job, as the time processor's sounds are: setting the `sound` control on
//! the effect itself only records which one it was. A recall glides at the
//! new sound's own glide, which is what makes `slow dive` dive.

use super::super::sound_table;
use super::params::*;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    mode: Mode,
    semi: f32,
    cents: f32,
    glide: f32,
    keep_formants: bool,
    feedback: f32,
    delay: f32,
    detune: f32,
    mix: f32,
}

/// The factory setting every other sound starts from: no shift, all wet.
const PLAIN: Sound = Sound {
    name: "plain",
    mode: Mode::Tape,
    semi: 0.0,
    cents: 0.0,
    glide: 30.0,
    keep_formants: false,
    feedback: 0.0,
    delay: 0.0,
    detune: 0.0,
    mix: 100.0,
};

/// Every sound, in the order of the `sound` row. The first is the factory
/// setting, so a fresh slot reads `plain`.
pub const SOUNDS: [Sound; 12] = [
    PLAIN,
    // A whole track or mix into the next key up or down.
    Sound { name: "key up", semi: 1.0, ..PLAIN },
    Sound { name: "key down", semi: -1.0, ..PLAIN },
    Sound { name: "octave dn", semi: -12.0, ..PLAIN },
    // The octave under the source, beside it.
    Sound { name: "sub", semi: -12.0, mix: 50.0, ..PLAIN },
    Sound { name: "fifth up", semi: 7.0, mix: 40.0, ..PLAIN },
    Sound { name: "chipmunk", semi: 12.0, ..PLAIN },
    Sound { name: "giant", semi: -5.0, ..PLAIN },
    // A hand slowing the reels: the recall itself dives.
    Sound { name: "slow dive", semi: -12.0, glide: 2000.0, ..PLAIN },
    // The micro-pitch widener: a few cents either side, a short delay, the
    // source in the middle.
    Sound { name: "doubler", mode: Mode::Harmonizer, delay: 12.0, detune: 8.0, mix: 50.0, ..PLAIN },
    // Fed back through itself, each pass a semitone lower: the endlessly
    // falling snare.
    Sound { name: "falling", mode: Mode::Harmonizer, semi: -1.0, feedback: 70.0, delay: 60.0, mix: 50.0, ..PLAIN },
    Sound { name: "keep voice", mode: Mode::Clean, semi: 3.0, keep_formants: true, ..PLAIN },
];

impl Sound {
    /// Every control this sound sets, with its value.
    fn settings(&self) -> [(usize, f32); 9] {
        [
            (PARAM_MODE, Mode::ALL.iter().position(|&m| m == self.mode).unwrap_or(0) as f32),
            (PARAM_SEMI, self.semi),
            (PARAM_CENTS, self.cents),
            (PARAM_GLIDE, self.glide),
            (PARAM_FORMANT, f32::from(u8::from(self.keep_formants))),
            (PARAM_FEEDBACK, self.feedback),
            (PARAM_DELAY, self.delay),
            (PARAM_DETUNE, self.detune),
            (PARAM_MIX, self.mix),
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

/// Whether the controls are still exactly the sound the `sound` row names —
/// what lets the panel say `plain` rather than `plain ·edited`.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    SOUNDS.get(sound_table::chosen(params, PARAM_SOUND)).is_some_and(|sound| sound_table::holds(params, &sound.settings()))
}
