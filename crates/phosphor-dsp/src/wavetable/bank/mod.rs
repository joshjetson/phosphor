//! The factory patches, a bank a category — init, bass, lead, pad, pluck,
//! keys, chord, seq, fx, texture — the bank's name the category's, shown on
//! the panel's bank row. Init's four macros come mapped and every patch is
//! built on Init, so every patch's macros move something; every patch puts
//! the mod wheel on something too, and velocity reaches the level in all.
//!
//! Every patch is written on top of Init in the units a player reads — a
//! corner in hertz, a time in seconds, a detune in percent of the knob —
//! through [`Patch`], whose every method goes through the knob laws in
//! `curves`, so a patch can never disagree with the panel that reads it.
//! Each category is a file of its own. All of them ours.

mod bass;
mod chord;
mod keys;
mod lead;
mod pad;
mod pluck;
mod seq;
mod sweep;
mod texture;

use super::curves::{cutoff_knob, lfo_knob, segment_knob, volume_knob};
use super::filter::Kind;
use super::lfo::{Mode, Shape, DEFAULT_DIVISION, DIVISIONS};
use super::matrix::{destination_knob, empty_slot, Source, SOURCE_COUNT};
use super::panel::*;
use super::route::Route;
use super::table::factory::{self, BASIC_SAW_FRAME};
use super::warp::Warp;
use crate::switch::{knob_at, selector};

/// One whole panel.
pub type Panel = [f32; PARAM_COUNT];

/// Where "Basic Shapes" holds its saw, as a position: where Init parks
/// both oscillators.
const SAW_POSITION: f32 = BASIC_SAW_FRAME as f32 / (factory::FRAMES[0] - 1) as f32;

/// The LFO divisions patches lock to, as places in `lfo::DIVISIONS`.
mod division {
    pub const TWO_BARS: usize = 2;
    pub const BAR: usize = 3;
    pub const QUARTER: usize = 8;
    pub const DOTTED_EIGHTH: usize = 9;
    pub const EIGHTH: usize = 11;
    pub const EIGHTH_TRIPLET: usize = 13;
    pub const SIXTEENTH: usize = 14;
}

/// A factory patch: its name, and how it is made from Init.
type Recipe = (&'static str, fn(&mut Patch));

/// The categories, in patch order, each with its patches.
const CATEGORIES: [(&str, &[Recipe]); 10] = [
    ("init", &[("Init", |_| {})]),
    ("bass", bass::PATCHES),
    ("lead", lead::PATCHES),
    ("pad", pad::PATCHES),
    ("pluck", pluck::PATCHES),
    ("keys", keys::PATCHES),
    ("chord", chord::PATCHES),
    ("seq", seq::PATCHES),
    ("fx", sweep::PATCHES),
    ("texture", texture::PATCHES),
];

/// How many categories, and how many patches each holds, in patch order.
pub const CATEGORY_COUNT: usize = CATEGORIES.len();
pub const CATEGORY_SIZES: [usize; CATEGORY_COUNT] = {
    let mut sizes = [0; CATEGORY_COUNT];
    let mut c = 0;
    while c < CATEGORY_COUNT {
        sizes[c] = CATEGORIES[c].1.len();
        c += 1;
    }
    sizes
};

/// Every patch.
pub const PATCH_COUNT: usize = {
    let mut count = 0;
    let mut c = 0;
    while c < CATEGORIES.len() {
        count += CATEGORIES[c].1.len();
        c += 1;
    }
    count
};

/// Every patch in order, with its category: what a patch number looks up.
const CATALOG: [(&str, Recipe); PATCH_COUNT] = {
    let mut catalog = [("", ("", (|_| {}) as fn(&mut Patch))); PATCH_COUNT];
    let (mut at, mut c) = (0, 0);
    while c < CATEGORIES.len() {
        let mut i = 0;
        while i < CATEGORIES[c].1.len() {
            catalog[at] = (CATEGORIES[c].0, CATEGORIES[c].1[i]);
            at += 1;
            i += 1;
        }
        c += 1;
    }
    catalog
};

/// Every patch's name, in patch order.
pub const PATCH_NAMES: [&str; PATCH_COUNT] = {
    let mut names = [""; PATCH_COUNT];
    let mut at = 0;
    while at < PATCH_COUNT {
        names[at] = CATALOG[at].1 .0;
        at += 1;
    }
    names
};

/// Patch `index`'s category, as its label says it (`bass`).
#[must_use]
pub fn category(index: usize) -> &'static str {
    CATALOG[index.min(PATCH_COUNT - 1)].0
}

/// The knob position that selects patch `index`.
#[must_use]
pub fn patch_knob(index: usize) -> f32 {
    knob_at(index, PATCH_COUNT)
}

/// Which patch a knob position selects. Total: every float lands on one.
#[must_use]
pub fn patch_index(value: f32) -> usize {
    selector(value, PATCH_COUNT)
}

/// Patch `index`'s whole panel, its patch knob pointing at it. Bounded
/// arithmetic and no allocation, so the patch knob may be turned from the
/// audio thread.
#[must_use]
pub fn patch(index: usize) -> Panel {
    let index = index.min(PATCH_COUNT - 1);
    let mut patch = Patch::init();
    (CATALOG[index].1 .1)(&mut patch);
    patch.panel[P_PATCH] = patch_knob(index);
    patch.panel
}

/// The whole panel for the patch the knob `value` selects, the knob kept
/// where it is.
#[must_use]
pub fn params_for_patch(value: f32) -> Panel {
    let mut panel = patch(patch_index(value));
    panel[P_PATCH] = value;
    panel
}

/// A patch being written: the panel, and the next free matrix slot.
pub struct Patch {
    pub panel: Panel,
    next_slot: usize,
}

impl Patch {
    /// The Init patch: oscillator A on "Basic Shapes" parked on its saw,
    /// one voice ready to spread — and B the same, switched off, so turning
    /// it on is a second saw to tune against the first. Every source to
    /// filter 1, which is open; filter 2 open too, and off, the two in
    /// series. ENV 1 a plain organ shape and ENV 2 a pluck waiting to be
    /// routed, LFO 1 a quarter-note sine running free.
    #[must_use]
    pub fn init() -> Self {
        let mut p = Self { panel: [0.0; PARAM_COUNT], next_slot: 0 };
        p.set(P_PATCH, patch_knob(0));
        for o in 0..OSCS {
            let k = |field| osc_param(o, field);
            p.switch(k(osc::ON), o == 0);
            p.pick(k(osc::TABLE), 0, factory::COUNT);
            p.set(k(osc::POS), SAW_POSITION);
            p.warp(o, Warp::Off, 0.0);
            p.unison(o, 1);
            p.set(k(osc::DETUNE), 0.35).set(k(osc::LEVEL), 0.8).set(k(osc::BLEND), 0.75);
            p.set(k(osc::SPREAD), 0.0).set(k(osc::WIDTH), 0.8).set(k(osc::PAN), 0.5);
            p.set(k(osc::PHASE), 0.0).set(k(osc::PHASE_RAND), 1.0);
            p.pick(k(osc::OCT), 3, OCTAVES).pick(k(osc::SEMI), 12, SEMITONES).set(k(osc::FINE), 0.5);
            p.pick(k(osc::FRAMES), 0, 2).pick(k(osc::HQ), 0, HQ_MODES).send(k(osc::ROUTE), Route::First);
        }
        p.switch(P_SUB_ON, false).pick(P_SUB_SHAPE, 0, SUB_SHAPES).pick(P_SUB_OCT, 0, SUB_OCTAVES);
        p.set(P_SUB_LEVEL, 0.7).set(P_SUB_PAN, 0.5).send(P_SUB_ROUTE, Route::First);
        p.switch(P_NOISE_ON, false).pick(P_NOISE_TYPE, 0, NOISE_TYPES);
        p.set(P_NOISE_COLOUR, 0.5).set(P_NOISE_LEVEL, 0.5).set(P_NOISE_PAN, 0.5).send(P_NOISE_ROUTE, Route::First);
        for n in 0..FILTERS {
            let f = |field| filter_param(n, field);
            p.switch(f(filt::ON), n == 0).filter_n(n, Kind::Lp12).set(f(filt::CUTOFF), cutoff_knob(20_000.0));
            p.set(f(filt::RES), 0.0).set(f(filt::DRIVE), 0.0).set(f(filt::KEY), 0.0).set(f(filt::MIX), 1.0).set(f(filt::PAN), 0.5);
        }
        p.pick(P_FILTER_MODE, 0, FILTER_MODES).set(P_FILTER_BALANCE, 0.5);
        // ENV 1 the amplifier's organ shape; ENV 2 and 3 a pluck each,
        // waiting to be routed.
        p.env(0, [0.001, 1.0, 1.0, 0.015]).curves(0, 0.0, 0.5);
        for e in 1..ENVS {
            p.env(e, [0.001, 0.5, 0.0, 0.3]).curves(e, 0.0, 0.5);
        }
        for e in 0..ENVS {
            p.set(env_param(e, env::DELAY), 0.0).set(env_param(e, env::HOLD), 0.0);
        }
        // Every LFO a quarter-note sine running free.
        for l in 0..LFOS {
            p.lfo(l, Shape::Sine, Some(DEFAULT_DIVISION), Mode::Free);
            p.set(lfo_param(l, lfo::RATE), lfo_knob(1.0));
        }
        for m in 0..MACROS {
            p.set(macro_param(m), 0.0);
        }
        for s in 0..SLOTS {
            for (field, value) in empty_slot().into_iter().enumerate() {
                p.set(slot_param(s, field), value);
            }
        }
        // The macros come mapped, so their rings teach the matrix: tone opens
        // filter 1, morph moves both positions, width spreads the unison,
        // speed quickens LFO 1. At nothing — where they start — they move
        // nothing.
        p.route(Source::Macro1, filter_param(0, filt::CUTOFF), 0.4);
        p.route(Source::Macro2, osc_param(0, osc::POS), 0.5);
        p.route(Source::Macro2, osc_param(1, osc::POS), 0.5);
        p.route(Source::Macro3, osc_param(0, osc::DETUNE), 0.5);
        p.route(Source::Macro4, lfo_param(0, lfo::RATE), 0.4);
        p.pick(P_POLY, 7, MAX_POLY).pick(P_VOICE_MODE, 0, VOICE_MODES).set(P_GLIDE, 0.0).pick(P_GLIDE_MODE, 0, 2);
        p.pick(P_BEND, 2, BEND_MAX + 1).set(P_VEL_AMP, 0.5).set(P_VOLUME, volume_knob(0.0));
        p
    }

    pub fn set(&mut self, index: usize, value: f32) -> &mut Self {
        self.panel[index] = value;
        self
    }

    /// A selector to position `at` of `count`.
    pub fn pick(&mut self, index: usize, at: usize, count: usize) -> &mut Self {
        self.set(index, knob_at(at, count))
    }

    pub fn switch(&mut self, index: usize, on: bool) -> &mut Self {
        self.set(index, switch(on))
    }

    /// Oscillator `o` on factory table `table`, at `position` 0..1.
    pub fn table(&mut self, o: usize, table: usize, position: f32) -> &mut Self {
        self.pick(osc_param(o, osc::TABLE), table, factory::COUNT).set(osc_param(o, osc::POS), position)
    }

    /// Oscillator `o`'s control `field` to `value`.
    pub fn osc(&mut self, o: usize, field: usize, value: f32) -> &mut Self {
        self.set(osc_param(o, field), value)
    }

    /// Oscillator B switched on, on factory table `table` at `position`,
    /// `semis` semitones from the note.
    pub fn osc_b(&mut self, table: usize, position: f32, semis: i32) -> &mut Self {
        self.switch(osc_param(1, osc::ON), true).table(1, table, position).semis(1, semis)
    }

    /// Oscillator `o` tuned `semis` semitones from the note: whole octaves
    /// on its octave selector, the rest on its semitone one.
    pub fn semis(&mut self, o: usize, semis: i32) -> &mut Self {
        let (octaves, rest) = (semis / 12, semis % 12);
        self.pick(osc_param(o, osc::OCT), (3 + octaves) as usize, OCTAVES).pick(osc_param(o, osc::SEMI), (12 + rest) as usize, SEMITONES)
    }

    /// Filter 1's resonance and drive.
    pub fn res(&mut self, resonance: f32, drive: f32) -> &mut Self {
        self.set(filter_param(0, filt::RES), resonance).set(filter_param(0, filt::DRIVE), drive)
    }

    /// The patch's own volume, `db` decibels from Init's: the level match,
    /// each patch trimmed so its loudest moment stands near Init's.
    pub fn level(&mut self, db: f64) -> &mut Self {
        self.set(P_VOLUME, volume_knob(db))
    }

    /// The mod wheel on control `dest` by `amount`: every patch puts it on
    /// something worth reaching for.
    pub fn wheel(&mut self, dest: usize, amount: f32) -> &mut Self {
        self.route(Source::Wheel, dest, amount)
    }

    /// Oscillator `o`'s stack of `voices`.
    pub fn unison(&mut self, o: usize, voices: usize) -> &mut Self {
        self.pick(osc_param(o, osc::UNISON), voices.clamp(1, UNISON_MAX) - 1, UNISON_MAX)
    }

    /// Filter 1 on `kind`.
    pub fn filter(&mut self, kind: Kind) -> &mut Self {
        self.filter_n(0, kind)
    }

    /// Filter `n` on `kind`.
    pub fn filter_n(&mut self, n: usize, kind: Kind) -> &mut Self {
        let at = Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0);
        self.pick(filter_param(n, filt::TYPE), at, FILTER_TYPES)
    }

    /// Oscillator `o` warped by `warp` at `amount`.
    pub fn warp(&mut self, o: usize, warp: Warp, amount: f32) -> &mut Self {
        let at = Warp::ALL.iter().position(|&w| w == warp).unwrap_or(0);
        self.pick(osc_param(o, osc::WARP), at, WARPS).set(osc_param(o, osc::WARP_AMOUNT), amount)
    }

    /// A source's route selector `index` to `route`: which filter it goes
    /// to.
    pub fn send(&mut self, index: usize, route: Route) -> &mut Self {
        let at = Route::ALL.iter().position(|&r| r == route).unwrap_or(0);
        self.pick(index, at, ROUTES)
    }

    pub fn cutoff(&mut self, hz: f64) -> &mut Self {
        self.set(filter_param(0, filt::CUTOFF), cutoff_knob(hz))
    }

    /// Envelope `e`'s attack, decay, sustain level and release, in seconds.
    pub fn env(&mut self, e: usize, [attack, decay, sustain, release]: [f64; 4]) -> &mut Self {
        self.set(env_param(e, env::ATTACK), segment_knob(attack));
        self.set(env_param(e, env::DECAY), segment_knob(decay));
        self.set(env_param(e, env::SUSTAIN), sustain as f32);
        self.set(env_param(e, env::RELEASE), segment_knob(release))
    }

    /// Envelope `e`'s curves, −1..1, plus moving fast first.
    pub fn curves(&mut self, e: usize, attack: f32, fall: f32) -> &mut Self {
        self.set(env_param(e, env::ATTACK_CURVE), 0.5 + 0.5 * attack).set(env_param(e, env::FALL_CURVE), 0.5 + 0.5 * fall)
    }

    /// LFO `l`'s shape, its division when synced (`None` free of the
    /// tempo), and how it runs.
    pub fn lfo(&mut self, l: usize, shape: Shape, division: Option<usize>, mode: Mode) -> &mut Self {
        let k = |field| lfo_param(l, field);
        let shape = Shape::ALL.iter().position(|&s| s == shape).unwrap_or(0);
        let mode = Mode::ALL.iter().position(|&m| m == mode).unwrap_or(0);
        self.pick(k(lfo::SHAPE), shape, Shape::ALL.len()).pick(k(lfo::MODE), mode, Mode::ALL.len());
        self.switch(k(lfo::SYNC), division.is_some()).pick(k(lfo::DIVISION), division.unwrap_or(DEFAULT_DIVISION), DIVISIONS.len())
    }

    /// LFO `l` free of the tempo at `hz`.
    pub fn lfo_hz(&mut self, l: usize, hz: f64) -> &mut Self {
        self.switch(lfo_param(l, lfo::SYNC), false).set(lfo_param(l, lfo::RATE), lfo_knob(hz))
    }

    /// A stepped LFO `l` (a square, a sample-and-hold) with its edges
    /// rounded a little, as a real gate's are, and started a quarter turn
    /// in, so it steps just after each beat of its division rather than on
    /// it — on it, a key let go on the beat lands on a step.
    pub fn off_the_beat(&mut self, l: usize) -> &mut Self {
        self.set(lfo_param(l, lfo::SMOOTH), 0.2).set(lfo_param(l, lfo::PHASE), 0.25)
    }

    /// LFO `l` faded in over `seconds` from each note's start.
    pub fn lfo_rise(&mut self, l: usize, seconds: f64) -> &mut Self {
        self.set(lfo_param(l, lfo::RISE), (seconds / super::curves::MAX_RISE_SECONDS).cbrt() as f32)
    }

    /// The next free slot: `source` on control `dest` by `amount` (−1..1
    /// of its travel), at the source's own polarity.
    pub fn route(&mut self, source: Source, dest: usize, amount: f32) -> &mut Self {
        let s = self.next_slot;
        assert!(s < SLOTS && is_destination(dest), "a factory patch routed past the matrix or onto a switch");
        self.next_slot += 1;
        let k = |field| slot_param(s, field);
        self.pick(k(slot::SOURCE), source as usize, SOURCE_COUNT).set(k(slot::DEST), destination_knob(dest));
        self.set(k(slot::AMOUNT), 0.5 + 0.5 * amount).pick(k(slot::POLARITY), usize::from(source.is_bipolar()), 2)
    }

    /// One voice, gliding over `glide` seconds between keys that overlap:
    /// a bass or a lead line.
    pub fn mono(&mut self, glide: f64) -> &mut Self {
        let glide = (glide / super::curves::MAX_GLIDE_SECONDS).cbrt() as f32;
        self.pick(P_VOICE_MODE, 1, VOICE_MODES).set(P_GLIDE, glide).pick(P_GLIDE_MODE, 1, 2)
    }

    /// The last routing scaled by `via` at `amount`.
    pub fn via(&mut self, via: Source, amount: f32) -> &mut Self {
        let s = self.next_slot - 1;
        self.pick(slot_param(s, slot::VIA), via as usize, SOURCE_COUNT).set(slot_param(s, slot::VIA_AMOUNT), amount)
    }
}
