//! The modulation matrix: thirty-two slots, each a source moving one knob
//! of the panel by an amount, optionally scaled by a second source.
//!
//! A slot's amount is in the knob's own travel — the contract the track
//! LFOs keep — so `+35%` on cutoff moves the cutoff knob 35 % of its way,
//! and the knob's law turns that into hertz. Any continuous knob can be a
//! destination; the destination selector's positions are the panel's own
//! control indices (0 is none), so a destination is never a list to keep
//! in step with the panel.
//!
//! The slots are read once into a [`Plan`] when one of their controls
//! changes — the live routings and the knobs they touch, in fixed arrays —
//! so a control tick walks only the routings that do something, and clears
//! only the knobs they move.

use super::panel::{is_destination, osc, osc_of, slot, slot_param, OSCS, PARAM_COUNT, SLOTS};
use crate::switch::{knob_for, selector};

/// What a slot can listen to, in the order of its selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Off,
    Env1,
    Env2,
    Env3,
    Lfo1,
    Lfo2,
    Lfo3,
    Lfo4,
    Macro1,
    Macro2,
    Macro3,
    Macro4,
    Velocity,
    /// How hard the key was let go: nothing until it is.
    ReleaseVelocity,
    /// The key, −1 at C-1 to +1 at G9, 0 at C4: key tracking.
    Note,
    Wheel,
    Bend,
    /// The key's own pressure where it has had any, else the channel's.
    Pressure,
    /// A level drawn per note, the same every time the song plays.
    Random,
    /// Each unison voice's place in its stack, −1 to 1: moves an
    /// oscillator's position voice by voice (see [`Plan::apply`]).
    Spread,
}

pub const SOURCE_COUNT: usize = 20;

impl Source {
    pub const ALL: [Self; SOURCE_COUNT] = [
        Self::Off,
        Self::Env1,
        Self::Env2,
        Self::Env3,
        Self::Lfo1,
        Self::Lfo2,
        Self::Lfo3,
        Self::Lfo4,
        Self::Macro1,
        Self::Macro2,
        Self::Macro3,
        Self::Macro4,
        Self::Velocity,
        Self::ReleaseVelocity,
        Self::Note,
        Self::Wheel,
        Self::Bend,
        Self::Pressure,
        Self::Random,
        Self::Spread,
    ];

    pub const LABELS: [&'static str; SOURCE_COUNT] = [
        "off", "env 1", "env 2", "env 3", "lfo 1", "lfo 2", "lfo 3", "lfo 4", "macro 1", "macro 2", "macro 3", "macro 4",
        "velocity", "release vel", "note", "mod whl", "bend", "pressure", "random", "unison",
    ];

    /// The source a selector's knob names.
    #[must_use]
    pub fn from_knob(value: f32) -> Self {
        Self::ALL[selector(value, SOURCE_COUNT)]
    }

    /// Whether it swings either side of zero by nature; the rest run 0..1.
    #[must_use]
    pub const fn is_bipolar(self) -> bool {
        matches!(self, Self::Lfo1 | Self::Lfo2 | Self::Lfo3 | Self::Lfo4 | Self::Note | Self::Bend | Self::Spread)
    }

    /// The `n`th envelope, LFO or macro, counted from 0.
    #[must_use]
    pub const fn env(n: usize) -> Self {
        [Self::Env1, Self::Env2, Self::Env3][n]
    }

    #[must_use]
    pub const fn lfo(n: usize) -> Self {
        [Self::Lfo1, Self::Lfo2, Self::Lfo3, Self::Lfo4][n]
    }

    #[must_use]
    pub const fn macro_(n: usize) -> Self {
        [Self::Macro1, Self::Macro2, Self::Macro3, Self::Macro4][n]
    }
}

/// A slot that routes a source onto a knob, read out of its controls: the
/// one reading of a slot, the plan's and the screen's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Routing {
    pub source: Source,
    pub dest: usize,
    /// −1..1, in the destination knob's travel.
    pub amount: f32,
    pub via: Source,
    pub via_amount: f32,
    /// The slot runs its source from −1 to 1 (else 0 to 1).
    pub bipolar: bool,
    pub on: bool,
}

impl Routing {
    /// Slot `s` of `params`, where it has a source and a knob to move
    /// (muted or not).
    #[must_use]
    pub fn read(params: &[f32], s: usize) -> Option<Self> {
        let knob = |field: usize| params.get(slot_param(s, field)).copied().unwrap_or(0.0);
        let source = Source::from_knob(knob(slot::SOURCE));
        let dest = destination(knob(slot::DEST))?;
        (source != Source::Off).then(|| Self {
            source,
            dest,
            amount: (2.0 * knob(slot::AMOUNT) - 1.0).clamp(-1.0, 1.0),
            via: Source::from_knob(knob(slot::VIA)),
            via_amount: knob(slot::VIA_AMOUNT).clamp(0.0, 1.0),
            bipolar: selector(knob(slot::POLARITY), 2) == 1,
            on: super::panel::on(knob(slot::ON)),
        })
    }

    /// The slot's controls that hold it, field by field: what [`read`]
    /// reads back.
    ///
    /// [`read`]: Self::read
    #[must_use]
    pub fn knobs(&self) -> [f32; slot::COUNT] {
        let mut knobs = [0.0; slot::COUNT];
        knobs[slot::SOURCE] = knob_for(self.source as usize, SOURCE_COUNT);
        knobs[slot::DEST] = destination_knob(self.dest);
        knobs[slot::AMOUNT] = 0.5 + 0.5 * self.amount.clamp(-1.0, 1.0);
        knobs[slot::VIA] = knob_for(self.via as usize, SOURCE_COUNT);
        knobs[slot::VIA_AMOUNT] = self.via_amount;
        knobs[slot::POLARITY] = knob_for(usize::from(self.bipolar), 2);
        knobs[slot::ON] = super::panel::switch(self.on);
        knobs
    }
}

/// An empty slot's controls, field by field: no source, no knob, no
/// amount, switched on — what every slot starts as, and what removing a
/// routing leaves.
#[must_use]
pub fn empty_slot() -> [f32; slot::COUNT] {
    let mut knobs = [0.0; slot::COUNT];
    knobs[slot::SOURCE] = knob_for(Source::Off as usize, SOURCE_COUNT);
    knobs[slot::DEST] = knob_for(0, PARAM_COUNT + 1);
    knobs[slot::AMOUNT] = 0.5;
    knobs[slot::VIA] = knob_for(Source::Off as usize, SOURCE_COUNT);
    knobs[slot::VIA_AMOUNT] = 0.0;
    knobs[slot::POLARITY] = knob_for(0, 2);
    knobs[slot::ON] = super::panel::switch(true);
    knobs
}

/// The slots that do something, and the knobs they move.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    routes: [Routing; SLOTS],
    count: usize,
    dests: [usize; SLOTS],
    dest_count: usize,
}

/// The destination a slot's knob names: a control's index, or `None`.
#[must_use]
pub fn destination(value: f32) -> Option<usize> {
    let position = selector(value, PARAM_COUNT + 1);
    (position > 0 && is_destination(position - 1)).then(|| position - 1)
}

/// The knob that names control `index` as a destination.
#[must_use]
pub const fn destination_knob(index: usize) -> f32 {
    crate::switch::knob_for(index + 1, PARAM_COUNT + 1)
}

impl Plan {
    /// Read every slot of `params`. Bounded: thirty-two slots, a handful of
    /// compares each.
    #[must_use]
    pub fn read(params: &[f32; PARAM_COUNT]) -> Self {
        let none =
            Routing { source: Source::Off, dest: 0, amount: 0.0, via: Source::Off, via_amount: 0.0, bipolar: false, on: false };
        let mut plan = Self { routes: [none; SLOTS], count: 0, dests: [0; SLOTS], dest_count: 0 };
        for s in 0..SLOTS {
            let Some(routing) = Routing::read(params, s).filter(|r| r.on && r.amount != 0.0) else { continue };
            plan.routes[plan.count] = routing;
            plan.count += 1;
            if !plan.dests[..plan.dest_count].contains(&routing.dest) {
                plan.dests[plan.dest_count] = routing.dest;
                plan.dest_count += 1;
            }
        }
        plan
    }

    /// Whether any routing moves control `index`.
    #[must_use]
    pub fn moves(&self, index: usize) -> bool {
        self.dests[..self.dest_count].contains(&index)
    }

    /// Every control a routing moves, each once.
    #[must_use]
    pub fn dests(&self) -> &[usize] {
        &self.dests[..self.dest_count]
    }

    /// One voice's offsets for a tick, from its sources' levels (each in
    /// its natural range): every knob a routing moves, cleared and summed
    /// afresh. The rest of `offsets` is never touched, and stays zero.
    ///
    /// Unison spread has a level for each voice of a stack, not one for
    /// the note, so it is not summed into `offsets`: what each oscillator's
    /// position is spread by comes out in `spread` instead, a scale and a
    /// shift, so that unison voice `u` at place `xᵤ` (−1..1) sits at
    /// `scale·xᵤ + shift` from the position (the shift is half the amount
    /// on a slot run one way, 0 to 1). On any knob but a position it moves
    /// nothing.
    pub fn apply(&self, sources: &[f32; SOURCE_COUNT], offsets: &mut [f32; PARAM_COUNT], spread: &mut [Spread; OSCS]) {
        for &dest in &self.dests[..self.dest_count] {
            offsets[dest] = 0.0;
        }
        *spread = [Spread::default(); OSCS];
        for r in &self.routes[..self.count] {
            let via = if r.via == Source::Off {
                1.0
            } else {
                let v = sources[r.via as usize];
                let v = if r.via.is_bipolar() { 0.5 * v + 0.5 } else { v };
                1.0 - r.via_amount + r.via_amount * v
            };
            if r.source == Source::Spread {
                if let Some((o, osc::POS)) = osc_of(r.dest) {
                    let depth = r.amount * via;
                    if r.bipolar {
                        spread[o].scale += depth;
                    } else {
                        spread[o].scale += 0.5 * depth;
                        spread[o].shift += 0.5 * depth;
                    }
                }
                continue;
            }
            let level = sources[r.source as usize];
            let level = match (r.bipolar, r.source.is_bipolar()) {
                (true, false) => 2.0 * level - 1.0,
                (false, true) => 0.5 * level + 0.5,
                _ => level,
            };
            offsets[r.dest] += r.amount * level * via;
        }
    }
}

/// How far an oscillator's unison voices are spread across its table from
/// its position: voice `u`, at place `xᵤ`, by `scale·xᵤ + shift`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spread {
    pub scale: f32,
    pub shift: f32,
}

impl Spread {
    /// Whether it moves any voice at all.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.scale == 0.0 && self.shift == 0.0
    }
}
