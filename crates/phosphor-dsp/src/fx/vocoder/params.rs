//! The controls, in the units a session stores: decibels, milliseconds,
//! hertz, semitones, percent, a note, and places in a list for the
//! switches.

use super::super::tape::NaturalParam;

// In the front panel's reading order — the sound and the carrier, then
// the voice, the bands, the tone and the output, each box's knobs before
// its switches — so j and k walk the panel the way the eye does.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_CARRIER: usize = 1;
pub const PARAM_GATE_DB: usize = 2;
pub const PARAM_ATTACK_MS: usize = 3;
pub const PARAM_RELEASE_MS: usize = 4;
pub const PARAM_HOLD: usize = 5;
pub const PARAM_VOICE: usize = 6;
pub const PARAM_BANDS: usize = 7;
pub const PARAM_LOW_HZ: usize = 8;
pub const PARAM_HIGH_HZ: usize = 9;
pub const PARAM_WIDTH: usize = 10;
pub const PARAM_FORMANT: usize = 11;
pub const PARAM_EVEN: usize = 12;
pub const PARAM_NOISE: usize = 13;
pub const PARAM_HISS: usize = 14;
pub const PARAM_SIBILANCE: usize = 15;
pub const PARAM_SIB_GATE: usize = 16;
pub const PARAM_NOTE: usize = 17;
pub const PARAM_SPREAD: usize = 18;
pub const PARAM_CHORUS: usize = 19;
pub const PARAM_VOICE_DB: usize = 20;
pub const PARAM_MIX: usize = 21;
pub const PARAM_OUT_DB: usize = 22;

/// How many controls the vocoder has.
pub const PARAM_COUNT: usize = 23;

/// The band counts the `bands` control steps through: ten for the
/// VP-330's ten, sixteen for the Korgs' and the Moog's. More than 32
/// starts resolving single harmonics of a voice and is for effect, not
/// clarity. The control stores the count itself, not a place in this list.
pub const BAND_COUNTS: [usize; 9] = [4, 8, 10, 12, 16, 20, 24, 32, 40];

/// The most bands there are: every per-band array is this long.
pub const MAX_BANDS: usize = 40;

/// Where `bands` starts: twenty, the measured best for speech.
const BANDS_DEFAULT: f32 = 20.0;

/// The robot's lowest and highest note, C1 and C5, and where it starts:
/// C3. Middle C is C4 everywhere in the house.
pub const NOTE_LOWEST: f32 = 24.0;
pub const NOTE_HIGHEST: f32 = 72.0;
const NOTE_DEFAULT: f32 = 48.0;

/// The `voicdb` value that means the dry voice is off.
pub const VOICE_OFF_DB: f32 = -60.0;

/// Where the sound comes from that the voice shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// The track's own sound — on a synth track, the synth — or, on a
    /// track whose own sound is the voice, the key.
    Track,
    /// White noise: the whisper.
    Noise,
    /// A band-limited saw and a little narrow pulse on the `note`: the
    /// monotone robot.
    Robot,
    /// The robot following the voice's own pitch.
    Follow,
    /// The robot following the voice's pitch, snapped to the nearest
    /// semitone: the sung robot.
    Tuned,
}

impl Carrier {
    pub const ALL: [Self; 5] = [Self::Track, Self::Noise, Self::Robot, Self::Follow, Self::Tuned];
    pub const LABELS: [&'static str; 5] = ["track", "noise", "robot", "follow", "tuned"];

    /// Whether the vocoder makes this carrier itself.
    #[must_use]
    pub fn is_built_in(self) -> bool {
        self != Self::Track
    }
}

/// Where the voice comes from: the slot's key (a mic track keying a synth
/// track's vocoder), or the track's own sound (a vocoder on the mic's own
/// track). Set by the track's kind when the slot is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Key,
    Track,
}

impl Role {
    pub const ALL: [Self; 2] = [Self::Key, Self::Track];
    pub const LABELS: [&'static str; 2] = ["key", "track"];
}

/// The table every other view of the parameters is generated from. The
/// defaults are the measured best for speech. Every name fits the six
/// columns a panel row gives it before the value.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "carr", unit: "", min: 0.0, max: (Carrier::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "gate", unit: "dB", min: -80.0, max: -20.0, default: -55.0 },
    NaturalParam { name: "attack", unit: "ms", min: 0.1, max: 50.0, default: 1.0 },
    NaturalParam { name: "releas", unit: "ms", min: 2.0, max: 1000.0, default: 15.0 },
    NaturalParam { name: "hold", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "voice", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "bands", unit: "", min: 4.0, max: MAX_BANDS as f32, default: BANDS_DEFAULT },
    NaturalParam { name: "low", unit: "Hz", min: 50.0, max: 500.0, default: 100.0 },
    NaturalParam { name: "high", unit: "Hz", min: 2_000.0, max: 12_000.0, default: 8_000.0 },
    NaturalParam { name: "width", unit: "\u{d7}", min: 0.5, max: 2.0, default: 1.2 },
    NaturalParam { name: "formnt", unit: "st", min: -12.0, max: 12.0, default: 0.0 },
    NaturalParam { name: "even", unit: "%", min: 0.0, max: 100.0, default: 60.0 },
    NaturalParam { name: "noise", unit: "%", min: 0.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "hiss", unit: "%", min: 0.0, max: 100.0, default: 30.0 },
    NaturalParam { name: "sibil", unit: "%", min: 0.0, max: 100.0, default: 50.0 },
    NaturalParam { name: "sgate", unit: "", min: 0.0, max: 1.0, default: 1.0 },
    NaturalParam { name: "note", unit: "", min: NOTE_LOWEST, max: NOTE_HIGHEST, default: NOTE_DEFAULT },
    NaturalParam { name: "spread", unit: "%", min: 0.0, max: 100.0, default: 50.0 },
    NaturalParam { name: "chorus", unit: "", min: 0.0, max: 2.0, default: 0.0 },
    NaturalParam { name: "voicdb", unit: "dB", min: VOICE_OFF_DB, max: 0.0, default: VOICE_OFF_DB },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
    NaturalParam { name: "out", unit: "dB", min: -24.0, max: 24.0, default: 0.0 },
];

/// What control `index` is, or `None` past the end of the space.
#[must_use]
pub fn natural_param(index: usize) -> Option<NaturalParam> {
    PARAMS.get(index).copied()
}

/// The factory settings as a flat natural-unit vector.
#[must_use]
pub fn default_natural_params() -> [f32; PARAM_COUNT] {
    PARAMS.map(|p| p.default)
}

/// A value for control `index` inside its travel; a NaN is its default.
#[must_use]
pub fn clamp_param(index: usize, value: f32) -> f32 {
    let Some(info) = natural_param(index) else { return value };
    if value.is_nan() {
        return info.default;
    }
    let value = value.clamp(info.min, info.max);
    match index {
        PARAM_BANDS => nearest_count(value) as f32,
        PARAM_NOTE => value,
        // The lists and switches hold whole places.
        _ if info.unit.is_empty() => value.round(),
        _ => value,
    }
}

/// The band count in [`BAND_COUNTS`] nearest `value`.
fn nearest_count(value: f32) -> usize {
    BAND_COUNTS.iter().copied().min_by(|&a, &b| (a as f32 - value).abs().total_cmp(&(b as f32 - value).abs())).unwrap_or(20)
}

/// The next band count from `count` in the direction of `delta`.
#[must_use]
pub fn step_count(count: f32, delta: i32) -> f32 {
    let here = BAND_COUNTS.iter().position(|&c| c == nearest_count(count)).unwrap_or(0) as i32;
    BAND_COUNTS[(here + delta.signum()).clamp(0, BAND_COUNTS.len() as i32 - 1) as usize] as f32
}

/// A switch or a list's position, from its stored value.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn carrier_of(params: &[f32]) -> Carrier {
    Carrier::ALL[position(params, PARAM_CARRIER, Carrier::ALL.len())]
}

#[must_use]
pub fn role_of(params: &[f32]) -> Role {
    Role::ALL[position(params, PARAM_VOICE, Role::ALL.len())]
}

#[must_use]
pub fn bands_of(params: &[f32]) -> usize {
    nearest_count(params.get(PARAM_BANDS).copied().unwrap_or(BANDS_DEFAULT))
}

/// The chorus: 0 off, 1 and 2 the two ensembles.
#[must_use]
pub fn chorus_of(params: &[f32]) -> usize {
    position(params, PARAM_CHORUS, 3)
}

/// Whether a two-way switch is on (its right-hand position).
#[must_use]
pub fn is_on(params: &[f32], index: usize) -> bool {
    position(params, index, 2) == 1
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_CARRIER => Carrier::LABELS[at(Carrier::ALL.len())],
        PARAM_VOICE => Role::LABELS[at(Role::ALL.len())],
        PARAM_CHORUS => ["off", "1", "2"][at(3)],
        PARAM_HOLD | PARAM_SIB_GATE => ["off", "on"][at(2)],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the note only
/// tunes the robot, and the carrier gate is always open on a carrier the
/// vocoder makes itself. The panel greys what this refuses.
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_NOTE => carrier_of(params) == Carrier::Robot,
        PARAM_SIB_GATE => !carrier_of(params).is_built_in(),
        _ => true,
    }
}
