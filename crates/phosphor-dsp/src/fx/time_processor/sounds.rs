//! The sounds: whole settings a player recalls from the `sound` row, named
//! from the effects the original maker listed for its unit.
//!
//! Recalling one writes every control but the input and output gains —
//! gain staging is the player's — and is the front end's job, as the
//! compressor's characters are: setting the `sound` control on the effect
//! itself only records which one it was.

use super::params::*;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    delay: [f32; 2],
    depth: [f32; 2],
    wave: Wave,
    rate: f32,
    sweep_inverted: bool,
    phase_inverted: [bool; 2],
    route: Route,
    feedback: f32,
    spread: f32,
    mix: f32,
}

/// Shorthand for the table: most sounds share most of these.
const BASE: Sound = Sound {
    name: "",
    delay: [7.0, 11.0],
    depth: [15.0, 15.0],
    wave: Wave::Triangle,
    rate: 0.35,
    sweep_inverted: true,
    phase_inverted: [false, false],
    route: Route::Parallel,
    feedback: 0.0,
    spread: 100.0,
    mix: 50.0,
};

/// Every sound, in the order of the `sound` row. The settings are tuned by
/// ear and by measurement; the names are the unit's own list.
pub const SOUNDS: [Sound; 14] = [
    Sound { name: "chorus", ..BASE },
    Sound { name: "double track", delay: [32.0, 41.0], depth: [3.0, 3.0], wave: Wave::Sine, rate: 0.25, ..BASE },
    Sound { name: "triple track", delay: [22.0, 18.0], depth: [3.0, 4.0], wave: Wave::Sine, rate: 0.2, route: Route::Series, spread: 60.0, ..BASE },
    Sound { name: "detune", delay: [15.0, 15.0], depth: [23.0, 23.0], rate: 0.2, ..BASE },
    Sound { name: "flange", delay: [3.0, 3.3], depth: [50.0, 50.0], wave: Wave::Exp, rate: 0.15, sweep_inverted: false, feedback: 40.0, spread: 50.0, ..BASE },
    Sound { name: "neg flange", delay: [3.0, 3.3], depth: [50.0, 50.0], wave: Wave::Exp, rate: 0.15, sweep_inverted: false, phase_inverted: [true, true], feedback: 40.0, spread: 50.0, ..BASE },
    Sound { name: "reso flange", delay: [2.0, 2.0], depth: [55.0, 55.0], wave: Wave::Exp, rate: 0.1, sweep_inverted: true, feedback: 85.0, spread: 100.0, ..BASE },
    Sound { name: "thru-zero", delay: [3.0, 3.0], depth: [0.0, 10.0], rate: 0.1, phase_inverted: [false, true], spread: 0.0, mix: 100.0, ..BASE },
    Sound { name: "jet sweep", delay: [2.0, 2.2], depth: [70.0, 70.0], wave: Wave::Exp, rate: 0.05, sweep_inverted: false, feedback: 60.0, spread: 0.0, ..BASE },
    // Vibrato is pitch alone: both lines together in the middle, nothing
    // dry. The rotary is the spinning horn: two lines apart in time, swept
    // against each other a little deeper and faster, hard left and right,
    // with the dry under them — movement across the field, not just pitch.
    Sound { name: "vibrato", delay: [5.0, 5.0], depth: [2.0, 2.0], wave: Wave::Sine, rate: 5.5, sweep_inverted: false, spread: 0.0, mix: 100.0, ..BASE },
    Sound { name: "rotary", delay: [1.5, 3.0], depth: [4.0, 4.0], wave: Wave::Sine, rate: 6.7, mix: 60.0, ..BASE },
    Sound { name: "doppler", delay: [20.0, 20.0], depth: [60.0, 60.0], wave: Wave::Sine, rate: 0.3, mix: 100.0, ..BASE },
    Sound { name: "complex doppler", delay: [15.0, 25.0], depth: [30.0, 30.0], wave: Wave::Sine, rate: 0.7, route: Route::Cross, feedback: 30.0, mix: 60.0, ..BASE },
    Sound { name: "cardboard tube", delay: [9.0, 13.0], depth: [2.0, 2.0], wave: Wave::Sine, rate: 0.3, route: Route::Series, feedback: 60.0, spread: 30.0, mix: 40.0, ..BASE },
];

impl Sound {
    /// Every control this sound sets, with its value.
    fn settings(&self) -> [(usize, f32); 16] {
        let switch = |on: bool| f32::from(u8::from(on));
        [
            (PARAM_DELAY_A, self.delay[0]),
            (PARAM_DELAY_B, self.delay[1]),
            (PARAM_DEPTH_A, self.depth[0]),
            (PARAM_DEPTH_B, self.depth[1]),
            (PARAM_WAVE, Wave::ALL.iter().position(|&w| w == self.wave).unwrap_or(0) as f32),
            (PARAM_RATE, self.rate),
            (PARAM_SYNC, 0.0),
            (PARAM_DIVISION, natural_param(PARAM_DIVISION).map_or(0.0, |p| p.default)),
            (PARAM_SWEEP_B, switch(self.sweep_inverted)),
            (PARAM_PHASE_A, switch(self.phase_inverted[0])),
            (PARAM_PHASE_B, switch(self.phase_inverted[1])),
            (PARAM_ROUTE, Route::ALL.iter().position(|&r| r == self.route).unwrap_or(0) as f32),
            (PARAM_FEEDBACK, self.feedback),
            (PARAM_BALANCE, 0.0),
            (PARAM_SPREAD, self.spread),
            (PARAM_MIX, self.mix),
        ]
    }
}

/// Write sound `index` into a parameter vector: its row, and every control
/// it sets. The input and output gains are left where they are.
pub fn recall(index: usize, params: &mut [f32]) {
    let Some(sound) = SOUNDS.get(index) else { return };
    if let Some(row) = params.get_mut(PARAM_SOUND) {
        *row = index as f32;
    }
    for (control, value) in sound.settings() {
        if let Some(at) = params.get_mut(control) {
            *at = value;
        }
    }
}

/// Whether the controls are still exactly the sound the `sound` row names —
/// what lets the panel say `chorus` rather than `chorus ·edited`.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    let index = params.get(PARAM_SOUND).map_or(0, |v| v.round().max(0.0) as usize);
    SOUNDS.get(index).is_some_and(|sound| sound.settings().iter().all(|&(control, value)| params.get(control) == Some(&value)))
}
