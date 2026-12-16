//! The ruler: the strip above the lanes where the song's tempo changes and
//! time signatures live (Space+T).
//!
//! One row per kind of thing that sits on the song's timeline. Tempo and
//! signature today; the arranging work's sections and the chord track's
//! chords are further rows of the same [`RulerRow`], walked with the same
//! cursor and edited with the same letters — `a` add, `d` delete, Enter
//! hold and move, `y`/`p` copy and paste.
//!
//! Everything here is UI-free: the cursor, and the edits, each a function
//! from the song's [`TempoMap`] to the next one or a sentence saying why
//! not. The front end owns the keys, the undo step and sending the new map
//! to the engine.

use phosphor_core::tempo_map::{bpm_words, MeterPoint, Signature, TempoMap, TempoPoint, MAX_CENTIBPM, MIN_CENTIBPM};

use super::loop_editor::position_words;
use crate::timeline::{grid_after, grid_before};

/// A row of the ruler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerRow {
    Tempo,
    Signature,
}

impl RulerRow {
    /// Top to bottom.
    pub const ALL: [RulerRow; 2] = [RulerRow::Tempo, RulerRow::Signature];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Tempo => "tempo",
            Self::Signature => "sig",
        }
    }

    /// What one thing on this row is called, in a sentence.
    #[must_use]
    pub fn noun(self) -> &'static str {
        match self {
            Self::Tempo => "tempo change",
            Self::Signature => "signature",
        }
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
    /// What `y` lifted.
    pub clip: Option<RulerClip>,
}

impl Default for Ruler {
    fn default() -> Self {
        Self { open: false, row: RulerRow::Tempo, cursor: 0, beats: false, held: false, clip: None }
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
        if self.row == RulerRow::Signature {
            // Signatures sit on bar lines: a cursor on a beat goes back to
            // its bar.
            self.cursor = map.bar_start(map.bar_at(self.cursor));
        }
    }

    /// The point under the cursor on the current row, if there is one.
    #[must_use]
    pub fn point_here(&self, map: &TempoMap) -> Option<usize> {
        point_at(map, self.row, self.cursor)
    }
}

/// The index of the point on `row` exactly at `tick`.
#[must_use]
pub fn point_at(map: &TempoMap, row: RulerRow, tick: i64) -> Option<usize> {
    match row {
        RulerRow::Tempo => map.tempos().iter().position(|p| p.tick == tick),
        RulerRow::Signature => map.meters().iter().position(|p| p.tick == tick),
    }
}

/// "bar 5", or "bar 5.3" off the bar line.
#[must_use]
pub fn at_words(map: &TempoMap, tick: i64) -> String {
    format!("bar {}", position_words(map, tick))
}

// ── Edits ──

/// The tempo at `tick` set to `centibpm` — a new change there, or the one
/// already there given a new value (keeping its ramp).
#[must_use]
pub fn set_tempo(map: &TempoMap, tick: i64, centibpm: u32) -> TempoMap {
    let mut tempos = map.tempos().to_vec();
    match tempos.iter_mut().find(|p| p.tick == tick) {
        Some(point) => point.centibpm = centibpm,
        None => tempos.push(TempoPoint { tick, centibpm, ramp: false }),
    }
    TempoMap::new(tempos, map.meters().to_vec())
}

/// The signature from the bar line at `tick` on.
#[must_use]
pub fn set_signature(map: &TempoMap, tick: i64, sig: Signature) -> TempoMap {
    let mut meters = map.meters().to_vec();
    match meters.iter_mut().find(|p| p.tick == tick) {
        Some(point) => point.sig = sig,
        None => meters.push(MeterPoint { tick, sig }),
    }
    TempoMap::new(map.tempos().to_vec(), meters)
}

/// The point on `row` at `tick` taken out. Bar 1's tempo and signature are
/// the song's own and stay.
pub fn delete(map: &TempoMap, row: RulerRow, tick: i64) -> Result<TempoMap, String> {
    let index = point_at(map, row, tick).ok_or_else(|| format!("no {} here", row.noun()))?;
    if index == 0 {
        return Err(match row {
            RulerRow::Tempo => "bar 1 always has a tempo \u{00b7} a changes it".to_string(),
            RulerRow::Signature => "bar 1 always has a signature \u{00b7} a changes it".to_string(),
        });
    }
    let mut tempos = map.tempos().to_vec();
    let mut meters = map.meters().to_vec();
    match row {
        RulerRow::Tempo => {
            tempos.remove(index);
        }
        RulerRow::Signature => {
            meters.remove(index);
        }
    }
    Ok(TempoMap::new(tempos, meters))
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
    Ok((TempoMap::new(tempos, map.meters().to_vec()), ramp))
}

/// Carry the point on `row` at `from` to `to`. It cannot pass the points
/// either side of it — two changes never swap places — and bar 1's stay.
pub fn move_point(map: &TempoMap, row: RulerRow, from: i64, to: i64) -> Result<TempoMap, String> {
    let index = point_at(map, row, from).ok_or_else(|| format!("no {} here", row.noun()))?;
    if index == 0 {
        return Err(format!("bar 1's {} stays at bar 1", if row == RulerRow::Tempo { "tempo" } else { "signature" }));
    }
    let ticks: Vec<i64> = match row {
        RulerRow::Tempo => map.tempos().iter().map(|p| p.tick).collect(),
        RulerRow::Signature => map.meters().iter().map(|p| p.tick).collect(),
    };
    let blocker = if to > from { ticks.get(index + 1).filter(|&&t| to >= t) } else { Some(&ticks[index - 1]).filter(|&&t| to <= t) };
    if let Some(&at) = blocker {
        return Err(format!("another {} at {}", row.noun(), at_words(map, at)));
    }
    let mut tempos = map.tempos().to_vec();
    let mut meters = map.meters().to_vec();
    match row {
        RulerRow::Tempo => tempos[index].tick = to,
        RulerRow::Signature => meters[index].tick = to,
    }
    Ok(TempoMap::new(tempos, meters))
}

/// `+`/`-`: the tempo segment under `tick` — the point that starts it —
/// nudged by `delta_centi`, held to 20..=999 bpm. Returns the point's index.
#[must_use]
pub fn nudge(map: &TempoMap, tick: i64, delta_centi: i64) -> (TempoMap, usize) {
    let index = map.tempo_point_at(tick);
    let mut tempos = map.tempos().to_vec();
    let next = i64::from(tempos[index].centibpm) + delta_centi;
    tempos[index].centibpm = next.clamp(i64::from(MIN_CENTIBPM), i64::from(MAX_CENTIBPM)) as u32;
    (TempoMap::new(tempos, map.meters().to_vec()), index)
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

/// `y`: the point under the cursor, or — on no point, with the loop brace
/// on — every point on the row inside the brace. Ticks are kept relative to
/// the first, so `p` lays them down with the same spacing.
#[must_use]
pub fn copy(map: &TempoMap, row: RulerRow, cursor: i64, brace: Option<(i64, i64)>) -> Option<RulerClip> {
    let (from, to) = match point_at(map, row, cursor) {
        Some(_) => (cursor, cursor + 1),
        None => brace?,
    };
    let inside = |tick: i64| tick >= from && tick < to;
    let clip = match row {
        RulerRow::Tempo => {
            let points: Vec<TempoPoint> = map.tempos().iter().filter(|p| inside(p.tick)).copied().collect();
            let first = points.first()?.tick;
            RulerClip::Tempos(points.into_iter().map(|p| TempoPoint { tick: p.tick - first, ..p }).collect())
        }
        RulerRow::Signature => {
            let points: Vec<MeterPoint> = map.meters().iter().filter(|p| inside(p.tick)).copied().collect();
            let first = points.first()?.tick;
            RulerClip::Signatures(points.into_iter().map(|p| MeterPoint { tick: p.tick - first, ..p }).collect())
        }
    };
    Some(clip)
}

/// How many points `paste` at `at` would land on top of.
#[must_use]
pub fn paste_replaces(map: &TempoMap, clip: &RulerClip, at: i64) -> usize {
    match clip {
        RulerClip::Tempos(points) => points.iter().filter(|p| point_at(map, RulerRow::Tempo, at + p.tick).is_some()).count(),
        RulerClip::Signatures(points) => {
            points.iter().filter(|p| point_at(map, RulerRow::Signature, at + p.tick).is_some()).count()
        }
    }
}

/// `p`: the lifted points laid down from `at`, replacing any already on
/// their ticks.
#[must_use]
pub fn paste(map: &TempoMap, clip: &RulerClip, at: i64) -> TempoMap {
    let mut tempos = map.tempos().to_vec();
    let mut meters = map.meters().to_vec();
    match clip {
        RulerClip::Tempos(points) => {
            for p in points {
                let tick = at + p.tick;
                tempos.retain(|q| q.tick != tick);
                tempos.push(TempoPoint { tick, ..*p });
            }
        }
        RulerClip::Signatures(points) => {
            for p in points {
                let tick = at + p.tick;
                meters.retain(|q| q.tick != tick);
                meters.push(MeterPoint { tick, ..*p });
            }
        }
    }
    TempoMap::new(tempos, meters)
}

#[cfg(test)]
mod tests;
