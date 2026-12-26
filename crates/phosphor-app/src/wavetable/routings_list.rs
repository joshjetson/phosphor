//! The routings list: every routing the wavetable synth's matrix holds, or
//! the ones onto one knob or from one source — `A` on a knob, on a chip,
//! or anywhere in the matrix's own pages.
//!
//! The EQ band's grammar: j/k a row, Enter holds it, then j/k a field and
//! h/l turn it (H/L ten times as far), Esc lets go and Esc again closes.
//! `m` mutes a routing, `d` removes it (asks), `y` copies it and `p` adds
//! the copy as a new routing under the cursor. Every change is an undo
//! step, a sweep of one field coalescing into one.

use super::gesture::{Mode, Step};
use super::routing::{self, Placed, Routing, Source};
use crate::state::undo::{UndoGesture, UndoScope};
use crate::state::NavState;

/// Which routings the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Knob(usize),
    Source(Source),
}

/// A field of a held row, in the order j/k walk them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Amount,
    Source,
    Polarity,
    Via,
    ViaAmount,
}

impl Field {
    pub const ALL: [Self; 5] = [Self::Amount, Self::Source, Self::Polarity, Self::Via, Self::ViaAmount];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Amount => "amount",
            Self::Source => "source",
            Self::Polarity => "uni/bi",
            Self::Via => "via",
            Self::ViaAmount => "via amt",
        }
    }
}

/// The list, open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct List {
    pub filter: Filter,
    pub row: usize,
    /// The held row's field, while a row is held.
    pub field: Option<Field>,
    /// `d` has asked to remove the row's routing: y removes, anything else
    /// keeps it.
    pub asking: bool,
}

impl NavState {
    /// Open the routings list under `filter`, the cursor on the routing in
    /// `slot` where it shows one.
    pub fn open_routings(&mut self, filter: Filter, slot: Option<usize>) -> Step {
        if self.wavetable_panel().is_none() {
            return Step::default();
        }
        self.wavetable_mod.chip = None;
        self.wavetable_mod.mode = Mode::List(List { filter, row: 0, field: None, asking: false });
        let row = slot.and_then(|s| self.routing_rows().iter().position(|p| p.slot == s)).unwrap_or(0);
        if let Some(list) = self.routings_list_mut() {
            list.row = row;
        }
        Step::default()
    }

    /// The list, while it is open.
    #[must_use]
    pub fn routings_list(&self) -> Option<&List> {
        match &self.wavetable_mod.mode {
            Mode::List(list) => Some(list),
            _ => None,
        }
    }

    fn routings_list_mut(&mut self) -> Option<&mut List> {
        match &mut self.wavetable_mod.mode {
            Mode::List(list) => Some(list),
            _ => None,
        }
    }

    /// The rows the list shows, in slot order.
    #[must_use]
    pub fn routing_rows(&self) -> Vec<Placed> {
        let (Some(list), Some(params)) = (self.routings_list(), self.wavetable_panel()) else { return Vec::new() };
        routing::routings(params)
            .filter(|p| match list.filter {
                Filter::All => true,
                Filter::Knob(dest) => p.routing.dest == dest,
                Filter::Source(source) => p.routing.source == source,
            })
            .collect()
    }

    /// The row under the cursor.
    #[must_use]
    pub fn routing_here(&self) -> Option<Placed> {
        let row = self.routings_list()?.row;
        self.routing_rows().get(row).copied()
    }

    /// j/k: the row, or with a row held, its field.
    pub fn move_routing_cursor(&mut self, delta: i32) {
        let rows = self.routing_rows().len();
        let Some(list) = self.routings_list_mut() else { return };
        list.asking = false;
        match list.field {
            Some(field) => {
                let at = Field::ALL.iter().position(|&f| f == field).unwrap_or(0) as i32;
                list.field = Some(Field::ALL[(at + delta).clamp(0, Field::ALL.len() as i32 - 1) as usize]);
            }
            None => list.row = (list.row as i32 + delta).clamp(0, rows.saturating_sub(1) as i32) as usize,
        }
    }

    /// Enter: hold the row, its amount first.
    pub fn hold_routing(&mut self) {
        let any = self.routing_here().is_some();
        if let Some(list) = self.routings_list_mut().filter(|_| any) {
            list.field = Some(Field::Amount);
        }
    }

    /// Esc: let go of a held row, or close the list.
    pub fn back_out_of_routings(&mut self) {
        match self.routings_list_mut() {
            Some(list) if list.field.is_some() || list.asking => {
                list.field = None;
                list.asking = false;
            }
            Some(_) => self.wavetable_mod.mode = Mode::Off,
            None => {}
        }
    }

    /// h/l (H/L with `stride`) on a held row's field.
    pub fn turn_routing(&mut self, up: bool, stride: bool) -> Step {
        let (Some(here), Some(field)) = (self.routing_here(), self.routings_list().and_then(|l| l.field)) else {
            return Step::default();
        };
        let r = here.routing;
        let sign = if up { 1.0 } else { -1.0 };
        let by = sign * if stride { 0.1 } else { 0.01 };
        let percent = |v: f32| (v * 100.0).round() / 100.0;
        let turned = match field {
            Field::Amount => Routing { amount: percent(r.amount + by).clamp(-1.0, 1.0), ..r },
            Field::Source => {
                let source = step_source(r.source, up, false);
                if let Some(why) = routing::refusal(source, r.dest) {
                    return Step::say(why);
                }
                Routing { source, ..r }
            }
            Field::Polarity => Routing { bipolar: !r.bipolar, ..r },
            Field::Via => Routing { via: step_source(r.via, up, true), ..r },
            Field::ViaAmount => Routing { via_amount: percent(r.via_amount + by).clamp(0.0, 1.0), ..r },
        };
        self.edit_routing(here.slot, &turned, "change routing", true)
    }

    /// `m`: the row's routing on or off.
    pub fn mute_routing(&mut self) -> Step {
        let Some(here) = self.routing_here() else { return Step::default() };
        let r = Routing { on: !here.routing.on, ..here.routing };
        let mut step = self.edit_routing(here.slot, &r, if r.on { "unmute routing" } else { "mute routing" }, false);
        step.say = Some(format!("{} {}", routing::row_text(&r), if r.on { "\u{00b7} on" } else { "\u{00b7} muted" }));
        step
    }

    /// `d`: ask to remove the row's routing.
    pub fn ask_remove_routing(&mut self) -> Step {
        let Some(here) = self.routing_here() else { return Step::default() };
        if let Some(list) = self.routings_list_mut() {
            list.asking = true;
        }
        let r = here.routing;
        Step::say(format!(
            "remove {} \u{2192} {}? y/n",
            routing::source_name(r.source),
            phosphor_dsp::wavetable::PARAM_NAMES[r.dest]
        ))
    }

    /// Whether `d` is waiting for its y/n.
    #[must_use]
    pub fn asking_to_remove_routing(&self) -> bool {
        self.routings_list().is_some_and(|l| l.asking)
    }

    /// The answer to `d`: `yes` removes the routing.
    pub fn answer_remove_routing(&mut self, yes: bool) -> Step {
        let Some(list) = self.routings_list_mut() else { return Step::default() };
        list.asking = false;
        let Some(here) = self.routing_here().filter(|_| yes) else { return Step::say("kept") };
        let before = self.undo_checkpoint(UndoScope::SynthParams { track_idx: self.track_cursor });
        let changed = self.write_knobs(&routing::clearing(here.slot));
        self.commit_undo(before, "remove routing");
        let rows = self.routing_rows().len();
        if let Some(list) = self.routings_list_mut() {
            list.row = list.row.min(rows.saturating_sub(1));
        }
        Step { changed, say: Some(format!("removed {}", routing::row_text(&here.routing))) }
    }

    /// `y`: copy the row's routing.
    pub fn copy_routing(&mut self) -> Step {
        let Some(here) = self.routing_here() else { return Step::default() };
        self.wavetable_mod.copied = Some(here.routing);
        Step::say(format!("copied {} \u{00b7} p adds it under the cursor", routing::row_text(&here.routing)))
    }

    /// `p`: the copied routing added as a new one, the cursor on it.
    pub fn paste_routing(&mut self) -> Step {
        let Some(copied) = self.wavetable_mod.copied else { return Step::say("nothing copied \u{00b7} y on a routing copies it") };
        let Some(slot) = self.wavetable_panel().and_then(routing::free_slot) else { return Step::say(routing::FULL) };
        let mut step = self.edit_routing(slot, &copied, "paste routing", false);
        let row = self.routing_rows().iter().position(|p| p.slot == slot);
        if let (Some(list), Some(row)) = (self.routings_list_mut(), row) {
            list.row = row;
        }
        step.say = Some(format!("pasted {}", routing::row_text(&copied)));
        step
    }

    /// Write `routing` into `slot` as one undo step — or, with `sweep`,
    /// one that a run of the same turn coalesces into.
    fn edit_routing(&mut self, slot: usize, routing: &Routing, label: &'static str, sweep: bool) -> Step {
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(UndoScope::SynthParams { track_idx });
        let changed = self.write_slot(slot, routing);
        if sweep {
            self.commit_undo_coalesced(before, label, UndoGesture::SynthPanel { track_idx });
        } else {
            self.commit_undo(before, label);
        }
        Step { changed, say: Some(routing::row_text(routing)) }
    }
}

/// The source after (or before) `current` in the source list. A routing's
/// own source wraps round the list; a via, being optional, passes through
/// "off" at either end.
fn step_source(current: Source, up: bool, through_off: bool) -> Source {
    let all = routing::sources();
    let n = all.len() as i32;
    let d = if up { 1 } else { -1 };
    match (all.iter().position(|&s| s == current), through_off) {
        (Some(at), false) => all[(at as i32 + d).rem_euclid(n) as usize],
        (None, false) => all[0],
        (None, true) => all[if up { 0 } else { all.len() - 1 }],
        (Some(at), true) => {
            let next = at as i32 + d;
            if (0..n).contains(&next) { all[next as usize] } else { Source::Off }
        }
    }
}

/// How a held row's field reads: the amount `+35%`, the source's name.
#[must_use]
pub fn field_text(r: &Routing, field: Field) -> String {
    match field {
        Field::Amount => routing::percent(r.amount),
        Field::Source => routing::source_name(r.source).to_string(),
        Field::Polarity => (if r.bipolar { "bi" } else { "uni" }).to_string(),
        Field::Via => routing::source_name(r.via).to_string(),
        Field::ViaAmount => format!("{:.0}%", r.via_amount * 100.0),
    }
}
