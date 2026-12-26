//! The synth's own LFOs: a shape, a rate in hertz or locked to the song's
//! tempo, three ways to run, a rise and a smoothing.
//!
//! These live inside the synth and run per note; they are sources on the
//! matrix. The track's `~` LFO is a different thing — one control of the
//! whole track — and is untouched by any of this.
//!
//! # Where in its cycle
//!
//! * **free** — one phase for every voice, read off the song: the song's
//!   beats for a synced rate, its seconds for one in hertz, and, with the
//!   song stopped, the instrument's own count of time. The contract the
//!   track LFOs keep, so an export moves the sound as playback did.
//! * **retrig** — each note starts its own cycle at the phase knob.
//! * **env** — each note runs one cycle and holds at its end.
//!
//! The deterministic shapes are the ones every instrument's LFO pictures
//! draw ([`Wave`]); the two random ones draw a new level each cycle from a
//! hash of the cycle and the note, so a render repeats.

use crate::noise::white_noise;
use crate::synth::Wave;

/// The shapes, in the order of the panel's selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
    SawUp,
    SawDown,
    Square,
    /// A new level every cycle, held for the cycle.
    SampleHold,
    /// A new level every cycle, glided to across it.
    SmoothRandom,
}

impl Shape {
    pub const ALL: [Self; 7] =
        [Self::Sine, Self::Triangle, Self::SawUp, Self::SawDown, Self::Square, Self::SampleHold, Self::SmoothRandom];

    /// The panel's labels, in [`Shape::ALL`]'s order.
    pub const LABELS: [&'static str; 7] = ["sine", "triangle", "saw up", "saw down", "square", "s&h", "smooth"];

    /// The level, −1 to 1, at `phase` (0 to 1) of cycle `cycle`, its random
    /// levels drawn under `seed`.
    #[must_use]
    pub fn level(self, phase: f64, cycle: i64, seed: u64) -> f64 {
        let random = |cycle: i64| white_noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ cycle as u64);
        match self {
            Self::SampleHold => random(cycle),
            Self::SmoothRandom => {
                let (from, to) = (random(cycle), random(cycle + 1));
                from + (to - from) * 0.5 * (1.0 - (std::f64::consts::PI * phase).cos())
            }
            other => other.wave().map_or(0.0, |wave| wave.at(phase, cycle)),
        }
    }

    /// The instruments' picture shape this is, where it is one — the random
    /// pair draw as sample and hold, the kind of thing they do.
    #[must_use]
    pub fn wave(self) -> Option<Wave> {
        Some(match self {
            Self::Sine => Wave::Sine,
            Self::Triangle => Wave::Triangle,
            Self::SawUp => Wave::SawUp,
            Self::SawDown => Wave::SawDown,
            Self::Square => Wave::Square,
            Self::SampleHold | Self::SmoothRandom => return None,
        })
    }
}

/// How an LFO runs; see the module notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Retrig,
    Free,
    Env,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Retrig, Self::Free, Self::Env];
    pub const LABELS: [&'static str; 3] = ["retrig", "free", "env"];
}

/// The synced rates, slowest first: (label, quarter notes a cycle). The
/// track LFO's list exactly, label for label and length for length (a
/// test holds the two together).
pub const DIVISIONS: [(&str, f64); 17] = [
    ("8/1", 32.0),
    ("4/1", 16.0),
    ("2/1", 8.0),
    ("1/1", 4.0),
    ("1/2.", 3.0),
    ("1/2", 2.0),
    ("1/4.", 1.5),
    ("1/2t", 4.0 / 3.0),
    ("1/4", 1.0),
    ("1/8.", 0.75),
    ("1/4t", 2.0 / 3.0),
    ("1/8", 0.5),
    ("1/16.", 0.375),
    ("1/8t", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/16t", 1.0 / 6.0),
    ("1/32", 0.125),
];

/// The division an LFO starts on: a quarter note.
pub const DEFAULT_DIVISION: usize = 8;

/// One LFO's settings in their units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub shape: Shape,
    pub mode: Mode,
    /// The rate when free of the tempo, in hertz.
    pub hz: f64,
    /// Quarter notes a cycle, when synced.
    pub synced: Option<f64>,
    /// Where a cycle starts, 0..1.
    pub phase: f64,
    /// Seconds to fade in from a note's start.
    pub rise: f64,
    /// The smoothing's time constant, in seconds.
    pub smooth: f64,
}

impl Settings {
    /// Cycles a second at `bpm`.
    #[must_use]
    pub fn cycles_per_second(&self, bpm: f64) -> f64 {
        self.synced.map_or(self.hz, |beats| bpm / 60.0 / beats)
    }

    /// Cycles the free mode has run at a moment of the song: `beats` and
    /// `seconds` in, or — stopped — `seconds` of the instrument's own time.
    #[must_use]
    pub fn free_cycles(&self, song: Song) -> f64 {
        let run = match (song.playing, self.synced) {
            (true, Some(beats)) => song.beats / beats,
            (false, Some(_)) | (_, None) => song.seconds * self.cycles_per_second(song.bpm),
        };
        run + self.phase
    }
}

/// The moment of the song a free LFO reads, at a control tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Song {
    pub playing: bool,
    pub bpm: f64,
    /// Quarter notes in, while playing.
    pub beats: f64,
    /// Seconds in while playing; the instrument's own seconds when not.
    pub seconds: f64,
}

/// One note's LFO: how far it has run, how long since its note began, and
/// the smoothing's memory.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lfo {
    /// Cycles since the note began, phase knob included (retrig and env).
    cycles: f64,
    since_note: f64,
    smoothed: f64,
    started: bool,
}

impl Lfo {
    /// A note began: its own cycle from the phase knob.
    pub fn start(&mut self, settings: &Settings) {
        *self = Self { cycles: settings.phase, ..Self::default() };
    }

    /// `seconds` on: the LFO's level then, −1 to 1, for a note whose random
    /// levels are drawn under `seed`. Free, every voice shares one cycle and
    /// so one set of random levels.
    pub fn advance(&mut self, s: &Settings, song: Song, seconds: f64, seed: u64) -> f64 {
        self.since_note += seconds;
        self.cycles += seconds * s.cycles_per_second(song.bpm);
        let (at, seed) = match s.mode {
            Mode::Free => (s.free_cycles(song), 0),
            Mode::Retrig => (self.cycles, seed),
            // One cycle, then its last level held: just short of the end,
            // where the wave has not yet wrapped.
            Mode::Env => (self.cycles.min(s.phase + 1.0 - 1.0e-9), seed),
        };
        let raw = s.shape.level(at.rem_euclid(1.0), at.floor() as i64, seed);
        let rise = if s.rise > 0.0 { (self.since_note / s.rise).min(1.0) } else { 1.0 };
        let target = raw * rise;
        // The smoothing starts settled, so a note's first level is its own.
        if !self.started || s.smooth <= 0.0 {
            self.started = true;
            self.smoothed = target;
        } else {
            self.smoothed += (target - self.smoothed) * (1.0 - (-seconds / s.smooth).exp());
        }
        self.smoothed
    }
}
