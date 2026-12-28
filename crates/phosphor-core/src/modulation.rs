//! LFOs: a control that moves by itself.
//!
//! An LFO sits on one control of a track — a synth's cutoff, an effect's
//! mix, the track's pan — and swings it either side of where the knob is.
//! Everything here is the arithmetic of that swing and nothing else: what
//! shape it has, where in its cycle it is at a given moment of the song, and
//! how far along the control's own travel that puts the control. The engine
//! asks it once a block (see the mixer's `lfo` stage); the screen asks it to
//! draw the knob.
//!
//! **Where it is comes from the song, never from a clock.** While the song
//! plays, an LFO's place in its cycle is a function of the song tick alone
//! (or of the song's seconds, for a rate in hertz), and sample and hold
//! draws its steps from a hash of a saved seed and the cycle's number — the
//! same "not random" contract chance keeps. So an export, a freeze and two
//! renders of the same song all move every control the way playback did.
//! Stopped, an LFO free-runs on the engine's own count of frames, so a
//! player shaping one with the song stopped still hears it move.
//!
//! **The swing is in knob space.** A control is moved along its own travel —
//! the position a knob would show, 0 to 1 — and that position is turned back
//! into the control's value through its taper. A cutoff whose knob is in
//! octaves wobbles in octaves; a fader in decibels wobbles in decibels.

use crate::fx::ReturnSlot;
use crate::transport::Transport;

/// The most LFOs one track carries. A fixed number, so the engine's room for
/// them is made when the track is and never grows.
pub const MAX_LFOS: usize = 8;

/// The slowest and the fastest a free (unsynced) LFO runs, in hertz. The top
/// is where a once-a-block update stops being a wobble and starts being a
/// staircase.
pub const MIN_HZ: f32 = 0.05;
pub const MAX_HZ: f32 = 20.0;

// ── What an LFO moves ──

/// The control an LFO turns, on the track that carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    /// Control `n` of the track's instrument panel — a built-in's or a
    /// plugin's, by its place on the panel.
    Instrument(usize),
    /// Control `param` of the effect in insert `slot`.
    Effect { slot: usize, param: usize },
    Volume,
    Pan,
    Send(ReturnSlot),
}

/// A change to the order of a track's inserts, which an LFO on one of them
/// has to follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainEdit {
    /// An effect went in at this slot; the ones from here on moved down.
    Insert(usize),
    /// The effect at this slot came out; the ones after it moved up.
    Remove(usize),
    /// The effect at `from` was taken out and put back at `to`.
    Move { from: usize, to: usize },
}

impl Target {
    /// Where this target is after `edit`: the same control of the same
    /// effect, wherever that effect now sits, or `None` when the effect it
    /// was on has gone. Every other target is untouched.
    ///
    /// The one rule both sides of the program follow — the engine as it
    /// applies the edit, the screen as it makes it — so the two can never
    /// disagree about which effect an LFO is on.
    #[must_use]
    pub fn after(self, edit: ChainEdit) -> Option<Self> {
        let Self::Effect { slot, param } = self else { return Some(self) };
        let slot = match edit {
            ChainEdit::Insert(at) => slot + usize::from(slot >= at),
            ChainEdit::Remove(at) if slot == at => return None,
            ChainEdit::Remove(at) => slot - usize::from(slot > at),
            ChainEdit::Move { from, to } if slot == from => to,
            ChainEdit::Move { from, to } => {
                // Out of `from`, then in at `to`: the slots between close
                // up behind it and open in front of it.
                let out = slot - usize::from(slot > from);
                out + usize::from(out >= to)
            }
        };
        Some(Self::Effect { slot, param })
    }

    /// Whether this control is the track's own strip — its fader, pan or a
    /// send — which keeps playing on a frozen track.
    #[must_use]
    pub fn is_strip(self) -> bool {
        matches!(self, Self::Volume | Self::Pan | Self::Send(_))
    }

    /// Whether this is a control of the track's instrument.
    #[must_use]
    pub fn is_instrument(self) -> bool {
        matches!(self, Self::Instrument(_))
    }

    /// Whether this is a control of one of the track's inserts.
    #[must_use]
    pub fn is_effect(self) -> bool {
        matches!(self, Self::Effect { .. })
    }
}

// ── The shape ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Sine,
    Triangle,
    SawUp,
    SawDown,
    Square,
    /// Sample and hold: a new level each cycle, held for the cycle.
    SampleHold,
}

impl Shape {
    pub const ALL: [Self; 6] = [Self::Sine, Self::Triangle, Self::SawUp, Self::SawDown, Self::Square, Self::SampleHold];

    /// The word it is saved under.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Sine => "sine",
            Self::Triangle => "triangle",
            Self::SawUp => "saw-up",
            Self::SawDown => "saw-down",
            Self::Square => "square",
            Self::SampleHold => "s&h",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// What the panel calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "sine",
            Self::Triangle => "triangle",
            Self::SawUp => "saw up",
            Self::SawDown => "saw down",
            Self::Square => "square",
            Self::SampleHold => "s&h",
        }
    }

    /// The level, −1 to 1, at `phase` (0 to 1) of cycle number `cycle`.
    /// Every shape but the saws starts its cycle at the middle, heading up,
    /// so an LFO with no phase offset starts where the knob is.
    #[must_use]
    pub fn level(self, phase: f64, cycle: i64, seed: u32) -> f32 {
        let p = phase.rem_euclid(1.0);
        let level = match self {
            Self::Sine => (std::f64::consts::TAU * p).sin(),
            Self::Triangle => {
                if p < 0.25 {
                    4.0 * p
                } else if p < 0.75 {
                    2.0 - 4.0 * p
                } else {
                    4.0 * p - 4.0
                }
            }
            Self::SawUp => 2.0 * p - 1.0,
            Self::SawDown => 1.0 - 2.0 * p,
            Self::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::SampleHold => {
                let h = crate::chance::splitmix64(crate::chance::splitmix64(u64::from(seed)) ^ cycle as u64);
                // The top 53 bits, as a fraction, spread over −1..1.
                (h >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
            }
        };
        level as f32
    }
}

// ── The rate ──

/// A synced rate: one of [`DIVISIONS`], by its place in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Division(u8);

/// Every synced rate, slowest first, as (label, ticks per cycle).
///
/// Whole notes rather than bars at the top: a cycle's length is a fixed
/// number of ticks so its phase can be read off the tick, and a "bar" that
/// stayed four beats long in 6/8 would be a small lie on the screen.
const DIVISIONS: [(&str, i64); 17] = {
    const Q: i64 = Transport::PPQ;
    [
        ("8/1", 32 * Q),
        ("4/1", 16 * Q),
        ("2/1", 8 * Q),
        ("1/1", 4 * Q),
        ("1/2.", 3 * Q),
        ("1/2", 2 * Q),
        ("1/4.", 3 * Q / 2),
        ("1/2t", 4 * Q / 3),
        ("1/4", Q),
        ("1/8.", 3 * Q / 4),
        ("1/4t", 2 * Q / 3),
        ("1/8", Q / 2),
        ("1/16.", 3 * Q / 8),
        ("1/8t", Q / 3),
        ("1/16", Q / 4),
        ("1/16t", Q / 6),
        ("1/32", Q / 8),
    ]
};

impl Division {
    /// One cycle a whole note: the rate an LFO starts at.
    pub const DEFAULT: Self = Self(3);

    #[must_use]
    pub fn ticks(self) -> i64 {
        DIVISIONS[usize::from(self.0)].1
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        DIVISIONS[usize::from(self.0)].0
    }

    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        DIVISIONS.iter().position(|(l, _)| *l == label).map(|i| Self(i as u8))
    }

    /// `steps` along the list: up is faster.
    #[must_use]
    pub fn step(self, steps: i32) -> Self {
        let at = (i32::from(self.0) + steps).clamp(0, DIVISIONS.len() as i32 - 1);
        Self(at as u8)
    }

    /// The next straight value (no dot, no triplet) faster (`up`) or slower,
    /// so a big jump never lands on a dotted or a triplet rate.
    #[must_use]
    pub fn stride(self, up: bool) -> Self {
        let straight = |d: &Self| !d.label().ends_with(['.', 't']);
        let mut at = self;
        loop {
            let next = at.step(if up { 1 } else { -1 });
            if next == at {
                return at;
            }
            at = next;
            if straight(&at) {
                return at;
            }
        }
    }
}

/// A moment, as an LFO reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    /// The song is playing: this tick of it, which is this many seconds in.
    Song { tick: f64, seconds: f64 },
    /// The song is stopped: this many seconds since the engine began
    /// counting, at this tempo.
    Free { seconds: f64, bpm: f64 },
}

// ── An LFO ──

/// One LFO's settings: everything that is saved, copied and undone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lfo {
    pub target: Target,
    pub shape: Shape,
    /// Synced to the song (the division) or free (the hertz). Each keeps
    /// its own value, so flipping back finds the one that was there.
    pub sync: bool,
    pub division: Division,
    pub hz: f32,
    /// How far either side of the knob it swings, in percent of the
    /// control's travel: −100 to 100, negative turning the shape over.
    pub depth: i8,
    /// Where in its cycle it starts, in degrees: 0 to 359.
    pub phase: u16,
    /// What sample and hold draws its levels from. Saved, so the same song
    /// steps the same way every time.
    pub seed: u32,
    /// Muted: the control sits at its knob.
    pub muted: bool,
}

impl Lfo {
    pub const DEFAULT_DEPTH: i8 = 25;
    pub const DEFAULT_HZ: f32 = 1.0;

    /// A new LFO on `target`, at the defaults: a sine, synced, one cycle a
    /// whole note, ±25%.
    #[must_use]
    pub fn new(target: Target, seed: u32) -> Self {
        Self {
            target,
            shape: Shape::Sine,
            sync: true,
            division: Division::DEFAULT,
            hz: Self::DEFAULT_HZ,
            depth: Self::DEFAULT_DEPTH,
            phase: 0,
            seed,
            muted: false,
        }
    }

    /// The same settings on another control: what a paste does.
    #[must_use]
    pub fn on(self, target: Target, muted: bool) -> Self {
        Self { target, muted, ..self }
    }

    /// How many cycles it has run at `when`, its phase offset included.
    #[must_use]
    pub fn cycles(&self, when: When) -> f64 {
        let hz = f64::from(self.hz.clamp(MIN_HZ, MAX_HZ));
        let run = match (when, self.sync) {
            (When::Song { tick, .. }, true) => tick / self.division.ticks() as f64,
            (When::Song { seconds, .. }, false) => seconds * hz,
            // Stopped, a synced LFO keeps the speed it would have at this
            // tempo.
            (When::Free { seconds, bpm }, true) => {
                seconds * bpm / 60.0 * Transport::PPQ as f64 / self.division.ticks() as f64
            }
            (When::Free { seconds, .. }, false) => seconds * hz,
        };
        run + f64::from(self.phase % 360) / 360.0
    }

    /// Its level at `when`, −1 to 1, depth not yet applied.
    #[must_use]
    pub fn level(&self, when: When) -> f32 {
        let cycles = self.cycles(when);
        self.shape.level(cycles, cycles.floor() as i64, self.seed)
    }

    /// Where it puts a control whose knob is at `knob` (0 to 1), at `when`:
    /// the knob plus the swing, held at the ends of the travel.
    #[must_use]
    pub fn position(&self, knob: f32, when: When) -> f32 {
        (knob + f32::from(self.depth) / 100.0 * self.level(when)).clamp(0.0, 1.0)
    }
}

// ── A control's travel ──

/// How a control's value lies along its knob.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Taper {
    /// Evenly, from `min` to `max`: a percentage, a pan, a 0–1 panel knob.
    Linear { min: f32, max: f32 },
    /// By ratio: a frequency or a time, where an octave is an octave
    /// wherever it is on the knob. Both ends above zero.
    Log { min: f32, max: f32 },
    /// A gain in decibels, from `floor_db` to `top_db`, with silence at the
    /// very bottom of the knob — a fader or a send. The value is the linear
    /// gain.
    Decibels { floor_db: f32, top_db: f32 },
}

impl Taper {
    /// The knob position, 0 to 1, of `value`.
    #[must_use]
    pub fn position(self, value: f32) -> f32 {
        let at = match self {
            Self::Linear { min, max } => {
                let span = max - min;
                if span == 0.0 { 0.0 } else { (value - min) / span }
            }
            Self::Log { min, max } => {
                let span = (max / min).ln();
                if span == 0.0 || value <= 0.0 { 0.0 } else { (value / min).ln() / span }
            }
            Self::Decibels { floor_db, top_db } => {
                if value <= 0.0 {
                    0.0
                } else {
                    (20.0 * value.log10() - floor_db) / (top_db - floor_db)
                }
            }
        };
        if at.is_nan() { 0.0 } else { at.clamp(0.0, 1.0) }
    }

    /// The value at knob position `position`.
    #[must_use]
    pub fn value(self, position: f32) -> f32 {
        let p = position.clamp(0.0, 1.0);
        match self {
            Self::Linear { min, max } => min + p * (max - min),
            Self::Log { min, max } => min * (max / min).powf(p),
            Self::Decibels { floor_db, top_db } => {
                if p <= 0.0 {
                    0.0
                } else {
                    10f32.powf((floor_db + p * (top_db - floor_db)) / 20.0)
                }
            }
        }
    }
}

/// What the engine is told about an LFO: its settings, the control's value
/// the player set — the base it swings around — and the control's taper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LfoSpec {
    pub lfo: Lfo,
    pub base: f32,
    pub taper: Taper,
}

impl LfoSpec {
    /// Where the control's knob is at `when`, swung around `base`.
    #[must_use]
    pub fn position_at(&self, base: f32, when: When) -> f32 {
        self.lfo.position(self.taper.position(base), when)
    }

    /// The control's value at `when`, swung around `base`.
    #[must_use]
    pub fn value_at(&self, base: f32, when: When) -> f32 {
        self.taper.value(self.position_at(base, when))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(tick: f64) -> When {
        When::Song { tick, seconds: 0.0 }
    }

    #[test]
    fn a_synced_lfo_is_a_function_of_the_tick() {
        let lfo = Lfo::new(Target::Pan, 1);
        let whole = 4.0 * Transport::PPQ as f64;
        assert!(lfo.level(song(0.0)).abs() < 1e-6, "a sine starts at the knob");
        assert!((lfo.level(song(whole / 4.0)) - 1.0).abs() < 1e-6, "a quarter of the way is the top");
        assert_eq!(lfo.level(song(123.0)), lfo.level(song(123.0 + whole)), "one cycle later is the same place");
        let turned = Lfo { phase: 90, ..lfo };
        assert!((turned.level(song(0.0)) - 1.0).abs() < 1e-6, "90 degrees starts at the top");
    }

    #[test]
    fn a_free_lfo_runs_on_seconds() {
        let lfo = Lfo { sync: false, hz: 2.0, ..Lfo::new(Target::Pan, 1) };
        let at = |seconds| lfo.level(When::Song { tick: 0.0, seconds });
        assert!((at(0.125) - 1.0).abs() < 1e-6, "2 Hz peaks an eighth of a second in");
        // Stopped, synced: a whole note at 120 is two seconds.
        let synced = Lfo::new(Target::Pan, 1);
        assert!((synced.level(When::Free { seconds: 0.5, bpm: 120.0 }) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn every_shape_stays_between_the_ends() {
        for shape in Shape::ALL {
            for i in 0..1000 {
                let level = shape.level(f64::from(i) / 997.0, i64::from(i / 7), 42);
                assert!((-1.0..=1.0).contains(&level), "{shape:?} at {i}: {level}");
            }
            assert_eq!(Shape::from_key(shape.key()), Some(shape));
        }
    }

    #[test]
    fn sample_and_hold_holds_a_cycle_and_repeats_with_its_seed() {
        let s = Shape::SampleHold;
        assert_eq!(s.level(0.1, 5, 9), s.level(0.9, 5, 9), "held across the cycle");
        assert_ne!(s.level(0.1, 5, 9), s.level(0.1, 6, 9), "a new cycle, a new level");
        assert_ne!(s.level(0.1, 5, 9), s.level(0.1, 5, 10), "another seed, another sequence");
        let steps: Vec<f32> = (0..64).map(|c| s.level(0.0, c, 9)).collect();
        assert_eq!(steps, (0..64).map(|c| s.level(0.0, c, 9)).collect::<Vec<_>>(), "the same twice");
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        assert!(mean.abs() < 0.3, "spread round the middle: {mean}");
    }

    #[test]
    fn the_swing_is_held_at_the_ends_of_the_travel() {
        let lfo = Lfo { depth: 100, phase: 90, ..Lfo::new(Target::Pan, 1) };
        assert_eq!(lfo.position(0.8, song(0.0)), 1.0);
        let flipped = Lfo { depth: -100, ..lfo };
        assert_eq!(flipped.position(0.2, song(0.0)), 0.0, "a negative depth turns it over");
        let still = Lfo { depth: 0, ..lfo };
        assert_eq!(still.position(0.37, song(0.0)), 0.37, "no depth, no move");
    }

    #[test]
    fn a_taper_reads_back_its_own_values() {
        let tapers = [
            Taper::Linear { min: -1.0, max: 1.0 },
            Taper::Log { min: 20.0, max: 20_000.0 },
            Taper::Decibels { floor_db: -40.0, top_db: 6.0 },
        ];
        for taper in tapers {
            for i in 1..=10 {
                let p = i as f32 / 10.0;
                assert!((taper.position(taper.value(p)) - p).abs() < 1e-4, "{taper:?} at {p}");
            }
        }
        let log = Taper::Log { min: 20.0, max: 20_000.0 };
        assert!((log.value(0.5) - 632.46).abs() < 0.1, "the middle of three decades");
        let fader = Taper::Decibels { floor_db: -40.0, top_db: 6.0 };
        assert_eq!(fader.value(0.0), 0.0, "the bottom is silence");
        assert_eq!(fader.position(0.0), 0.0);
    }

    #[test]
    fn the_base_comes_back_exactly_when_the_swing_is_zero() {
        let spec = LfoSpec {
            lfo: Lfo { depth: 0, ..Lfo::new(Target::Pan, 1) },
            base: 0.3,
            taper: Taper::Linear { min: -1.0, max: 1.0 },
        };
        assert!((spec.value_at(0.3, song(77.0)) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn an_lfo_follows_its_effect_along_the_chain() {
        let on = |slot| Target::Effect { slot, param: 4 };
        assert_eq!(on(2).after(ChainEdit::Insert(1)), Some(on(3)));
        assert_eq!(on(2).after(ChainEdit::Insert(3)), Some(on(2)));
        assert_eq!(on(2).after(ChainEdit::Remove(2)), None, "its effect went");
        assert_eq!(on(2).after(ChainEdit::Remove(0)), Some(on(1)));
        assert_eq!(on(2).after(ChainEdit::Move { from: 2, to: 0 }), Some(on(0)), "it moved with its effect");
        assert_eq!(on(0).after(ChainEdit::Move { from: 2, to: 0 }), Some(on(1)));
        assert_eq!(on(1).after(ChainEdit::Move { from: 0, to: 2 }), Some(on(0)));
        assert_eq!(on(3).after(ChainEdit::Move { from: 0, to: 2 }), Some(on(3)));
        assert_eq!(Target::Pan.after(ChainEdit::Remove(0)), Some(Target::Pan));
    }

    #[test]
    fn the_divisions_run_slowest_to_fastest() {
        let mut d = Division(0);
        while d.step(1) != d {
            assert!(d.step(1).ticks() < d.ticks(), "{} then {}", d.label(), d.step(1).label());
            assert_eq!(Division::from_label(d.label()), Some(d));
            d = d.step(1);
        }
        assert_eq!(d.label(), "1/32");
        assert_eq!(Division::DEFAULT.label(), "1/1");
        assert_eq!(Division::DEFAULT.stride(true).label(), "1/2", "a stride skips the dotted half");
        assert_eq!(Division::from_label("1/4").unwrap().stride(false).label(), "1/2");
        assert_eq!(d.stride(true), d, "the fastest stays put");
    }
}
