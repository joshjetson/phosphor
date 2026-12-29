//! Loop region editor — the brace between the loop markers.
//!
//! Tick-native. The markers used to live in whole bars, which made the
//! brace a song-form tool and nothing else; a player who wants to chop a
//! quarter of a bar and run it needs the markers to move on a finer grid.
//! The grid is a setting the editor carries (`g` cycles it): bar, beat,
//! eighth, sixteenth, thirty-second. Whatever the grid, the region can never
//! shrink below one thirty-second — the smallest thing worth lifting, a flam
//! or a ghost before a snare.
//!
//! When active, h/l move the left (start) marker and shift+h/l (or H/L)
//! move the right (end) marker, by one grid step. Digits typed first are a
//! count: `8L` moves the end eight steps, `3p` stamps three copies.
//!
//! Bars and beats are the song's, from its tempo map: in 7/8 a bar step is
//! seven eighths and a beat step is an eighth, and every grid counts from
//! the bar line (see [`crate::timeline::grid_after`]).

use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

use crate::timeline::{grid_after, grid_before};

/// The smallest region the editor will make: one thirty-second.
pub const MIN_LOOP_TICKS: i64 = Transport::PPQ / 8;

/// The largest count a typed number can be. A count is a few steps or a few
/// copies; a run of digits past this is a slip, not an intention.
pub const MAX_COUNT: u32 = 999;

/// The grid the markers move on — and the one clips on the lanes snap to
/// (see [`super::lane_grid`]), which may also be a half note or a triplet:
/// the brace's `g` walks the five straight ones of [`LoopStep::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStep {
    Bar,
    Beat,
    Eighth,
    Sixteenth,
    ThirtySecond,
    Half,
    QuarterT,
    EighthT,
    SixteenthT,
}

impl LoopStep {
    pub const ALL: [LoopStep; 5] = [
        LoopStep::Bar,
        LoopStep::Beat,
        LoopStep::Eighth,
        LoopStep::Sixteenth,
        LoopStep::ThirtySecond,
    ];

    /// The grid's step at `tick`: `None` for bar lines, the signature's
    /// own beat for a beat, a fixed note value for the rest.
    #[must_use]
    pub fn step_at(self, map: &TempoMap, tick: i64) -> Option<i64> {
        match self {
            Self::Bar => None,
            Self::Beat => Some(map.signature_at(tick).beat_ticks()),
            Self::Eighth => Some(Transport::PPQ / 2),
            Self::Sixteenth => Some(Transport::PPQ / 4),
            Self::ThirtySecond => Some(Transport::PPQ / 8),
            Self::Half => Some(Transport::PPQ * 2),
            // Three in the time of two, exact at 960 a quarter.
            Self::QuarterT => Some(Transport::PPQ * 2 / 3),
            Self::EighthT => Some(Transport::PPQ / 3),
            Self::SixteenthT => Some(Transport::PPQ / 6),
        }
    }

    /// The grid point after `tick`.
    #[must_use]
    pub fn after(self, map: &TempoMap, tick: i64) -> i64 {
        grid_after(map, tick, self.step_at(map, tick))
    }

    /// The grid point before `tick`.
    #[must_use]
    pub fn before(self, map: &TempoMap, tick: i64) -> i64 {
        grid_before(map, tick, self.step_at(map, tick - 1))
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Beat => "beat",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
            Self::Half => "1/2",
            Self::QuarterT => "1/4T",
            Self::EighthT => "1/8T",
            Self::SixteenthT => "1/16T",
        }
    }

    /// The brace's `g`: round the straight grids of [`Self::ALL`]. A lanes'
    /// grid the brace never has goes back to the bar.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Bar => Self::Beat,
            Self::Beat => Self::Eighth,
            Self::Eighth => Self::Sixteenth,
            Self::Sixteenth => Self::ThirtySecond,
            Self::ThirtySecond | Self::Half | Self::QuarterT | Self::EighthT | Self::SixteenthT => Self::Bar,
        }
    }
}

#[derive(Debug)]
pub struct LoopEditor {
    /// Whether the loop editor is focused (controls locked to markers).
    pub active: bool,
    /// Whether the loop is enabled (playhead loops within the region).
    pub enabled: bool,
    /// Region start in ticks.
    pub start: i64,
    /// Region end in ticks, exclusive.
    pub end: i64,
    /// The grid the markers move on.
    pub step: LoopStep,
    /// Digits typed since the last action: how many times the next one
    /// happens. `None` is once.
    pub count: Option<u32>,
}

impl Default for LoopEditor {
    fn default() -> Self { Self::new() }
}

impl LoopEditor {
    pub fn new() -> Self {
        Self {
            active: false,
            enabled: false,
            start: 0,
            // Four bars of the 4/4 a new song starts in; a song's own
            // brace comes from its session.
            end: 4 * 4 * Transport::PPQ,
            step: LoopStep::Bar,
            count: None,
        }
    }

    /// Focus the editor (lock controls to loop markers).
    pub fn focus(&mut self) {
        self.active = true;
    }

    /// Unfocus the editor (release controls).
    pub fn unfocus(&mut self) {
        self.active = false;
        self.count = None;
    }

    /// A digit typed in the editor: part of the count for the next action.
    /// A leading zero is not a count (there is no "do it zero times").
    pub fn push_digit(&mut self, digit: u32) {
        let so_far = self.count.unwrap_or(0);
        if so_far == 0 && digit == 0 {
            return;
        }
        self.count = Some((so_far * 10 + digit).min(MAX_COUNT));
    }

    /// The count for the action being taken, spent: the next one starts
    /// from once again.
    pub fn take_count(&mut self) -> u32 {
        self.count.take().unwrap_or(1).max(1)
    }

    /// Toggle the loop on/off. Called when user presses Enter on the loop.
    pub fn toggle_enabled(&mut self) {
        self.enabled = !self.enabled;
    }

    /// Cycle the marker grid. The markers stay where they are — a brace
    /// set on a fine grid is not yanked to bar lines by looking at the
    /// knob — but every move after this lands on the new grid.
    pub fn cycle_step(&mut self) {
        self.step = self.step.next();
    }

    // A marker on the grid moves a whole step; one off it snaps to the grid
    // in the direction of travel — both are "the next grid point that way".

    /// Move the left (start) marker left by one grid step.
    pub fn move_start_left(&mut self, map: &TempoMap) {
        self.start = self.step.before(map, self.start).max(0);
    }

    /// Move the left (start) marker right; it never closes the region
    /// below one thirty-second.
    pub fn move_start_right(&mut self, map: &TempoMap) {
        let target = self.step.after(map, self.start);
        if target <= self.end - MIN_LOOP_TICKS {
            self.start = target;
        } else if self.end - MIN_LOOP_TICKS > self.start {
            self.start = self.end - MIN_LOOP_TICKS;
        }
    }

    /// Move the right (end) marker left; same floor.
    pub fn move_end_left(&mut self, map: &TempoMap) {
        let target = self.step.before(map, self.end);
        if target >= self.start + MIN_LOOP_TICKS {
            self.end = target;
        } else if self.start + MIN_LOOP_TICKS < self.end {
            self.end = self.start + MIN_LOOP_TICKS;
        }
    }

    /// Move the right (end) marker right by one grid step.
    pub fn move_end_right(&mut self, map: &TempoMap) {
        self.end = self.step.after(map, self.end);
    }

    /// Start tick for the transport.
    #[must_use]
    pub fn start_ticks(&self) -> i64 {
        self.start
    }

    /// End tick for the transport (exclusive).
    #[must_use]
    pub fn end_ticks(&self) -> i64 {
        self.end
    }

    /// The region's length in ticks.
    #[must_use]
    pub fn len_ticks(&self) -> i64 {
        self.end - self.start
    }

    /// Set the region directly (session load, undo).
    pub fn set_region(&mut self, start: i64, end: i64) {
        self.start = start.max(0);
        self.end = end.max(self.start + MIN_LOOP_TICKS);
    }

    /// How long the region is, in the biggest unit that says it exactly:
    /// "4 bars", "3 beats", "1/16". What a lifted section will be.
    #[must_use]
    pub fn length_words(&self, map: &TempoMap) -> String {
        span_words(map, self.start, self.end)
    }

    /// Display string: "1-4" for whole bars (inclusive, as before), a
    /// position range like "1.2-1.3" otherwise.
    #[must_use]
    pub fn display(&self, map: &TempoMap) -> String {
        if map.is_bar_line(self.start) && map.is_bar_line(self.end) {
            let first = map.bar_at(self.start) + 1;
            let last = map.bar_at(self.end); // inclusive last bar
            format!("{first}-{last}")
        } else {
            format!("{}-{}", position_words(map, self.start), position_words(map, self.end))
        }
    }
}

/// How long `start..end` is, in the biggest unit that says it exactly:
/// "4 bars", "3 beats", "1/16" — a loop brace's length, or a clip loop's.
/// Bars are counted in the song's map — whole bars when both ends sit on
/// bar lines, whatever their lengths.
#[must_use]
pub fn span_words(map: &TempoMap, start: i64, end: i64) -> String {
    let len = end - start;
    let bars = if map.is_bar_line(start) && map.is_bar_line(end) {
        map.bar_at(end) - map.bar_at(start)
    } else {
        // Off the bar lines, still bars when it is a whole number of
        // them in one signature: a bar's worth slid half a beat along.
        let sig = map.signature_at(start);
        let whole = len % sig.bar_ticks() == 0 && map.signature_at(end - 1) == sig;
        if whole { len / sig.bar_ticks() } else { 0 }
    };
    if bars > 0 {
        return format!("{bars} {}", if bars == 1 { "bar" } else { "bars" });
    }
    note_length_words(len, map.signature_at(start).beat_ticks())
}

/// A musical position: "3" on a bar line, "3.2" on a beat, "3.2.4" on a
/// sixteenth, "3.2.4+" on the thirty-second after it. Bars, beats and
/// sixteenths all read 1-based, the way a musician counts them; beats are
/// the signature's own (eighths in 7/8).
#[must_use]
pub fn position_words(map: &TempoMap, tick: i64) -> String {
    let at = map.position(tick);
    let bar = at.bar + 1;
    let beat = at.beat + 1;
    let sixteenth = at.tick_in_beat / (Transport::PPQ / 4) + 1;
    let half = if at.tick_in_beat % (Transport::PPQ / 4) == 0 { "" } else { "+" };
    if at.beat == 0 && at.tick_in_beat == 0 {
        format!("{bar}")
    } else if at.tick_in_beat == 0 {
        format!("{bar}.{beat}")
    } else {
        format!("{bar}.{beat}.{sixteenth}{half}")
    }
}

/// A length shorter than bars, in the biggest unit that says it exactly:
/// "3 beats", "1 eighth", "5 sixteenths" — a beat being the signature's own
/// (`beat` ticks: a quarter in 4/4, an eighth in 7/8), the same beat
/// [`position_words`] counts in, and the note values only where they are
/// shorter than it. Anything finer than a thirty-second is not a length the
/// editor makes, and reads in thirty-seconds rounded up.
fn note_length_words(ticks: i64, beat: i64) -> String {
    let notes: [(i64, &str, &str); 3] = [
        (Transport::PPQ / 2, "eighth", "eighths"),
        (Transport::PPQ / 4, "sixteenth", "sixteenths"),
        (Transport::PPQ / 8, "thirty-second", "thirty-seconds"),
    ];
    let units = std::iter::once((beat, "beat", "beats")).chain(notes.into_iter().filter(|n| n.0 < beat));
    for (size, one, many) in units {
        if ticks > 0 && ticks % size == 0 {
            let n = ticks / size;
            return format!("{n} {}", if n == 1 { one } else { many });
        }
    }
    let n = (ticks.max(1) + Transport::PPQ / 8 - 1) / (Transport::PPQ / 8);
    format!("{n} {}", if n == 1 { "thirty-second" } else { "thirty-seconds" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::TICKS_PER_BAR;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};

    fn plain() -> TempoMap {
        TempoMap::default()
    }

    #[test]
    fn default_is_4_bars() {
        let le = LoopEditor::new();
        assert_eq!(le.start, 0);
        assert_eq!(le.end, 4 * TICKS_PER_BAR);
        assert_eq!(le.length_words(&plain()), "4 bars");
        assert_eq!(le.display(&plain()), "1-4");
    }

    #[test]
    fn start_cant_go_below_zero() {
        let mut le = LoopEditor::new();
        le.move_start_left(&plain());
        le.move_start_left(&plain());
        assert_eq!(le.start, 0);
    }

    /// The brace shrinks below a bar on the finer grids, down to a
    /// thirty-second and no further.
    #[test]
    fn the_brace_shrinks_to_a_thirty_second_and_stops() {
        let map = plain();
        let mut le = LoopEditor::new();
        le.step = LoopStep::ThirtySecond;
        // Close the region from four bars to the floor.
        for _ in 0..1000 {
            le.move_end_left(&map);
        }
        assert_eq!(le.len_ticks(), MIN_LOOP_TICKS, "the floor did not hold");
        // And the start cannot climb over it either.
        for _ in 0..10 {
            le.move_start_right(&map);
        }
        assert_eq!(le.len_ticks(), MIN_LOOP_TICKS);
        assert!(le.end > le.start, "the region inverted");
    }

    /// Off-grid markers snap in the direction of travel rather than
    /// jumping a whole step past where the player is aiming.
    #[test]
    fn off_grid_markers_snap_toward_the_move() {
        let map = plain();
        let mut le = LoopEditor::new();
        le.set_region(100, TICKS_PER_BAR * 2 + 100);
        le.step = LoopStep::Beat;
        le.move_start_left(&map);
        assert_eq!(le.start, 0, "left move should land on the beat below");
        le.set_region(100, TICKS_PER_BAR * 2 + 100);
        le.move_start_right(&map);
        assert_eq!(le.start, Transport::PPQ, "right move should land on the beat above");
    }

    /// The display reads bars for whole bars and positions for the rest.
    #[test]
    fn the_display_speaks_both_dialects() {
        let map = plain();
        let mut le = LoopEditor::new();
        assert_eq!(le.display(&map), "1-4");
        le.set_region(Transport::PPQ, Transport::PPQ * 2);
        assert_eq!(le.display(&map), "1.2-1.3");
        le.set_region(Transport::PPQ / 4, Transport::PPQ / 2);
        assert_eq!(le.display(&map), "1.1.2-1.1.3");
        le.set_region(0, Transport::PPQ / 4);
        assert_eq!(le.display(&map), "1-1.1.2");
        le.set_region(0, MIN_LOOP_TICKS);
        assert_eq!(le.display(&map), "1-1.1.1+");
    }

    #[test]
    fn a_length_reads_in_the_biggest_unit_that_fits() {
        let map = plain();
        let words = |start: i64, len: i64| {
            let mut le = LoopEditor::new();
            le.set_region(start, start + len);
            le.length_words(&map)
        };
        assert_eq!(words(0, 4 * TICKS_PER_BAR), "4 bars");
        assert_eq!(words(0, TICKS_PER_BAR), "1 bar");
        assert_eq!(words(480, TICKS_PER_BAR), "1 bar", "a bar slid off the bar line is still a bar");
        assert_eq!(words(0, 6 * Transport::PPQ), "6 beats");
        assert_eq!(words(0, Transport::PPQ / 2), "1 eighth");
        assert_eq!(words(0, 3 * Transport::PPQ / 4), "3 sixteenths");
        assert_eq!(words(0, MIN_LOOP_TICKS), "1 thirty-second");
    }

    /// In 3/4 then 7/8 the bar grid walks the song's bars, beats are the
    /// signature's own, and the brace reads in the song's bar numbers.
    #[test]
    fn the_grid_and_the_words_follow_the_signatures() {
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
            vec![
                MeterPoint { tick: 0, sig: Signature::new(3, 4).unwrap() },
                MeterPoint { tick: 2 * 2880, sig: Signature::new(7, 8).unwrap() },
            ],
        );
        let mut le = LoopEditor::new();
        le.set_region(0, 2880);
        le.move_end_right(&map);
        le.move_end_right(&map);
        assert_eq!(le.end, 5760 + 3360, "two bars of 3/4 then one of 7/8");
        assert_eq!(le.display(&map), "1-3");
        assert_eq!(le.length_words(&map), "3 bars");
        le.step = LoopStep::Beat;
        le.move_end_left(&map);
        assert_eq!(le.end, 5760 + 6 * 480, "a beat in 7/8 is an eighth");
        assert_eq!(le.display(&map), "1-3.7");
        // A length counts the same beats a position does.
        le.set_region(5760, 5760 + 3 * 480);
        assert_eq!(le.length_words(&map), "3 beats");
        assert_eq!(le.display(&map), "3-3.4");
    }

    /// Typed digits make a count for the next action, and the action spends
    /// it: a count must never leak into the key after.
    #[test]
    fn a_count_is_typed_then_spent() {
        let mut le = LoopEditor::new();
        assert_eq!(le.take_count(), 1);
        le.push_digit(0);
        assert_eq!(le.count, None, "a leading zero is not a count");
        le.push_digit(1);
        le.push_digit(2);
        assert_eq!(le.take_count(), 12);
        assert_eq!(le.take_count(), 1);
        for _ in 0..6 {
            le.push_digit(9);
        }
        assert_eq!(le.take_count(), MAX_COUNT);
        le.push_digit(3);
        le.unfocus();
        assert_eq!(le.count, None, "leaving the editor forgets a half-typed count");
    }

    /// Cycling the grid never moves the markers.
    #[test]
    fn changing_the_grid_leaves_the_brace_alone() {
        let mut le = LoopEditor::new();
        le.step = LoopStep::Sixteenth;
        le.move_end_left(&plain()); // end now off the bar grid
        let (s, e) = (le.start, le.end);
        le.cycle_step();
        le.cycle_step();
        assert_eq!((le.start, le.end), (s, e));
    }
}
