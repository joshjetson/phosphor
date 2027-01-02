//! The sounds: whole settings a player recalls from the `sound` row.
//!
//! A sound writes how the correction behaves — speed, flex, humanize, the
//! voice's vibrato, warble, the mix — and leaves the song's side alone:
//! the key, the scale, the tuning and the strip are the song's, and a new
//! sound should not undo the notes a player took out. Two sounds are for
//! other sources and set the range too. Recalling is the front end's job,
//! as every effect's sounds are: setting the row on the effect only
//! records which one it was.

use super::super::sound_table;
use super::params::*;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    speed: f32,
    flex: f32,
    humanize: f32,
    vibrato: f32,
    warble: bool,
    /// The range it is for, when it is for a source of its own.
    range: Option<Range>,
}

/// The factory setting every other sound starts from: a voice corrected
/// quickly enough to land every note, gently enough to keep its vibrato
/// and its scoops — the controls' own defaults.
const NATURAL: Sound = Sound { name: "natural", speed: 25.0, flex: 35.0, humanize: 60.0, vibrato: 0.0, warble: false, range: None };

/// Every sound, in the order of the `sound` row.
pub const SOUNDS: [Sound; 8] = [
    NATURAL,
    // Slower and looser: only the notes well off are moved.
    Sound { name: "gentle", speed: 60.0, flex: 60.0, humanize: 60.0, ..NATURAL },
    // Every note landed, still a voice.
    Sound { name: "tight", speed: 10.0, flex: 0.0, humanize: 10.0, ..NATURAL },
    // The hard-tune sound: instant, the vibrato gone, and a note sung
    // between two flipping between them — the warble, chosen.
    Sound { name: "robot", speed: 0.0, flex: 0.0, humanize: 0.0, warble: true, ..NATURAL },
    // Long notes held straight.
    Sound { name: "steady notes", speed: 20.0, flex: 0.0, humanize: 20.0, vibrato: -60.0, ..NATURAL },
    Sound { name: "wide vibrato", vibrato: 50.0, ..NATURAL },
    // A sax, a violin, a whistle, a lead line.
    Sound { name: "instrument", speed: 40.0, flex: 50.0, humanize: 30.0, range: Some(Range::Instrument), ..NATURAL },
    // A fretless or a sung bass line, landed quickly.
    Sound { name: "bass line", speed: 15.0, flex: 0.0, humanize: 10.0, range: Some(Range::Bass), ..NATURAL },
];

impl Sound {
    /// Every control this sound sets, with its value; the range only where
    /// the sound has one, so the last slot repeats the mix otherwise.
    fn settings(&self) -> [(usize, f32); 7] {
        let range = self.range.map_or((PARAM_MIX, 100.0), |r| (PARAM_RANGE, Range::ALL.iter().position(|&x| x == r).unwrap_or(0) as f32));
        [
            (PARAM_SPEED, self.speed),
            (PARAM_FLEX, self.flex),
            (PARAM_HUMANIZE, self.humanize),
            (PARAM_VIBRATO, self.vibrato),
            (PARAM_WARBLE, f32::from(u8::from(self.warble))),
            (PARAM_MIX, 100.0),
            range,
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
/// what lets the panel say `natural` rather than `natural ·edited`.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    SOUNDS.get(sound_table::chosen(params, PARAM_SOUND)).is_some_and(|sound| sound_table::holds(params, &sound.settings()))
}
