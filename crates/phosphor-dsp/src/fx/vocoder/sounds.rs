//! The sounds: whole settings a player recalls from the `sound` row, each
//! drawn from a vocoder that is known for it.
//!
//! Recalling one writes the bands, the voice's times, the tone and the
//! spread — not the gate, which belongs to the room the mic is in, nor the
//! dry voice, the mix and the output, which are the player's gain
//! staging, nor the voice's role, nor the hold, which is a hand on the
//! panel (`f`) rather than a setting. The carrier is written only by a sound
//! whose whole point is a carrier of its own (`robot`, `singing robot`,
//! `whisper`); every other leaves it where it is, so a sound never takes
//! the synth away from the player playing it. Like the compressor's
//! characters, recalling is the front end's job: setting the `sound`
//! control on the effect itself only records which one it was.

use super::super::sound_table;
use super::params::*;

/// One sound's settings, in the controls' own units.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    pub name: &'static str,
    /// One line on what it is and what to play it with.
    pub note: &'static str,
    bands: f32,
    low: f32,
    high: f32,
    width: f32,
    attack: f32,
    release: f32,
    even: f32,
    hiss: f32,
    sibilance: f32,
    sib_gate: bool,
    formant: f32,
    noise: f32,
    spread: f32,
    chorus: f32,
    carrier: Option<Carrier>,
    robot_note: Option<f32>,
}

/// The measured best, which most sounds start from.
const PLAIN: Sound = Sound {
    name: "plain",
    note: "the clearest speech \u{b7} bright saw or square patches work best",
    bands: 20.0,
    low: 100.0,
    high: 8_000.0,
    width: 1.2,
    attack: 1.0,
    release: 15.0,
    even: 60.0,
    hiss: 30.0,
    sibilance: 50.0,
    sib_gate: true,
    formant: 0.0,
    noise: 0.0,
    spread: 50.0,
    chorus: 0.0,
    carrier: None,
    robot_note: None,
};

/// Every sound, in the order of the `sound` row.
pub const SOUNDS: [Sound; 15] = [
    PLAIN,
    // The VP-330 Vocoder Plus: ten high-Q bands 170 Hz–7 kHz, the carrier's
    // harmonics ringing through them, its ensemble, gated consonants.
    Sound {
        name: "choir",
        note: "Roland's 1979 choir \u{b7} play strings or a saw pad",
        bands: 10.0,
        low: 170.0,
        high: 7_000.0,
        width: 0.7,
        attack: 3.0,
        release: 60.0,
        even: 30.0,
        hiss: 0.0,
        sibilance: 60.0,
        chorus: 2.0,
        ..PLAIN
    },
    // The microKORG and MS2000 grid: sixteen bands from 125 Hz to 5 kHz.
    Sound {
        name: "classic 16",
        note: "the 2000s synth vocoder \u{b7} a saw with the filter open",
        bands: 16.0,
        low: 125.0,
        high: 5_000.0,
        width: 0.8,
        attack: 2.0,
        release: 40.0,
        even: 30.0,
        hiss: 20.0,
        sibilance: 40.0,
        ..PLAIN
    },
    // Bode and Moog: third-octave bands to 5 kHz, a millisecond's response,
    // the top passed straight through. Punchy enough for drums.
    Sound {
        name: "crisp",
        note: "fast and punchy \u{b7} try a drum loop as the voice",
        bands: 16.0,
        low: 50.0,
        high: 5_000.0,
        width: 1.0,
        attack: 0.5,
        release: 6.0,
        even: 50.0,
        hiss: 0.0,
        sibilance: 70.0,
        sib_gate: false,
        ..PLAIN
    },
    // The VSM 201's twenty channels smoothed at 20–50 Hz, EMS's slew.
    Sound {
        name: "smooth",
        note: "soft and legato \u{b7} pads and slow singing",
        attack: 5.0,
        release: 120.0,
        even: 70.0,
        hiss: 50.0,
        sibilance: 40.0,
        ..PLAIN
    },
    Sound {
        name: "hi-def",
        note: "32 bands to 10 kHz \u{b7} the most detail, any patch",
        bands: 32.0,
        low: 80.0,
        high: 10_000.0,
        attack: 0.5,
        release: 8.0,
        even: 100.0,
        sibilance: 60.0,
        ..PLAIN
    },
    // Dudley's 250–3000 Hz: the telephone.
    Sound {
        name: "radio",
        note: "a narrow telephone voice \u{b7} any patch",
        bands: 8.0,
        low: 300.0,
        high: 3_000.0,
        width: 1.0,
        attack: 2.0,
        release: 20.0,
        even: 80.0,
        hiss: 0.0,
        sibilance: 0.0,
        spread: 0.0,
        ..PLAIN
    },
    Sound {
        name: "lo-fi",
        note: "eight wide bands \u{b7} gritty, for effect",
        bands: 8.0,
        low: 150.0,
        high: 4_000.0,
        width: 1.5,
        attack: 3.0,
        release: 40.0,
        even: 40.0,
        hiss: 0.0,
        sibilance: 20.0,
        ..PLAIN
    },
    Sound {
        name: "robot",
        note: "a monotone robot on its own note \u{b7} no keys needed",
        width: 1.0,
        attack: 0.5,
        release: 10.0,
        even: 80.0,
        carrier: Some(Carrier::Robot),
        robot_note: Some(48.0),
        ..PLAIN
    },
    Sound {
        name: "singing robot",
        note: "the robot sings your pitch, in tune \u{b7} no keys needed",
        bands: 24.0,
        width: 1.0,
        attack: 1.0,
        release: 12.0,
        even: 80.0,
        carrier: Some(Carrier::Tuned),
        ..PLAIN
    },
    Sound {
        name: "whisper",
        note: "a whisper from noise \u{b7} no keys needed",
        bands: 24.0,
        high: 10_000.0,
        release: 20.0,
        even: 100.0,
        hiss: 0.0,
        sibilance: 70.0,
        carrier: Some(Carrier::Noise),
        ..PLAIN
    },
    Sound { name: "formant up", note: "the voice's formants five semitones up", formant: 5.0, ..PLAIN },
    Sound { name: "formant down", note: "the voice's formants five semitones down", formant: -5.0, ..PLAIN },
    Sound {
        name: "frozen pad",
        note: "hold a vowel (f) and change chords under it",
        width: 0.8,
        attack: 2.0,
        release: 300.0,
        even: 40.0,
        hiss: 0.0,
        sibilance: 0.0,
        chorus: 1.0,
        ..PLAIN
    },
    Sound {
        name: "talk box",
        note: "wide low bands, a mouth on a guitar \u{b7} play a lead",
        bands: 12.0,
        low: 200.0,
        high: 4_000.0,
        width: 1.8,
        attack: 2.0,
        release: 25.0,
        even: 30.0,
        hiss: 0.0,
        sibilance: 30.0,
        spread: 0.0,
        ..PLAIN
    },
];

/// One control and the value a sound gives it.
type Setting = (usize, f32);

impl Sound {
    /// Every control this sound sets, with its value: the carrier and the
    /// robot's note only when the sound has its own.
    fn settings(&self) -> ([Setting; 14], [Option<Setting>; 2]) {
        let switch = |on: bool| f32::from(u8::from(on));
        (
            [
                (PARAM_BANDS, self.bands),
                (PARAM_LOW_HZ, self.low),
                (PARAM_HIGH_HZ, self.high),
                (PARAM_WIDTH, self.width),
                (PARAM_ATTACK_MS, self.attack),
                (PARAM_RELEASE_MS, self.release),
                (PARAM_EVEN, self.even),
                (PARAM_HISS, self.hiss),
                (PARAM_SIBILANCE, self.sibilance),
                (PARAM_SIB_GATE, switch(self.sib_gate)),
                (PARAM_FORMANT, self.formant),
                (PARAM_NOISE, self.noise),
                (PARAM_SPREAD, self.spread),
                (PARAM_CHORUS, self.chorus),
            ],
            [
                self.carrier.map(|c| (PARAM_CARRIER, Carrier::ALL.iter().position(|&a| a == c).unwrap_or(0) as f32)),
                self.robot_note.map(|n| (PARAM_NOTE, n)),
            ],
        )
    }

    /// Whether the sound brings a carrier of its own.
    #[must_use]
    pub fn has_carrier(&self) -> bool {
        self.carrier.is_some()
    }
}

/// Write sound `index` into a parameter vector: its row, and every control
/// it sets.
pub fn recall(index: usize, params: &mut [f32]) {
    if let Some(sound) = SOUNDS.get(index) {
        let (always, own) = sound.settings();
        sound_table::write(params, PARAM_SOUND, index, &always);
        for (control, value) in own.into_iter().flatten() {
            if let Some(at) = params.get_mut(control) {
                *at = value;
            }
        }
    }
}

/// Whether the controls are still exactly the sound the `sound` row names —
/// what lets the panel say `choir` rather than `choir ·edited`.
#[must_use]
pub fn matches_sound(params: &[f32]) -> bool {
    SOUNDS.get(sound_table::chosen(params, PARAM_SOUND)).is_some_and(|sound| {
        let (always, own) = sound.settings();
        sound_table::holds(params, &always) && own.iter().flatten().all(|&(c, v)| params.get(c) == Some(&v))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound recalls to settings the controls can hold, and reads
    /// back as itself; no two are the same.
    #[test]
    fn every_sound_recalls_and_is_its_own() {
        for (index, sound) in SOUNDS.iter().enumerate() {
            let mut params = default_natural_params();
            recall(index, &mut params);
            assert!(matches_sound(&params), "{} does not read back as itself", sound.name);
            for (control, &value) in params.iter().enumerate() {
                assert_eq!(clamp_param(control, value), value, "{}: control {control} out of its travel", sound.name);
            }
            for other in &SOUNDS[index + 1..] {
                let mut theirs = default_natural_params();
                recall(SOUNDS.iter().position(|s| s.name == other.name).unwrap(), &mut theirs);
                assert_ne!(params[1..], theirs[1..], "{} and {} are the same", sound.name, other.name);
            }
            assert!(sound.note.chars().count() <= 60, "{}'s note is too long", sound.name);
        }
    }
}
