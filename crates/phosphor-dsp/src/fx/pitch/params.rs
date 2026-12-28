//! The controls, in the units a session stores: semitones, cents,
//! milliseconds, percent, and positions in a list for the switches.

use super::super::tape::NaturalParam;

// In the front panel's reading order — the sound, the mode, the pitch, then
// the harmonizer's three and the output — so j and k walk the panel the way
// the eye does.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_MODE: usize = 1;
pub const PARAM_SEMI: usize = 2;
pub const PARAM_CENTS: usize = 3;
pub const PARAM_GLIDE: usize = 4;
pub const PARAM_FORMANT: usize = 5;
pub const PARAM_FEEDBACK: usize = 6;
pub const PARAM_DELAY: usize = 7;
pub const PARAM_DETUNE: usize = 8;
pub const PARAM_MIX: usize = 9;

/// How many controls the pitch shifter has.
pub const PARAM_COUNT: usize = 10;

/// The furthest the semitones reach either way: an octave, the range of
/// the first harmonizer and of most shifters since.
pub const SEMI_RANGE: f32 = 12.0;
/// The cents' reach either way: a whole semitone, so the two together
/// reach any pitch between thirteen semitones down and thirteen up.
pub const CENTS_RANGE: f32 = 100.0;
/// The quickest glide: the house's own smoothing time, the floor every
/// control already arrives through. The knob reads it rather than zero.
pub const GLIDE_FLOOR_MS: f32 = 15.0;
/// The harmonizer's longest delay, in milliseconds.
pub const DELAY_MAX_MS: f32 = 100.0;
/// The widest the harmonizer's detuned pair spreads either way, in cents:
/// the classic micro-pitch widener's range.
pub const DETUNE_MAX_CENTS: f32 = 50.0;

/// The table every other view of the parameters is generated from. The
/// defaults are transparent — no shift, all wet — so a slot that has just
/// been added is the input, a little late, until a knob moves. Every name
/// fits the six columns a panel row gives it before the value.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "mode", unit: "", min: 0.0, max: (Mode::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "semi", unit: "st", min: -SEMI_RANGE, max: SEMI_RANGE, default: 0.0 },
    NaturalParam { name: "cents", unit: "c", min: -CENTS_RANGE, max: CENTS_RANGE, default: 0.0 },
    NaturalParam { name: "glide", unit: "ms", min: GLIDE_FLOOR_MS, max: 2000.0, default: 30.0 },
    NaturalParam { name: "formnt", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "feedbk", unit: "%", min: 0.0, max: 95.0, default: 0.0 },
    NaturalParam { name: "delay", unit: "ms", min: 0.0, max: DELAY_MAX_MS, default: 0.0 },
    NaturalParam { name: "detune", unit: "c", min: 0.0, max: DETUNE_MAX_CENTS, default: 0.0 },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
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

/// How the pitch is moved: three engines in one effect, each the right
/// tool for one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Varispeed made usable as an insert: the signal is resampled, so the
    /// pitch is exact and the formants move with it as on tape, and the
    /// length is put back by long splices joined where the waveform already
    /// matches. No spectrum, so no phasiness and no smear.
    Tape,
    /// The studio harmonizer: a swept delay line with short splices, each
    /// landed where the waveform matches — the de-glitched design that
    /// followed the 1975 original's blind splices — plus feedback, a
    /// musical delay and a detuned pair either side.
    Harmonizer,
    /// For the hardest material: a spectral stretch, then the same exact
    /// resampling, with the formants followed or kept.
    Clean,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Tape, Self::Harmonizer, Self::Clean];
    pub const LABELS: [&'static str; 3] = ["tape", "harmonizer", "clean"];

    /// Whether this mode runs the splice engine (the other runs the
    /// spectral one).
    #[must_use]
    pub fn splices(self) -> bool {
        self != Self::Clean
    }
}

/// A switch or a list's position, from its stored value.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn mode_of(params: &[f32]) -> Mode {
    Mode::ALL[position(params, PARAM_MODE, Mode::ALL.len())]
}

/// Whether clean mode keeps the formants where they were rather than
/// moving them with the pitch.
#[must_use]
pub fn keeps_formants(params: &[f32]) -> bool {
    position(params, PARAM_FORMANT, 2) == 1
}

/// The whole shift in semitones: the semitones and the cents together.
#[must_use]
pub fn shift_of(params: &[f32]) -> f64 {
    let at = |index: usize| f64::from(params.get(index).copied().unwrap_or(0.0));
    at(PARAM_SEMI) + at(PARAM_CENTS) / 100.0
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_MODE => Mode::LABELS[at(Mode::ALL.len())],
        PARAM_FORMANT => ["follow", "keep"][at(2)],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the formant switch is
/// clean mode's, and the feedback, delay and detune are the harmonizer's.
/// The panel greys what this refuses and the keys refuse to move it.
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_FORMANT => mode_of(params) == Mode::Clean,
        PARAM_FEEDBACK | PARAM_DELAY | PARAM_DETUNE => mode_of(params) == Mode::Harmonizer,
        _ => true,
    }
}
