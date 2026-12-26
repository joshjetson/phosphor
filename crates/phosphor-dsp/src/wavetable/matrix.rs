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

use super::panel::{is_destination, slot, slot_param, PARAM_COUNT, SLOTS};
use crate::switch::selector;

/// What a slot can listen to, in the order of its selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Off,
    Env1,
    Env2,
    Lfo1,
    Velocity,
    /// The key, −1 at C-1 to +1 at G9, 0 at C4: key tracking.
    Note,
    Wheel,
    Bend,
    /// The key's own pressure where it has had any, else the channel's.
    Pressure,
    /// A level drawn per note, the same every time the song plays.
    Random,
}

pub const SOURCE_COUNT: usize = 10;

impl Source {
    pub const ALL: [Self; SOURCE_COUNT] = [
        Self::Off,
        Self::Env1,
        Self::Env2,
        Self::Lfo1,
        Self::Velocity,
        Self::Note,
        Self::Wheel,
        Self::Bend,
        Self::Pressure,
        Self::Random,
    ];

    pub const LABELS: [&'static str; SOURCE_COUNT] =
        ["off", "env 1", "env 2", "lfo 1", "velocity", "note", "mod whl", "bend", "pressure", "random"];

    /// The source a selector's knob names.
    #[must_use]
    pub fn from_knob(value: f32) -> Self {
        Self::ALL[selector(value, SOURCE_COUNT)]
    }

    /// Whether it swings either side of zero by nature; the rest run 0..1.
    #[must_use]
    pub const fn is_bipolar(self) -> bool {
        matches!(self, Self::Lfo1 | Self::Note | Self::Bend)
    }
}

/// One live routing, read out of its slot's controls.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Route {
    source: Source,
    via: Source,
    dest: usize,
    /// −1..1, in the destination knob's travel.
    amount: f32,
    via_amount: f32,
    /// The slot runs its source from −1 to 1 (else 0 to 1).
    bipolar: bool,
}

/// The slots that do something, and the knobs they move.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    routes: [Route; SLOTS],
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
        let none = Route { source: Source::Off, via: Source::Off, dest: 0, amount: 0.0, via_amount: 0.0, bipolar: false };
        let mut plan = Self { routes: [none; SLOTS], count: 0, dests: [0; SLOTS], dest_count: 0 };
        for s in 0..SLOTS {
            let knob = |field: usize| params[slot_param(s, field)];
            let source = Source::from_knob(knob(slot::SOURCE));
            let amount = (2.0 * knob(slot::AMOUNT) - 1.0).clamp(-1.0, 1.0);
            let (Some(dest), true) = (destination(knob(slot::DEST)), super::panel::on(knob(slot::ON))) else { continue };
            if source == Source::Off || amount == 0.0 {
                continue;
            }
            plan.routes[plan.count] = Route {
                source,
                via: Source::from_knob(knob(slot::VIA)),
                dest,
                amount,
                via_amount: knob(slot::VIA_AMOUNT).clamp(0.0, 1.0),
                bipolar: selector(knob(slot::POLARITY), 2) == 1,
            };
            plan.count += 1;
            if !plan.dests[..plan.dest_count].contains(&dest) {
                plan.dests[plan.dest_count] = dest;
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

    /// One voice's offsets for a tick, from its sources' levels (each in
    /// its natural range): every knob a routing moves, cleared and summed
    /// afresh. The rest of `offsets` is never touched, and stays zero.
    pub fn apply(&self, sources: &[f32; SOURCE_COUNT], offsets: &mut [f32; PARAM_COUNT]) {
        for &dest in &self.dests[..self.dest_count] {
            offsets[dest] = 0.0;
        }
        for r in &self.routes[..self.count] {
            let level = sources[r.source as usize];
            let level = match (r.bipolar, r.source.is_bipolar()) {
                (true, false) => 2.0 * level - 1.0,
                (false, true) => 0.5 * level + 0.5,
                _ => level,
            };
            let via = if r.via == Source::Off {
                1.0
            } else {
                let v = sources[r.via as usize];
                let v = if r.via.is_bipolar() { 0.5 * v + 0.5 } else { v };
                1.0 - r.via_amount + r.via_amount * v
            };
            offsets[r.dest] += r.amount * level * via;
        }
    }
}
