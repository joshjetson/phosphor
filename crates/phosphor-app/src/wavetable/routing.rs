//! The wavetable synth's matrix as the screen reads and writes it: which
//! slot routes which source onto which knob, how far a knob's routings can
//! move it, the words a routing is shown in, and the writes that add one.
//!
//! A slot is read and written by the synth's own [`Routing`]
//! (`phosphor_dsp::wavetable::matrix`), the reading its plan plays, so a
//! routing the screen adds is one the voice plays — saved, undone and
//! copied with the panel like any knob.

pub use phosphor_dsp::wavetable::matrix::{Routing, Source};
use phosphor_dsp::wavetable::panel::{osc, osc_of, slot, slot_param, SLOTS};
use phosphor_dsp::wavetable::PARAM_NAMES;

/// The sources the chip strip offers, in its order: the per-note shapes a
/// player reaches for first.
pub const CHIPS: [Source; 10] = [
    Source::Env2,
    Source::Env3,
    Source::Lfo1,
    Source::Lfo2,
    Source::Lfo3,
    Source::Lfo4,
    Source::Macro1,
    Source::Macro2,
    Source::Macro3,
    Source::Macro4,
];

/// A chip's two letters: `E2`, `L1`, `M4`.
#[must_use]
pub fn chip_label(source: Source) -> String {
    let name = source_name(source);
    let letter = name.chars().next().unwrap_or(' ').to_ascii_uppercase();
    format!("{letter}{}", name.chars().last().unwrap_or(' '))
}

/// Every source a slot can listen to, in the source list's order: all but
/// "off".
#[must_use]
pub fn sources() -> &'static [Source] {
    &Source::ALL[1..]
}

/// A source's name: `lfo 1`, `mod whl`.
#[must_use]
pub fn source_name(source: Source) -> &'static str {
    Source::LABELS[source as usize]
}

/// A routing in its slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub slot: usize,
    pub routing: Routing,
}

/// Every slot of `params` that routes something somewhere, in order.
pub fn routings(params: &[f32]) -> impl Iterator<Item = Placed> + '_ {
    (0..SLOTS).filter_map(|slot| Routing::read(params, slot).map(|routing| Placed { slot, routing }))
}

/// The first slot with nothing in it.
#[must_use]
pub fn free_slot(params: &[f32]) -> Option<usize> {
    (0..SLOTS).find(|&s| Routing::read(params, s).is_none())
}

/// The routing of `source` onto `dest`, if there is one: the one a second
/// pick of the same source edits rather than doubles.
#[must_use]
pub fn existing(params: &[f32], source: Source, dest: usize) -> Option<Placed> {
    routings(params).find(|p| p.routing.source == source && p.routing.dest == dest)
}

/// The depth a new routing starts at: enough to hear at once, so Enter
/// alone makes a routing worth having.
pub const START_AMOUNT: f32 = 0.25;

/// A new routing of `source` onto `dest`: at its starting depth, the way
/// the source moves by nature — an LFO, the bend, the key, unison and the
/// random draw either side; an envelope, a macro, velocity, the wheel and
/// pressure one way — on, with no via.
#[must_use]
pub fn fresh(source: Source, dest: usize) -> Routing {
    Routing {
        source,
        dest,
        amount: START_AMOUNT,
        via: Source::Off,
        via_amount: 0.0,
        bipolar: source.is_bipolar() || source == Source::Random,
        on: true,
    }
}

/// The controls that make slot `slot_index` hold `routing`, as (control,
/// value) pairs: every control of the slot.
#[must_use]
pub fn writes(slot_index: usize, routing: &Routing) -> [(usize, f32); slot::COUNT] {
    let knobs = routing.knobs();
    std::array::from_fn(|field| (slot_param(slot_index, field), knobs[field]))
}

/// The controls that empty slot `slot_index`, as the Init patch leaves
/// every slot.
#[must_use]
pub fn clearing(slot_index: usize) -> [(usize, f32); slot::COUNT] {
    let init = phosphor_dsp::wavetable::bank::patch(0);
    std::array::from_fn(|field| (slot_param(slot_index, field), init[slot_param(slot_index, field)]))
}

/// Why `source` cannot be routed onto `dest`, in plain words, or `None`
/// where it can: unison spread moves only a position.
#[must_use]
pub fn refusal(source: Source, dest: usize) -> Option<&'static str> {
    (source == Source::Spread && !matches!(osc_of(dest), Some((_, osc::POS))))
        .then_some("unison only spreads wavetable position \u{00b7} pick it on a position knob")
}

/// What the screen says when every slot is taken.
pub const FULL: &str = "all 32 mod slots are in use \u{00b7} remove one in the routings list (A) first";

/// An amount as the screen writes it: `+35%`, `-8%`.
#[must_use]
pub fn percent(amount: f32) -> String {
    format!("{:+.0}%", amount * 100.0)
}

/// How far `routing` can move its knob from where the knob is set, in the
/// knob's travel, low and high: one way on a unipolar slot, either on a
/// bipolar one. A via source and unison spread only ever narrow it.
#[must_use]
pub fn reach(routing: &Routing) -> (f32, f32) {
    let a = routing.amount;
    if routing.bipolar { (-a.abs(), a.abs()) } else { (a.min(0.0), a.max(0.0)) }
}

/// Everything the matrix routes onto one knob, gathered in one pass.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Onto {
    /// Routings that name it, muted ones too.
    pub count: usize,
    /// Of those, the ones switched on.
    pub on: usize,
    /// How far the live ones (on, and with an amount) can move it, summed.
    pub low: f32,
    pub high: f32,
    /// The first live routing's source: the colour its reach is drawn in.
    pub source: Option<Source>,
}

impl Onto {
    fn add(&mut self, r: &Routing) {
        self.count += 1;
        if r.on {
            self.on += 1;
        }
        if r.on && r.amount != 0.0 {
            let (low, high) = reach(r);
            self.low += low;
            self.high += high;
            self.source.get_or_insert(r.source);
        }
    }

    /// The range the live routings can move the knob over, set at `value`:
    /// knob positions low to high, inside its travel — `None` with none live.
    #[must_use]
    pub fn range(&self, value: f32) -> Option<(f32, f32)> {
        self.source.map(|_| ((value + self.low).clamp(0.0, 1.0), (value + self.high).clamp(0.0, 1.0)))
    }

    /// What the knob's name carries: `◆`, with the count past one (`◆2`),
    /// a hollow `◇` while every routing onto it is muted, nothing where
    /// none is.
    #[must_use]
    pub fn mark(&self) -> String {
        let diamond = if self.on > 0 { '\u{25c6}' } else { '\u{25c7}' };
        match self.count {
            0 => String::new(),
            1 => diamond.to_string(),
            n => format!("{diamond}{n}"),
        }
    }
}

/// What the matrix routes onto each control of `params`, by index: one
/// pass over the slots, for a screen that asks of every knob it draws.
#[must_use]
pub fn onto_each(params: &[f32]) -> Vec<Onto> {
    let mut each = vec![Onto::default(); params.len()];
    for p in routings(params) {
        if let Some(onto) = each.get_mut(p.routing.dest) {
            onto.add(&p.routing);
        }
    }
    each
}

/// What the matrix routes onto `dest` alone.
#[must_use]
pub fn onto(params: &[f32], dest: usize) -> Onto {
    let mut onto = Onto::default();
    routings(params).filter(|p| p.routing.dest == dest).for_each(|p| onto.add(&p.routing));
    onto
}

/// The status line for a knob: `f1 cut · lfo 1 +35% · env 2 +20%`, a
/// muted routing marked `(off)`. Empty where nothing routes onto it.
#[must_use]
pub fn summary(params: &[f32], dest: usize) -> String {
    let parts: Vec<String> = routings(params)
        .map(|p| p.routing)
        .filter(|r| r.dest == dest)
        .map(|r| format!("{} {}{}", source_name(r.source), percent(r.amount), if r.on { "" } else { " (off)" }))
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    format!("{} \u{00b7} {}", PARAM_NAMES[dest], parts.join(" \u{00b7} "))
}

/// A routing as a row of the routings list: `lfo 1 → f1 cut · +35% · bi`,
/// then its via source and amount where it has one.
#[must_use]
pub fn row_text(r: &Routing) -> String {
    let mut text = format!(
        "{} \u{2192} {} \u{00b7} {} \u{00b7} {}",
        source_name(r.source),
        PARAM_NAMES[r.dest],
        percent(r.amount),
        if r.bipolar { "bi" } else { "uni" }
    );
    if r.via != Source::Off {
        text.push_str(&format!(" \u{00b7} via {} {:.0}%", source_name(r.via), r.via_amount * 100.0));
    }
    text
}

#[cfg(test)]
mod tests;
