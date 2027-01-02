//! Tune's controls, in the units a session stores: milliseconds, percent,
//! hertz, and places in a list for the switches — then the note strip,
//! one control a pitch class.

use super::super::tape::NaturalParam;

// In the panel's reading order: the sound, where the notes come from, the
// four that shape the correction, the voice's own vibrato, then the
// tuning, the range and the output; the strip last.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_KEY: usize = 1;
pub const PARAM_SCALE: usize = 2;
pub const PARAM_SPEED: usize = 3;
pub const PARAM_FLEX: usize = 4;
pub const PARAM_HUMANIZE: usize = 5;
pub const PARAM_VIBRATO: usize = 6;
pub const PARAM_WARBLE: usize = 7;
pub const PARAM_REFERENCE: usize = 8;
pub const PARAM_RANGE: usize = 9;
pub const PARAM_MIX: usize = 10;
/// The first of the strip's twelve, C.
pub const PARAM_NOTE_C: usize = 11;
/// One past the strip's last, B.
pub const STRIP_END: usize = PARAM_NOTE_C + 12;
/// Where played notes come from — none, the keyboard, a track — and what
/// happens while none is held: after the strip, so a song saved before
/// they were keeps every control where it was.
pub const PARAM_FROM: usize = STRIP_END;
pub const PARAM_NO_NOTE: usize = STRIP_END + 1;

/// How many controls Tune has: eleven knobs and switches, twelve notes,
/// and the two for played notes.
pub const PARAM_COUNT: usize = STRIP_END + 2;

/// The slowest speed: 400 ms, where a correction is heard only on long
/// notes, as the studio units' slowest retune is.
pub const SPEED_MAX_MS: f32 = 400.0;

/// What one note of the strip does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteRule {
    /// Whatever the key or the chord says.
    Follow,
    /// Always a note to correct to, whatever the key says.
    On,
    /// A note the voice may sing freely: sung nearest it, nothing is
    /// corrected.
    Bypass,
    /// Never a note to correct to: the next nearest is taken.
    Remove,
}

impl NoteRule {
    pub const ALL: [Self; 4] = [Self::Follow, Self::On, Self::Bypass, Self::Remove];
    pub const LABELS: [&'static str; 4] = ["follow", "on", "bypass", "remove"];
}

/// Where a voice is heard, and so how low the detector listens and how
/// late the correction is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    HighVoice,
    LowVoice,
    Instrument,
    Bass,
}

impl Range {
    pub const ALL: [Self; 4] = [Self::HighVoice, Self::LowVoice, Self::Instrument, Self::Bass];
    pub const LABELS: [&'static str; 4] = ["high voice", "low voice", "instrument", "bass"];

    /// The lowest and highest pitch heard, hertz: the studio units' input
    /// types, a soprano to a bass guitar.
    #[must_use]
    pub const fn hertz(self) -> (f64, f64) {
        match self {
            Self::HighVoice => (120.0, 1_200.0),
            Self::LowVoice => (60.0, 600.0),
            Self::Instrument => (80.0, 2_000.0),
            Self::Bass => (40.0, 400.0),
        }
    }
}

const fn note(name: &'static str) -> NaturalParam {
    NaturalParam { name, unit: "", min: 0.0, max: 3.0, default: 0.0 }
}

/// The table every other view of the parameters is generated from. The
/// defaults are the `natural` sound, following the song: drop it on and it
/// corrects to the chord track, or the key, or every note where the song
/// has neither. Every name fits the six columns a panel row gives it.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    // 0 follows the song; 1 to 12 is a key of its own, C to B.
    NaturalParam { name: "key", unit: "", min: 0.0, max: 12.0, default: 0.0 },
    // 0 is every note; 1 onwards the song key's scales, in their order.
    NaturalParam { name: "scale", unit: "", min: 0.0, max: 12.0, default: 1.0 },
    NaturalParam { name: "speed", unit: "ms", min: 0.0, max: SPEED_MAX_MS, default: 25.0 },
    NaturalParam { name: "flex", unit: "%", min: 0.0, max: 100.0, default: 35.0 },
    NaturalParam { name: "human", unit: "%", min: 0.0, max: 100.0, default: 60.0 },
    NaturalParam { name: "vib", unit: "%", min: -100.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "warble", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "ref A", unit: "Hz", min: 415.0, max: 465.0, default: 440.0 },
    NaturalParam { name: "range", unit: "", min: 0.0, max: (Range::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
    note("C"),
    note("C#"),
    note("D"),
    note("D#"),
    note("E"),
    note("F"),
    note("F#"),
    note("G"),
    note("G#"),
    note("A"),
    note("A#"),
    note("B"),
    NaturalParam { name: "from", unit: "", min: 0.0, max: (Played::ALL.len() - 1) as f32, default: 0.0 },
    // A rest, in the musician's word: what the voice does between notes.
    NaturalParam { name: "rest", unit: "", min: 0.0, max: (NoNote::ALL.len() - 1) as f32, default: 0.0 },
];

/// Where played notes come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Played {
    /// None: it follows the song, or its own key.
    Off,
    /// The keys played live while its track is the one the keyboard
    /// reaches — on an instrument's track, that track's own notes too.
    Keyboard,
    /// The track its slot's key names, a melody held on it.
    Track,
}

impl Played {
    pub const ALL: [Self; 3] = [Self::Off, Self::Keyboard, Self::Track];
    pub const LABELS: [&'static str; 3] = ["off", "keyboard", "a track"];
}

/// What the voice does while played notes are asked for and none is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoNote {
    /// Through untouched, as the studio units do.
    Pass,
    /// Corrected to the key and the chords, as with no notes at all.
    Key,
}

impl NoNote {
    pub const ALL: [Self; 2] = [Self::Pass, Self::Key];
    pub const LABELS: [&'static str; 2] = ["pass", "key"];
}

#[must_use]
pub fn played_of(params: &[f32]) -> Played {
    Played::ALL[position(params, PARAM_FROM, Played::ALL.len())]
}

#[must_use]
pub fn no_note_of(params: &[f32]) -> NoNote {
    NoNote::ALL[position(params, PARAM_NO_NOTE, NoNote::ALL.len())]
}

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

/// A switch or a list's position, from its stored value.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn range_of(params: &[f32]) -> Range {
    Range::ALL[position(params, PARAM_RANGE, Range::ALL.len())]
}

/// The key Tune holds to of its own, as a tonic pitch class, or `None`
/// while it follows the song.
#[must_use]
pub fn fixed_key(params: &[f32]) -> Option<u8> {
    let key = position(params, PARAM_KEY, 13);
    (key > 0).then(|| (key - 1) as u8)
}

/// The scale a fixed key uses: `None` for every note, else a place in the
/// song key's list of scales.
#[must_use]
pub fn fixed_scale(params: &[f32]) -> Option<usize> {
    position(params, PARAM_SCALE, 13).checked_sub(1)
}

/// What the strip says of pitch class `class`.
#[must_use]
pub fn note_rule(params: &[f32], class: usize) -> NoteRule {
    NoteRule::ALL[position(params, PARAM_NOTE_C + class % 12, NoteRule::ALL.len())]
}

/// The strip as three masks of pitch classes: forced on, bypassed,
/// removed.
#[must_use]
pub fn strip_masks(params: &[f32]) -> (u16, u16, u16) {
    let mut masks = (0u16, 0u16, 0u16);
    for class in 0..12 {
        match note_rule(params, class) {
            NoteRule::Follow => {}
            NoteRule::On => masks.0 |= 1 << class,
            NoteRule::Bypass => masks.1 |= 1 << class,
            NoteRule::Remove => masks.2 |= 1 << class,
        }
    }
    masks
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_WARBLE => ["off", "on"][at(2)],
        PARAM_RANGE => Range::LABELS[at(Range::ALL.len())],
        i if (PARAM_NOTE_C..STRIP_END).contains(&i) => NoteRule::LABELS[at(NoteRule::ALL.len())],
        PARAM_FROM => Played::LABELS[at(Played::ALL.len())],
        PARAM_NO_NOTE => NoNote::LABELS[at(NoNote::ALL.len())],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the scale is a
/// fixed key's — following the song, the song says the scale. The panel
/// greys what this refuses and the keys refuse to move it.
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_SCALE => fixed_key(params).is_some(),
        PARAM_NO_NOTE => played_of(params) != Played::Off,
        _ => true,
    }
}
