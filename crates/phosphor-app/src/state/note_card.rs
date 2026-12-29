//! The piano roll's tool cards: quantize (Space+Q), groove (`;`) and the
//! note tools with settings — invert, strum, humanize, velocity,
//! overlaps, select by — each a short list of rows over the roll.
//!
//! One card for all of them, so they behave alike: j/k pick a row, h/l
//! change it (H/L by more), Enter applies from any row, Esc puts the clip
//! back as it was. While a card is up the clip plays what it would do —
//! the front end runs [`Card::apply`] on the notes as they stood when the
//! card opened, every time a row changes — so the player hears the result
//! before keeping it, and one undo step takes it back after.
//!
//! The settings are remembered while the app runs (the next `Q` uses the
//! last quantize), never saved: they are how the player likes to work,
//! not part of the song.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::groove::{Groove, DETENTS, MAX_SWING, MIN_SWING};

use crate::note_tools::{self, Humanize, Pivot, Quantize, SelectBy, GRIDS};
use crate::state::groove::{ms_to_ticks, ticks_to_ms, MAX_SHIFT_MS, SWING_GRIDS};

/// Which card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Quantize,
    Groove,
    Invert,
    Strum,
    Humanize,
    Velocity,
    Overlaps,
    SelectBy,
}

impl Card {
    /// The card's name, on its frame and in the mode tag.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Quantize => "quantize",
            Self::Groove => "groove",
            Self::Invert => "invert",
            Self::Strum => "strum",
            Self::Humanize => "humanize",
            Self::Velocity => "velocity",
            Self::Overlaps => "overlaps",
            Self::SelectBy => "select by",
        }
    }

    /// The mode tag while it is up.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Quantize => "-- QUANTIZE --",
            Self::Groove => "-- GROOVE --",
            Self::SelectBy => "-- SELECT --",
            _ => "-- NOTE TOOL --",
        }
    }
}

/// The note tools with no settings, which run at once from the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direct {
    Glue,
    Reverse,
    /// The played timing back: a quantize of nothing of the way.
    PlayedBack,
}

/// What "select by" picks by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickBy {
    Pitch,
    Velocity,
    Nth,
}

/// Every card's settings, kept for the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSettings {
    pub quantize: Quantize,
    pub groove: Groove,
    pub pivot_cursor: bool,
    pub invert_in_scale: bool,
    pub strum_ms: u8,
    pub strum_up: bool,
    pub human_ms: u8,
    pub human_vel: u8,
    pub vel_set: Option<u8>,
    pub vel_scale: u16,
    pub mono: bool,
    pub pick_by: PickBy,
    pub pick_velocity: u8,
    pub pick_nth: usize,
    pub pick_from: usize,
}

impl Default for CardSettings {
    fn default() -> Self {
        Self {
            quantize: Quantize::on(3),
            groove: Groove::straight(SWING_GRIDS[0].1),
            pivot_cursor: false,
            invert_in_scale: true,
            strum_ms: 15,
            strum_up: true,
            human_ms: 10,
            human_vel: 8,
            vel_set: None,
            vel_scale: 100,
            mono: false,
            pick_by: PickBy::Pitch,
            pick_velocity: 64,
            pick_nth: 2,
            pick_from: 0,
        }
    }
}

/// The card while it is up: which, the row its cursor is on, and what the
/// clip was when it opened — what every preview starts again from and
/// what Esc puts back.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenCard {
    pub card: Card,
    pub row: usize,
    /// The clip's notes and groove as the card found them.
    pub base: Vec<NoteSnapshot>,
    pub base_groove: Option<Groove>,
    /// The notes it acts on, by their place in `base`; `whole` when that
    /// is every note because nothing was picked.
    pub target: Vec<usize>,
    pub whole: bool,
    /// The humanize's one draw.
    pub seed: u64,
    /// The song where the target is, as the card opened on it.
    pub ctx: CardContext,
    /// What the last preview changed, for the card's foot line.
    pub changed: usize,
}

/// One row of a card: its name, its value in words, and whether it means
/// anything now (a swing on a triplet grid does not).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    pub live: bool,
}

fn row(label: &'static str, value: impl Into<String>) -> Row {
    Row { label, value: value.into(), live: true }
}

/// What the card needs from the song to say and do its work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardContext {
    /// The clip's content, in ticks.
    pub len: i64,
    /// The stretch a reverse turns over: the highlight's columns, or the
    /// clip.
    pub span: (i64, i64),
    /// The scale in force where the target starts (0 when none).
    pub mask: u16,
    pub cursor_note: u8,
    pub bpm: f64,
}

/// The two words of a switch.
fn either(on: bool, yes: &'static str, no: &'static str) -> &'static str {
    if on { yes } else { no }
}

/// `v` stepped `dir` along `list`, held at its ends: the next detent past
/// a value between two.
fn detent(list: &[u8], v: u8, dir: i32) -> u8 {
    if dir > 0 {
        list.iter().copied().find(|&d| d > v).unwrap_or(v)
    } else {
        list.iter().rev().copied().find(|&d| d < v).unwrap_or(v)
    }
}

fn nudge(v: i64, dir: i32, by: i64, lo: i64, hi: i64) -> i64 {
    (v + i64::from(dir) * by).clamp(lo, hi)
}

impl CardSettings {
    /// The rows of `card`, the last one always "apply".
    #[must_use]
    pub fn rows(&self, card: Card, ctx: &CardContext) -> Vec<Row> {
        let mut rows = match card {
            Card::Quantize => {
                let q = &self.quantize;
                vec![
                    row("grid", q.grid_word()),
                    Row { live: !q.triplet(), ..row("swing", if q.triplet() { "\u{2014}".to_string() } else { swing_words(q.swing) }) },
                    row("strength", format!("{}%", q.strength)),
                    row("ends", either(q.ends, "snap", "keep")),
                ]
            }
            Card::Groove => {
                let g = &self.groove;
                let grid = SWING_GRIDS.iter().find(|(_, t)| *t == g.step).map_or("1/16", |(w, _)| w);
                vec![
                    row("swing", swing_words(g.swing)),
                    row("on", grid),
                    row("push", format!("{:+} ms", ticks_to_ms(i64::from(g.shift), ctx.bpm))),
                ]
            }
            Card::Invert => vec![
                row("pivot", either(self.pivot_cursor, "cursor row", "middle")),
                Row { live: ctx.mask != 0, ..row("in", if ctx.mask == 0 { "semitones" } else { either(self.invert_in_scale, "the scale", "semitones") }) },
            ],
            Card::Strum => vec![
                row("each note", format!("{} ms", self.strum_ms)),
                row("from", either(self.strum_up, "low up", "high down")),
            ],
            Card::Humanize => vec![
                row("timing", format!("\u{00b1}{} ms", self.human_ms)),
                row("velocity", format!("\u{00b1}{}", self.human_vel)),
            ],
            Card::Velocity => vec![
                row("set", self.vel_set.map_or("as played".to_string(), |v| v.to_string())),
                row("scale", format!("{}%", self.vel_scale)),
            ],
            Card::Overlaps => vec![row("cut", either(self.mono, "to one line", "per key"))],
            Card::SelectBy => {
                let by = match self.pick_by {
                    PickBy::Pitch => "the cursor's key",
                    PickBy::Velocity => "velocity",
                    PickBy::Nth => "every nth",
                };
                let mut rows = vec![row("by", by)];
                match self.pick_by {
                    PickBy::Pitch => rows.push(row("key", phosphor_midi::note::note_name(ctx.cursor_note))),
                    PickBy::Velocity => rows.push(row("at least", self.pick_velocity.to_string())),
                    PickBy::Nth => {
                        rows.push(row("every", self.pick_nth.to_string()));
                        rows.push(row("from", (self.pick_from % self.pick_nth.max(1) + 1).to_string()));
                    }
                }
                rows
            }
        };
        rows.push(row("apply", "enter"));
        rows
    }

    /// Row `at` of `card` turned one way (`dir` is -1 or 1), `big` for the
    /// capitals' stride.
    pub fn adjust(&mut self, card: Card, at: usize, dir: i32, big: bool, ctx: &CardContext) {
        match (card, at) {
            (Card::Quantize, 0) => {
                self.quantize.grid = nudge(self.quantize.grid as i64, dir, 1, 0, GRIDS.len() as i64 - 1) as usize;
            }
            (Card::Quantize, 1) if !self.quantize.triplet() => self.quantize.swing = swing_turn(self.quantize.swing, dir, big),
            (Card::Quantize, 2) => {
                let by = if big { 25 } else { 5 };
                self.quantize.strength = nudge(i64::from(self.quantize.strength), dir, by, 0, 100) as u8;
            }
            (Card::Quantize, 3) => self.quantize.ends = !self.quantize.ends,
            (Card::Groove, 0) => self.groove.swing = swing_turn(self.groove.swing, dir, big),
            (Card::Groove, 1) => {
                let next = SWING_GRIDS.iter().position(|(_, t)| *t == self.groove.step).map_or(0, |i| (i + 1) % SWING_GRIDS.len());
                self.groove.step = SWING_GRIDS[next].1;
            }
            (Card::Groove, 2) => {
                let ms = ticks_to_ms(i64::from(self.groove.shift), ctx.bpm);
                let ms = nudge(i64::from(ms), dir, if big { 5 } else { 1 }, -i64::from(MAX_SHIFT_MS), i64::from(MAX_SHIFT_MS));
                self.groove.shift = ms_to_ticks(ms as f64, ctx.bpm) as i32;
            }
            (Card::Invert, 0) => self.pivot_cursor = !self.pivot_cursor,
            (Card::Invert, 1) => self.invert_in_scale = !self.invert_in_scale,
            (Card::Strum, 0) => self.strum_ms = nudge(i64::from(self.strum_ms), dir, if big { 10 } else { 1 }, 1, 100) as u8,
            (Card::Strum, 1) => self.strum_up = !self.strum_up,
            (Card::Humanize, 0) => self.human_ms = nudge(i64::from(self.human_ms), dir, if big { 10 } else { 1 }, 0, 50) as u8,
            (Card::Humanize, 1) => self.human_vel = nudge(i64::from(self.human_vel), dir, if big { 10 } else { 1 }, 0, 40) as u8,
            (Card::Velocity, 0) => {
                let v = i64::from(self.vel_set.unwrap_or(0));
                let v = nudge(v, dir, if big { 16 } else { 1 }, 0, 127);
                self.vel_set = (v > 0).then_some(v as u8);
            }
            (Card::Velocity, 1) => self.vel_scale = nudge(i64::from(self.vel_scale), dir, if big { 25 } else { 5 }, 25, 200) as u16,
            (Card::Overlaps, 0) => self.mono = !self.mono,
            (Card::SelectBy, 0) => {
                const ALL: [PickBy; 3] = [PickBy::Pitch, PickBy::Velocity, PickBy::Nth];
                let at = ALL.iter().position(|&p| p == self.pick_by).unwrap_or(0) as i64;
                self.pick_by = ALL[nudge(at, dir, 1, 0, 2) as usize];
            }
            (Card::SelectBy, 1) => match self.pick_by {
                PickBy::Pitch => {}
                PickBy::Velocity => {
                    self.pick_velocity = nudge(i64::from(self.pick_velocity), dir, if big { 16 } else { 1 }, 1, 127) as u8;
                }
                PickBy::Nth => self.pick_nth = nudge(self.pick_nth as i64, dir, 1, 2, 16) as usize,
            },
            (Card::SelectBy, 2) => self.pick_from = nudge(self.pick_from as i64, dir, 1, 0, self.pick_nth as i64 - 1) as usize,
            _ => {}
        }
    }

    /// What "select by" keeps, as the tool's words.
    #[must_use]
    pub fn select_by(&self, cursor_note: u8) -> SelectBy {
        match self.pick_by {
            PickBy::Pitch => SelectBy::Pitch(cursor_note),
            PickBy::Velocity => SelectBy::VelocityAtLeast(self.pick_velocity),
            PickBy::Nth => SelectBy::EveryNth { n: self.pick_nth, from: self.pick_from },
        }
    }
}

/// A swing in words: "off" at straight.
fn swing_words(swing: u8) -> String {
    if swing <= MIN_SWING { "off (50)".to_string() } else { format!("{swing}%") }
}

/// A swing a step on, or to the next MPC detent with the capitals.
fn swing_turn(swing: u8, dir: i32, big: bool) -> u8 {
    if big {
        detent(&DETENTS, swing, dir)
    } else {
        nudge(i64::from(swing), dir, 1, i64::from(MIN_SWING), i64::from(MAX_SWING)) as u8
    }
}

/// What a card did, for its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// How many notes (or chords, for a strum) changed.
    pub changed: usize,
    /// The target's notes after, by their places.
    pub target: Vec<usize>,
}

impl Card {
    /// Run the card on `notes` — the clip's, as the card found them — at
    /// `target`, with `settings`. A groove or "select by" moves no note.
    #[must_use]
    pub fn apply(self, s: &CardSettings, notes: &mut Vec<NoteSnapshot>, target: &[usize], seed: u64, ctx: &CardContext) -> Applied {
        let ms = |ms: u8| ms_to_ticks(f64::from(ms), ctx.bpm);
        let (changed, target) = match self {
            Self::Quantize => note_tools::quantize(notes, target, s.quantize, ctx.len),
            Self::Groove => (0, target.to_vec()),
            Self::Invert => {
                let pivot = if s.pivot_cursor { Pivot::Note(ctx.cursor_note) } else { Pivot::Centre };
                let mask = if s.invert_in_scale { ctx.mask } else { 0 };
                (note_tools::invert(notes, target, pivot, mask), target.to_vec())
            }
            Self::Strum => (note_tools::strum(notes, target, ms(s.strum_ms), s.strum_up), target.to_vec()),
            Self::Humanize => {
                let h = Humanize { timing: ms(s.human_ms), velocity: s.human_vel, seed };
                (note_tools::humanize(notes, target, h, ctx.len), target.to_vec())
            }
            Self::Velocity => (note_tools::velocity(notes, target, s.vel_set, s.vel_scale), target.to_vec()),
            Self::Overlaps => note_tools::overlaps(notes, target, s.mono),
            Self::SelectBy => {
                let kept = note_tools::select_by(notes, target, s.select_by(ctx.cursor_note));
                (kept.len(), kept)
            }
        };
        Applied { changed, target }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTX: CardContext = CardContext { len: 3840, span: (0, 3840), mask: 0, cursor_note: 60, bpm: 120.0 };

    #[test]
    fn every_card_ends_on_apply_and_fits_a_small_screen() {
        let s = CardSettings::default();
        for card in [Card::Quantize, Card::Groove, Card::Invert, Card::Strum, Card::Humanize, Card::Velocity, Card::Overlaps, Card::SelectBy] {
            let rows = s.rows(card, &CTX);
            assert_eq!(rows.last().map(|r| r.label), Some("apply"));
            // 16 rows of terminal: the card's frame, its rows and a hint.
            assert!(rows.len() <= 6, "{} has {} rows", card.title(), rows.len());
            for r in &rows {
                assert!(r.label.len() + r.value.chars().count() + 6 <= 40, "{}: {} {}", card.title(), r.label, r.value);
            }
        }
    }

    #[test]
    fn the_capitals_walk_the_mpc_detents() {
        let mut s = CardSettings::default();
        s.adjust(Card::Quantize, 1, 1, true, &CTX);
        assert_eq!(s.quantize.swing, 54);
        s.quantize.swing = 60;
        s.adjust(Card::Quantize, 1, 1, true, &CTX);
        assert_eq!(s.quantize.swing, 62, "a value between two goes to the next");
        s.adjust(Card::Quantize, 1, -1, false, &CTX);
        assert_eq!(s.quantize.swing, 61);
        for _ in 0..10 {
            s.adjust(Card::Quantize, 1, 1, true, &CTX);
        }
        assert_eq!(s.quantize.swing, MAX_SWING);
    }

    #[test]
    fn swing_is_dead_on_a_triplet_grid() {
        let mut s = CardSettings::default();
        s.quantize.grid = GRIDS.iter().position(|(w, _)| *w == "1/8T").unwrap();
        assert!(!s.rows(Card::Quantize, &CTX)[1].live);
        s.adjust(Card::Quantize, 1, 1, false, &CTX);
        assert_eq!(s.quantize.swing, MIN_SWING);
    }

    #[test]
    fn the_push_turns_in_milliseconds_and_stops_at_thirty() {
        let mut s = CardSettings::default();
        for _ in 0..8 {
            s.adjust(Card::Groove, 2, 1, true, &CTX);
        }
        assert_eq!(ticks_to_ms(i64::from(s.groove.shift), 120.0), MAX_SHIFT_MS);
        assert_eq!(s.rows(Card::Groove, &CTX)[2].value, "+30 ms");
    }

    #[test]
    fn velocity_set_steps_out_of_as_played_and_back() {
        let mut s = CardSettings::default();
        s.adjust(Card::Velocity, 0, 1, false, &CTX);
        assert_eq!(s.vel_set, Some(1));
        s.adjust(Card::Velocity, 0, -1, false, &CTX);
        assert_eq!(s.vel_set, None);
    }
}
