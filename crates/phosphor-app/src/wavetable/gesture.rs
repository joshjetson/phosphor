//! Making a routing from the wavetable synth's panel: one gesture, two
//! directions.
//!
//! **Destination first.** On a knob, `a` opens the source list
//! (`-- MOD --`); Enter picks a source and holds its depth. **Source
//! first.** On the chip strip over the panel, Enter picks a source up
//! (`-- MOD · L1 --`); the cursor walks to a knob as ever, and Enter there
//! routes it and holds the depth. Held, h/l move the depth a percent and
//! H/L ten, through nothing to the other side; Enter keeps it, Esc puts
//! the slot back as it was. The whole gesture is one undo step.
//!
//! Picking a source a knob already hears holds that routing's depth
//! rather than adding a second; a new routing starts at
//! [`routing::START_AMOUNT`], and one kept at nothing is not made at all.
//!
//! Every step answers with the controls it changed, for the front end to
//! send, and what to say.

use phosphor_dsp::wavetable::panel::{is_destination, slot, slot_param};

use super::routing::{self, Routing, Source};
use crate::state::undo::{StateSlice, UndoScope};
use crate::state::{InstrumentType, NavState};

/// What a step changed — the controls, for the engine — and the words for
/// the status line.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub changed: Vec<usize>,
    pub say: Option<String>,
}

impl Step {
    pub(super) fn say(words: impl Into<String>) -> Self {
        Self { changed: Vec::new(), say: Some(words.into()) }
    }
}

/// A routing's depth being held.
#[derive(Debug, Clone)]
pub struct Hold {
    /// The track whose panel it is.
    track: usize,
    pub slot: usize,
    /// The slot's controls before the gesture, put back by Esc.
    old: [f32; slot::COUNT],
    /// The gesture made the routing, rather than picking one up.
    fresh: bool,
    /// The panel before the gesture, for its one undo step.
    before: StateSlice,
}

/// Which gesture has the keys.
#[derive(Debug, Clone, Default)]
pub enum Mode {
    #[default]
    Off,
    /// `a` on knob `dest`: the source list, its cursor on `cursor` of
    /// [`routing::sources`].
    Choosing { dest: usize, cursor: usize },
    /// A source picked up from the chip strip, on its way to a knob.
    Carrying(Source),
    /// A routing's depth, held.
    Holding(Hold),
    /// The routings list, open (see `super::routings_list`).
    List(super::routings_list::List),
    /// An LFO's shape being drawn (see `super::curve_edit`).
    Curve(super::curve_edit::CurveEdit),
    /// An oscillator's table being edited (see `super::table_edit`).
    Table(super::table_edit::TableEdit),
}

/// The wavetable synth's gestures on its panel — the modulation ones, and
/// drawing an LFO's shape — one of which has the keys at a time.
#[derive(Debug, Clone)]
pub struct ModUi {
    pub mode: Mode,
    /// The chip the cursor is on, while it is on the strip over the panel.
    pub chip: Option<usize>,
    /// The source picked last, where the source list opens: adding the
    /// same LFO to knob after knob is the common run.
    pub last: Source,
    /// The routing `y` copied in the routings list.
    pub copied: Option<Routing>,
    /// The frame `y` copied in the table editor.
    pub copied_frame: Option<std::sync::Arc<[f32]>>,
}

impl Default for ModUi {
    fn default() -> Self {
        Self { mode: Mode::Off, chip: None, last: Source::Lfo1, copied: None, copied_frame: None }
    }
}

impl NavState {
    /// The wavetable synth's panel the cursor is on — the track's own, not
    /// one source mode has on loan.
    #[must_use]
    pub fn wavetable_panel(&self) -> Option<&[f32]> {
        if self.panel_source().is_some() {
            return None;
        }
        let track = self.tracks.get(self.track_cursor)?;
        (track.instrument_type == Some(InstrumentType::Wavetable)).then_some(&track.synth_params[..])
    }

    /// That panel's drawn LFO curves, where any have been drawn.
    #[must_use]
    pub fn wavetable_curves(&self) -> Option<&[phosphor_plugin::curve::Curve]> {
        self.wavetable_panel()?;
        self.tracks[self.track_cursor].lfo_curves.as_deref()
    }

    /// That panel's own tables, an oscillator each where one is.
    #[must_use]
    pub fn wavetable_user_tables(&self) -> Option<&super::user::UserTables> {
        self.wavetable_panel()?;
        Some(&self.tracks[self.track_cursor].user_tables)
    }

    /// The knob under the panel's cursor, where it is one a routing can
    /// move: not the bank row, not a switch.
    #[must_use]
    pub fn modulatable_knob(&self) -> Option<usize> {
        let index = self.clip_view.synth_param_cursor;
        (self.wavetable_panel().is_some() && !self.clip_view.on_bank && self.wavetable_mod.chip.is_none() && is_destination(index))
            .then_some(index)
    }

    /// `a` on the panel: the source list for the knob under the cursor.
    pub fn open_mod_sources(&mut self) -> Step {
        let Some(dest) = self.modulatable_knob() else {
            return Step::say("a switch has no travel to move \u{00b7} pick a knob to modulate");
        };
        let last = self.wavetable_mod.last;
        let cursor = routing::sources().iter().position(|&s| s == last).unwrap_or(0);
        self.wavetable_mod.mode = Mode::Choosing { dest, cursor };
        Step::default()
    }

    /// `j`/`k` in the source list.
    pub fn move_mod_source(&mut self, delta: i32) {
        if let Mode::Choosing { cursor, .. } = &mut self.wavetable_mod.mode {
            let last = routing::sources().len() as i32 - 1;
            *cursor = (*cursor as i32 + delta).clamp(0, last) as usize;
        }
    }

    /// Enter in the source list: route the source onto the knob and hold
    /// its depth.
    pub fn choose_mod_source(&mut self) -> Step {
        let Mode::Choosing { dest, cursor } = self.wavetable_mod.mode else { return Step::default() };
        let source = routing::sources()[cursor];
        self.route(source, dest)
    }

    /// `k` off the top of the panel: onto the chip strip, its first chip.
    pub fn step_onto_chips(&mut self) -> Step {
        self.wavetable_mod.chip = Some(0);
        Step::say("the sources \u{00b7} h/l a source \u{00b7} enter picks it up \u{00b7} A its routings \u{00b7} j back")
    }

    /// h/l on the chip strip.
    pub fn move_chip(&mut self, delta: i32) {
        if let Some(chip) = &mut self.wavetable_mod.chip {
            *chip = (*chip as i32 + delta).clamp(0, routing::CHIPS.len() as i32 - 1) as usize;
        }
    }

    /// j or Esc on the chip strip: back down onto the panel.
    pub fn leave_chips(&mut self) {
        self.wavetable_mod.chip = None;
    }

    /// Enter on the chip strip: pick the chip's source up, the cursor back
    /// on the knob it left.
    pub fn pick_up_chip(&mut self) -> Step {
        let Some(chip) = self.wavetable_mod.chip.take() else { return Step::default() };
        let source = routing::CHIPS[chip];
        self.wavetable_mod.mode = Mode::Carrying(source);
        Step::say(format!("{} picked up \u{00b7} walk to a knob \u{00b7} enter routes it \u{00b7} esc drops it", routing::source_name(source)))
    }

    /// Enter with a source carried: route it onto the knob under the cursor.
    pub fn drop_carried(&mut self) -> Step {
        let Mode::Carrying(source) = self.wavetable_mod.mode else { return Step::default() };
        match self.modulatable_knob() {
            Some(dest) => self.route(source, dest),
            None => Step::say("a switch has no travel to move \u{00b7} walk to a knob"),
        }
    }

    /// Route `source` onto `dest` and hold the depth: the routing it
    /// already has there, or a new one in the first free slot. The road
    /// every way of making a routing takes — the list, a carried chip, a
    /// chip dropped by the mouse.
    pub fn route(&mut self, source: Source, dest: usize) -> Step {
        if let Some(why) = routing::refusal(source, dest) {
            self.wavetable_mod.mode = Mode::Off;
            return Step::say(why);
        }
        let Some(params) = self.wavetable_panel() else { return Step::default() };
        let (slot, fresh) = match routing::existing(params, source, dest) {
            Some(placed) => (placed.slot, false),
            None => match routing::free_slot(params) {
                Some(slot) => (slot, true),
                None => {
                    self.wavetable_mod.mode = Mode::Off;
                    return Step::say(routing::FULL);
                }
            },
        };
        let old = std::array::from_fn(|field| params[slot_param(slot, field)]);
        let before = self.undo_checkpoint(UndoScope::SynthParams { track_idx: self.track_cursor });
        let changed = if fresh { self.write_slot(slot, &routing::fresh(source, dest)) } else { Vec::new() };
        self.wavetable_mod.last = source;
        self.wavetable_mod.mode = Mode::Holding(Hold { track: self.track_cursor, slot, old, fresh, before });
        Step { changed, say: self.holding_words() }
    }

    /// The held routing, as its slot has it now.
    #[must_use]
    pub fn held_routing(&self) -> Option<Routing> {
        let Mode::Holding(hold) = &self.wavetable_mod.mode else { return None };
        self.slot_routing(hold.slot)
    }

    /// After any input: a gesture the keys have left — the panel no longer
    /// theirs, the track another — is put away. A depth held is kept as
    /// it stands, its undo step with it, as a click elsewhere keeps a
    /// knob's turn; the rest simply close.
    pub fn settle_mod(&mut self, on_panel: bool) {
        let here = on_panel && self.wavetable_panel().is_some();
        let stays = match &self.wavetable_mod.mode {
            Mode::Off => true,
            Mode::Holding(hold) => here && hold.track == self.track_cursor,
            Mode::Table(edit) => here && edit.track == self.track_cursor,
            _ => here,
        };
        if !here {
            self.wavetable_mod.chip = None;
        }
        if stays {
            self.keep_table_cursor_inside();
            return;
        }
        if let Mode::Holding(hold) = std::mem::take(&mut self.wavetable_mod.mode) {
            self.commit_undo(hold.before, "route modulation");
        }
    }

    /// The routing in `slot` of the wavetable panel.
    pub(super) fn slot_routing(&self, slot: usize) -> Option<Routing> {
        Routing::read(self.wavetable_panel()?, slot)
    }

    /// What the status line says while a depth is held.
    fn holding_words(&self) -> Option<String> {
        let r = self.held_routing()?;
        Some(format!("{} \u{00b7} h/l depth, H/L \u{00b1}10 \u{00b7} enter keeps \u{00b7} esc cancels", routing::row_text(&r)))
    }

    /// h/l (or H/L) with a depth held: move it by `delta`, in whole
    /// percents, through nothing to the other side.
    pub fn turn_mod_depth(&mut self, delta: f32) -> Step {
        let Mode::Holding(Hold { slot, .. }) = self.wavetable_mod.mode else { return Step::default() };
        let Some(r) = self.slot_routing(slot) else { return Step::default() };
        let amount = (((r.amount + delta) * 100.0).round() / 100.0).clamp(-1.0, 1.0);
        let changed = self.write_slot(slot, &Routing { amount, ..r });
        Step { changed, say: self.holding_words() }
    }

    /// Enter with a depth held: keep it, as one undo step. A new routing
    /// kept at nothing is not made.
    pub fn keep_mod_depth(&mut self) -> Step {
        let Mode::Holding(hold) = std::mem::take(&mut self.wavetable_mod.mode) else { return Step::default() };
        let amount = self.slot_routing(hold.slot).map_or(0.0, |r| r.amount);
        let mut step = Step::default();
        if hold.fresh && amount == 0.0 {
            step.changed = self.write_knobs(&routing::clearing(hold.slot));
            step.say = Some("no depth \u{00b7} nothing routed".into());
        }
        self.commit_undo(hold.before, "route modulation");
        step
    }

    /// Esc: back out of whichever gesture is going, a held depth put back
    /// as it was before the gesture.
    pub fn cancel_mod(&mut self) -> Step {
        match std::mem::take(&mut self.wavetable_mod.mode) {
            Mode::Holding(hold) => {
                let old: [(usize, f32); slot::COUNT] = std::array::from_fn(|f| (slot_param(hold.slot, f), hold.old[f]));
                Step { changed: self.write_knobs(&old), say: Some("put back as it was".into()) }
            }
            Mode::Carrying(_) => Step::say("put down \u{00b7} nothing routed"),
            _ => Step::default(),
        }
    }

    /// Write `routing` into `slot` of the wavetable panel; the controls it
    /// changed.
    pub(super) fn write_slot(&mut self, slot: usize, routing: &Routing) -> Vec<usize> {
        self.write_knobs(&routing::writes(slot, routing))
    }

    /// Write (control, value) pairs into the wavetable panel; the controls
    /// that changed.
    pub(super) fn write_knobs(&mut self, writes: &[(usize, f32)]) -> Vec<usize> {
        if self.wavetable_panel().is_none() {
            return Vec::new();
        }
        let params = &mut self.tracks[self.track_cursor].synth_params;
        let mut changed = Vec::new();
        for &(index, value) in writes {
            if let Some(at) = params.get_mut(index).filter(|at| **at != value) {
                *at = value;
                changed.push(index);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests;
