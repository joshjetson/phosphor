//! The ruler: the strip above the lanes where the song's sections, tempo
//! changes and time signatures live (Space+T).
//!
//! One row per kind of thing that sits on the song's timeline — sections,
//! tempo, signature, and later the chord track's chords — rows of the same
//! [`RulerRow`], walked with the same cursor and edited with the same
//! letters: `a` add, `d` delete, `y`/`p` copy and paste, Enter hold and
//! move. On the sections row Enter braces the section instead, and the
//! moves that carry a section's music with it are [`super::arrange`]'s.
//!
//! Everything here is UI-free: the cursor, and the edits, each a function
//! from the song's [`TempoMap`] to the next one or a sentence saying why
//! not. The front end owns the keys, the undo step and sending the new map
//! to the engine.

use phosphor_core::tempo_map::{
    bpm_words, MeterPoint, SectionPoint, Signature, TempoMap, TempoPoint, MAX_CENTIBPM, MIN_CENTIBPM,
};

use super::loop_editor::position_words;
use crate::timeline::{grid_after, grid_before};

/// A row of the ruler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerRow {
    Section,
    Tempo,
    Signature,
}

impl RulerRow {
    /// Top to bottom: the song's shape over its tempo over its bars, the
    /// way Logic stacks its arrangement track over the global tracks.
    pub const ALL: [RulerRow; 3] = [RulerRow::Section, RulerRow::Tempo, RulerRow::Signature];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Section => "sections",
            Self::Tempo => "tempo",
            Self::Signature => "sig",
        }
    }

    /// What one thing on this row is called, in a sentence.
    #[must_use]
    pub fn noun(self) -> &'static str {
        match self {
            Self::Section => "section",
            Self::Tempo => "tempo change",
            Self::Signature => "signature",
        }
    }

    /// What bar 1's point on this row is: the song's own tempo or
    /// signature. (No section has to start at bar 1.)
    #[must_use]
    pub fn first_noun(self) -> &'static str {
        match self {
            Self::Section => "section",
            Self::Tempo => "tempo",
            Self::Signature => "signature",
        }
    }

    /// Whether this row's points sit on bar lines only.
    #[must_use]
    pub fn on_bars(self) -> bool {
        matches!(self, Self::Section | Self::Signature)
    }

    fn step(self, delta: isize) -> Self {
        let i = Self::ALL.iter().position(|&r| r == self).unwrap_or(0) as isize;
        Self::ALL[(i + delta).clamp(0, Self::ALL.len() as isize - 1) as usize]
    }
}

/// Points lifted with `y`, their ticks counted from the first.
#[derive(Debug, Clone, PartialEq)]
pub enum RulerClip {
    Tempos(Vec<TempoPoint>),
    Signatures(Vec<MeterPoint>),
}

impl RulerClip {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Tempos(p) => p.len(),
            Self::Signatures(p) => p.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn row(&self) -> RulerRow {
        match self {
            Self::Tempos(_) => RulerRow::Tempo,
            Self::Signatures(_) => RulerRow::Signature,
        }
    }
}

/// The ruler's state: open or not, which row, where the cursor is.
#[derive(Debug, Clone, PartialEq)]
pub struct Ruler {
    /// The strip is up and has the keys.
    pub open: bool,
    pub row: RulerRow,
    /// The cursor, in ticks. Always on the row's grid.
    pub cursor: i64,
    /// The tempo row walks by beats instead of bars (`g`). Signatures are
    /// on bar lines only, so their row always walks by bars.
    pub beats: bool,
    /// A point picked up with Enter, which h/l now carry. Its tick is the
    /// cursor's.
    pub held: bool,
    /// What `y` lifted on the tempo or signature row.
    pub clip: Option<RulerClip>,
    /// What `y` lifted on the sections row: a section with its music.
    pub section_clip: Option<super::arrange::SectionCopy>,
}

impl Default for Ruler {
    fn default() -> Self {
        Self {
            open: false,
            row: RulerRow::Tempo,
            cursor: 0,
            beats: false,
            held: false,
            clip: None,
            section_clip: None,
        }
    }
}

impl Ruler {
    /// Open on the bar the playhead is in, tempo row first.
    pub fn open_at(&mut self, playhead: i64, map: &TempoMap) {
        self.open = true;
        self.held = false;
        self.cursor = map.bar_start(map.bar_at(playhead.max(0)));
    }

    pub fn close(&mut self) {
        self.open = false;
        self.held = false;
    }

    /// The cursor's step on the current row: bar lines, or — on the tempo
    /// row with beats on — the signature's beats.
    fn step(&self, map: &TempoMap, tick: i64) -> Option<i64> {
        (self.beats && self.row == RulerRow::Tempo).then(|| map.signature_at(tick).beat_ticks())
    }

    /// Where h (back) or l (on) takes the cursor. Never before the song.
    ///
    /// A signature being carried walks the bars it leaves behind it — the
    /// signature before it — so every bar it passes stays whole; walked by
    /// its own bars, a 7/8 carried through 4/4 would cut a short bar at
    /// every step.
    #[must_use]
    pub fn next_cursor(&self, map: &TempoMap, forward: bool) -> i64 {
        let without;
        let map = match (self.held, self.row) {
            (true, RulerRow::Signature) => match delete(map, RulerRow::Signature, self.cursor) {
                Ok(rest) => {
                    without = rest;
                    &without
                }
                Err(_) => map,
            },
            _ => map,
        };
        if forward {
            grid_after(map, self.cursor, self.step(map, self.cursor))
        } else {
            grid_before(map, self.cursor, self.step(map, self.cursor - 1)).max(0)
        }
    }

    /// j/k: the next row down or up. A held point stays on its row.
    pub fn change_row(&mut self, down: bool, map: &TempoMap) {
        if self.held {
            return;
        }
        self.row = self.row.step(if down { 1 } else { -1 });
        if self.row.on_bars() {
            // Signatures and sections sit on bar lines: a cursor on a beat
            // goes back to its bar.
            self.cursor = map.bar_start(map.bar_at(self.cursor));
        }
    }

    /// The point under the cursor on the current row, if there is one.
    #[must_use]
    pub fn point_here(&self, map: &TempoMap) -> Option<usize> {
        point_at(map, self.row, self.cursor)
    }
}

// ── The points a row holds ──

/// One kind of thing a ruler row holds — a tempo change, a signature, a
/// section, and later a chord — and the little the row's edits need to
/// know of it: where it is, where the map keeps its kind, and what is in
/// force at a tick. Every edit below, and the arranging moves in
/// [`super::arrange`], is written once against this, so a new row is an
/// impl, not a new copy of each edit.
pub trait RowPoint: Clone {
    /// The row this kind sits on.
    const ROW: RulerRow;
    /// Whether the row holds a value at every tick — a tempo, a signature
    /// — rather than marking places, as sections do. A value row always
    /// has its point at bar 1, the song's own, which no edit takes away;
    /// and a point on it that says what the one before it says, says
    /// nothing. A mark is a thing of its own wherever it is.
    const HOLDS_VALUE: bool = true;
    fn tick(&self) -> i64;
    /// The same point at another tick.
    #[must_use]
    fn at(self, tick: i64) -> Self;
    /// This kind's points in `map`, in order.
    fn of(map: &TempoMap) -> &[Self];
    /// `map` with this kind's points replaced by `points`.
    fn into_map(map: &TempoMap, points: Vec<Self>) -> TempoMap;
    /// A point at `tick` holding whatever is in force there, so a stretch
    /// lifted out of the song takes its tempo, signature or section name
    /// with it. `None` where nothing is.
    fn in_force(map: &TempoMap, tick: i64) -> Option<Self>;
    /// Whether two points say the same thing, wherever they are.
    fn same(&self, other: &Self) -> bool;
}

impl RowPoint for TempoPoint {
    const ROW: RulerRow = RulerRow::Tempo;
    fn tick(&self) -> i64 {
        self.tick
    }
    fn at(self, tick: i64) -> Self {
        Self { tick, ..self }
    }
    fn of(map: &TempoMap) -> &[Self] {
        map.tempos()
    }
    fn into_map(map: &TempoMap, points: Vec<Self>) -> TempoMap {
        map.with_points(points, map.meters().to_vec())
    }
    /// Partway up a ramp, the stair it is on, held.
    fn in_force(map: &TempoMap, tick: i64) -> Option<Self> {
        Some(Self { tick, centibpm: map.centibpm_at(tick), ramp: false })
    }
    fn same(&self, other: &Self) -> bool {
        self.centibpm == other.centibpm && self.ramp == other.ramp
    }
}

impl RowPoint for MeterPoint {
    const ROW: RulerRow = RulerRow::Signature;
    fn tick(&self) -> i64 {
        self.tick
    }
    fn at(self, tick: i64) -> Self {
        Self { tick, ..self }
    }
    fn of(map: &TempoMap) -> &[Self] {
        map.meters()
    }
    fn into_map(map: &TempoMap, points: Vec<Self>) -> TempoMap {
        map.with_points(map.tempos().to_vec(), points)
    }
    fn in_force(map: &TempoMap, tick: i64) -> Option<Self> {
        Some(Self { tick, sig: map.signature_at(tick) })
    }
    fn same(&self, other: &Self) -> bool {
        self.sig == other.sig
    }
}

impl RowPoint for SectionPoint {
    const ROW: RulerRow = RulerRow::Section;
    const HOLDS_VALUE: bool = false;
    fn tick(&self) -> i64 {
        self.tick
    }
    fn at(self, tick: i64) -> Self {
        Self { tick, ..self }
    }
    fn of(map: &TempoMap) -> &[Self] {
        map.sections()
    }
    fn into_map(map: &TempoMap, points: Vec<Self>) -> TempoMap {
        map.clone().with_sections(points, map.end())
    }
    fn in_force(map: &TempoMap, tick: i64) -> Option<Self> {
        map.section_at(tick).map(|i| Self { tick, name: map.sections()[i].name.clone() })
    }
    fn same(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// The index of the point of kind `P` exactly at `tick`.
pub(super) fn index_at<P: RowPoint>(map: &TempoMap, tick: i64) -> Option<usize> {
    P::of(map).iter().position(|p| p.tick() == tick)
}

/// The index of the point on `row` exactly at `tick`.
#[must_use]
pub fn point_at(map: &TempoMap, row: RulerRow, tick: i64) -> Option<usize> {
    match row {
        RulerRow::Section => index_at::<SectionPoint>(map, tick),
        RulerRow::Tempo => index_at::<TempoPoint>(map, tick),
        RulerRow::Signature => index_at::<MeterPoint>(map, tick),
    }
}

/// "bar 5", or "bar 5.3" off the bar line.
#[must_use]
pub fn at_words(map: &TempoMap, tick: i64) -> String {
    format!("bar {}", position_words(map, tick))
}

// ── Edits ──

/// `point` put on its tick: a new one there, or the one already there
/// given `point`'s value by `merge`.
fn put<P: RowPoint>(map: &TempoMap, point: P, merge: impl FnOnce(&mut P, P)) -> TempoMap {
    let mut points = P::of(map).to_vec();
    match points.iter_mut().find(|p| p.tick() == point.tick()) {
        Some(there) => merge(there, point),
        None => points.push(point),
    }
    P::into_map(map, points)
}

/// The tempo at `tick` set to `centibpm` — a new change there, or the one
/// already there given a new value (keeping its ramp).
#[must_use]
pub fn set_tempo(map: &TempoMap, tick: i64, centibpm: u32) -> TempoMap {
    put(map, TempoPoint { tick, centibpm, ramp: false }, |there, new| there.centibpm = new.centibpm)
}

/// The signature from the bar line at `tick` on.
#[must_use]
pub fn set_signature(map: &TempoMap, tick: i64, sig: Signature) -> TempoMap {
    put(map, MeterPoint { tick, sig }, |there, new| *there = new)
}

/// The point on `row` at `tick` taken out. Bar 1's tempo and signature are
/// the song's own and stay; a section boundary taken out hands its bars to
/// the section before it.
pub fn delete(map: &TempoMap, row: RulerRow, tick: i64) -> Result<TempoMap, String> {
    match row {
        RulerRow::Section => remove::<SectionPoint>(map, tick),
        RulerRow::Tempo => remove::<TempoPoint>(map, tick),
        RulerRow::Signature => remove::<MeterPoint>(map, tick),
    }
}

fn remove<P: RowPoint>(map: &TempoMap, tick: i64) -> Result<TempoMap, String> {
    let index = index_at::<P>(map, tick).ok_or_else(|| format!("no {} here", P::ROW.noun()))?;
    if index == 0 && P::HOLDS_VALUE {
        return Err(format!("bar 1 always has a {} \u{00b7} a changes it", P::ROW.first_noun()));
    }
    let mut points = P::of(map).to_vec();
    points.remove(index);
    Ok(P::into_map(map, points))
}

/// Flip the tempo segment the cursor is in between a jump and a ramp to
/// the next change. Says which it became.
pub fn toggle_ramp(map: &TempoMap, tick: i64) -> Result<(TempoMap, bool), String> {
    let index = map.tempo_point_at(tick);
    if index + 1 >= map.tempos().len() {
        return Err("a ramp needs a tempo change after it to ramp to \u{00b7} a adds one".to_string());
    }
    let mut tempos = map.tempos().to_vec();
    tempos[index].ramp = !tempos[index].ramp;
    let ramp = tempos[index].ramp;
    Ok((map.with_points(tempos, map.meters().to_vec()), ramp))
}

/// Carry the point on `row` at `from` to `to`. It cannot pass the points
/// either side of it — two changes never swap places — and bar 1's stay.
/// Sections are not carried this way: Enter on their row braces one, and
/// J/K move one with its music ([`super::arrange`]).
pub fn move_point(map: &TempoMap, row: RulerRow, from: i64, to: i64) -> Result<TempoMap, String> {
    match row {
        RulerRow::Section => Err("sections move with their music \u{00b7} J/K".to_string()),
        RulerRow::Tempo => carry::<TempoPoint>(map, from, to),
        RulerRow::Signature => carry::<MeterPoint>(map, from, to),
    }
}

fn carry<P: RowPoint>(map: &TempoMap, from: i64, to: i64) -> Result<TempoMap, String> {
    let row = P::ROW;
    let index = index_at::<P>(map, from).ok_or_else(|| format!("no {} here", row.noun()))?;
    if index == 0 {
        return Err(format!("bar 1's {} stays at bar 1", row.first_noun()));
    }
    let points = P::of(map);
    let blocker = if to > from {
        points.get(index + 1).filter(|p| to >= p.tick())
    } else {
        Some(&points[index - 1]).filter(|p| to <= p.tick())
    };
    if let Some(p) = blocker {
        return Err(format!("another {} at {}", row.noun(), at_words(map, p.tick())));
    }
    let mut points = points.to_vec();
    points[index] = points[index].clone().at(to);
    Ok(P::into_map(map, points))
}

/// `+`/`-`: the tempo segment under `tick` — the point that starts it —
/// nudged by `delta_centi`, held to 20..=999 bpm. Returns the point's index.
#[must_use]
pub fn nudge(map: &TempoMap, tick: i64, delta_centi: i64) -> (TempoMap, usize) {
    let index = map.tempo_point_at(tick);
    let mut tempos = map.tempos().to_vec();
    let next = i64::from(tempos[index].centibpm) + delta_centi;
    tempos[index].centibpm = next.clamp(i64::from(MIN_CENTIBPM), i64::from(MAX_CENTIBPM)) as u32;
    (map.with_points(tempos, map.meters().to_vec()), index)
}

/// The words for a tempo point: "tempo at bar 17: 128", with "(ramps to
/// 140)" when it glides into the next.
#[must_use]
pub fn tempo_words(map: &TempoMap, index: usize) -> String {
    let point = map.tempos()[index];
    let ramp = match map.tempos().get(index + 1) {
        Some(next) if point.ramp => format!(" (ramps to {})", bpm_words(next.centibpm)),
        _ => String::new(),
    };
    format!("tempo at {}: {}{ramp}", at_words(map, point.tick), bpm_words(point.centibpm))
}

/// When a signature leaves a bar before a later one cut short, the words
/// for the first such bar — said after any signature edit so a short bar
/// is never a surprise.
#[must_use]
pub fn short_bar_words(map: &TempoMap) -> Option<String> {
    let index = (1..map.meters().len()).find(|&i| map.cuts_bar_short(i))?;
    let point = map.meters()[index];
    let bar = map.bar_at(point.tick - 1);
    Some(format!(
        "bar {} is cut short to start the {} at bar {}",
        bar + 1,
        point.sig,
        map.bar_at(point.tick) + 1
    ))
}

// ── Copy and paste ──

/// `y`: the point under the cursor, or — on no point, with the loop brace
/// on — every point on the row inside the brace. Ticks are kept relative to
/// the first, so `p` lays them down with the same spacing.
#[must_use]
pub fn copy(map: &TempoMap, row: RulerRow, cursor: i64, brace: Option<(i64, i64)>) -> Option<RulerClip> {
    let span = match point_at(map, row, cursor) {
        Some(_) => (cursor, cursor + 1),
        None => brace?,
    };
    Some(match row {
        RulerRow::Section => return None,
        RulerRow::Tempo => RulerClip::Tempos(lift(map, span)?),
        RulerRow::Signature => RulerClip::Signatures(lift(map, span)?),
    })
}

/// The points of kind `P` in `from..to`, ticks counted from the first.
fn lift<P: RowPoint>(map: &TempoMap, (from, to): (i64, i64)) -> Option<Vec<P>> {
    let points: Vec<P> = P::of(map).iter().filter(|p| p.tick() >= from && p.tick() < to).cloned().collect();
    let first = points.first()?.tick();
    Some(
        points
            .into_iter()
            .map(|p| {
                let tick = p.tick() - first;
                p.at(tick)
            })
            .collect(),
    )
}

/// How many points `paste` at `at` would land on top of.
#[must_use]
pub fn paste_replaces(map: &TempoMap, clip: &RulerClip, at: i64) -> usize {
    fn count<P: RowPoint>(map: &TempoMap, points: &[P], at: i64) -> usize {
        points.iter().filter(|p| index_at::<P>(map, at + p.tick()).is_some()).count()
    }
    match clip {
        RulerClip::Tempos(points) => count(map, points, at),
        RulerClip::Signatures(points) => count(map, points, at),
    }
}

/// `p`: the lifted points laid down from `at`, replacing any already on
/// their ticks.
#[must_use]
pub fn paste(map: &TempoMap, clip: &RulerClip, at: i64) -> TempoMap {
    fn lay<P: RowPoint>(map: &TempoMap, lifted: &[P], at: i64) -> TempoMap {
        let mut points = P::of(map).to_vec();
        for p in lifted {
            let tick = at + p.tick();
            points.retain(|q| q.tick() != tick);
            points.push(p.clone().at(tick));
        }
        P::into_map(map, points)
    }
    match clip {
        RulerClip::Tempos(points) => lay(map, points, at),
        RulerClip::Signatures(points) => lay(map, points, at),
    }
}

#[cfg(test)]
mod tests;
