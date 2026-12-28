//! The control picker a lane's `c` opens: every control on the track a
//! lane can draw, the ones already drawn first, then the mix, the
//! instrument's knobs and each effect's — a plugin's as its panel lists
//! them — with `/` to find one by name in a long list.
//!
//! Made once, when it opens, from the track as it is: the same tapers that
//! decide whether a lane can draw a control decide what is listed, so the
//! picker never offers what an edit would refuse.

use super::{name, taper, Param};
use crate::lfo::Target;
use crate::state::control_search::ControlSearch;
use crate::state::NavState;

/// One line of the picker.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub param: Param,
    /// What the control is called: `cutoff`, `rvb mix`, `send a`.
    pub label: String,
    /// Where it lives: `drawn`, `mix`, the instrument's or an effect's
    /// name — the heading it is listed under.
    pub group: String,
}

/// The picker while it is up.
#[derive(Debug, Clone, PartialEq)]
pub struct Picker {
    /// The track it picks for, by its place in the list.
    pub track: usize,
    pub choices: Vec<Choice>,
    pub cursor: usize,
    /// A `/` search under way.
    pub search: Option<ControlSearch>,
}

impl Picker {
    /// The picker for track `track` of `nav`, its cursor on the control
    /// the lane shows now.
    #[must_use]
    pub fn new(nav: &NavState, track: usize) -> Self {
        let choices = choices(nav, track);
        let shown = nav.tracks.get(track).map(super::shown_param);
        let cursor = choices.iter().position(|c| Some(c.param) == shown).unwrap_or(0);
        Self { track, choices, cursor, search: None }
    }

    /// One line down or up; it stops at either end.
    pub fn step(&mut self, down: bool) {
        let last = self.choices.len().saturating_sub(1);
        self.cursor = if down { (self.cursor + 1).min(last) } else { self.cursor.saturating_sub(1) };
    }

    /// The cursor on the next line whose name holds what the search has
    /// typed, from the cursor on — or back, `forward` false.
    pub fn find(&mut self, forward: bool, from_next: bool) {
        let Some(search) = &self.search else { return };
        let names: Vec<String> = self.choices.iter().map(|c| format!("{} {}", c.group, c.label)).collect();
        let len = names.len().max(1);
        let from = if from_next { (self.cursor + if forward { 1 } else { len - 1 }) % len } else { self.cursor };
        if let Some(at) = search.find(&names, from, forward) {
            self.cursor = at;
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<&Choice> {
        self.choices.get(self.cursor)
    }
}

/// Every control on track `index` a lane can draw, as the picker lists it.
#[must_use]
pub fn choices(nav: &NavState, index: usize) -> Vec<Choice> {
    let Some(track) = nav.tracks.get(index) else { return Vec::new() };
    let mut out = Vec::new();
    let push = |out: &mut Vec<Choice>, param: Param, group: &str| {
        if taper(track, param).is_ok() && !out.iter().any(|c: &Choice| c.param == param) {
            out.push(Choice { param, label: name(track, param), group: group.to_string() });
        }
    };
    // Drawn lanes by the control each drives now: a lane waiting for
    // another instrument is not this one's control of the same number.
    for i in 0..track.automation.len() {
        if track.automation.get(i).is_some_and(|l| !l.points.is_empty()) {
            if let Some(param) = super::resolved(track, i) {
                push(&mut out, param, "drawn");
            }
        }
    }
    push(&mut out, Param::Control(Target::Volume), "mix");
    push(&mut out, Param::Control(Target::Pan), "mix");
    for slot in phosphor_core::fx::ReturnSlot::all().filter(|&s| nav.return_row(s).is_some()) {
        push(&mut out, Param::Control(Target::Send(slot)), "mix");
    }
    push(&mut out, Param::Mute, "mix");
    let instrument = track.instrument_type.map_or_else(String::new, |i| i.label().to_lowercase());
    for param in 0..track.synth_params.len() {
        push(&mut out, Param::Control(Target::Instrument(param)), &instrument);
    }
    for (slot, fx) in track.fx_chain.iter().enumerate() {
        let group = format!("fx {} {}", slot + 1, fx.fx_type.short());
        for param in 0..fx.params.len() {
            push(&mut out, Param::Control(Target::Effect { slot, param }), &group);
        }
    }
    out
}
