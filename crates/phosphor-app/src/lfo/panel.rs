//! The LFO panel's rows: what each one is called, how it reads, and how a
//! press of h or l turns it. The drawing and the keys are the front end's;
//! this is the part that does not know there is a screen.

use super::{Lfo, Shape, Target};
use crate::state::TrackState;
use phosphor_core::modulation::{MAX_HZ, MIN_HZ};

/// The LFO panel while it is up, and the settings `y` copied for `p`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LfoUi {
    pub open: Option<Open>,
    pub copied: Option<Lfo>,
}

/// Which LFO the panel is on, and where its cursor is. The LFO is named by
/// its track's engine id and its control, not by row: an undo can take a
/// track away or put another in its row, and the panel must then close
/// rather than show somebody else's LFO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Open {
    pub mixer_id: usize,
    pub slot: usize,
    pub target: Target,
    pub row: Row,
    /// Enter holds the row: j and k leave it alone, h and l turn it.
    pub held: bool,
}

impl Open {
    /// The panel on the LFO in place `slot` of the track in row `track`.
    #[must_use]
    pub fn on(tracks: &[TrackState], track: usize, slot: usize) -> Option<Self> {
        let at = tracks.get(track)?;
        Some(Self { mixer_id: at.mixer_id?, slot, target: at.lfos.get(slot)?.target, row: Row::Shape, held: false })
    }

    /// The row of the track whose LFO the panel is on, while that LFO is
    /// still there on the same control.
    #[must_use]
    pub fn track(&self, tracks: &[TrackState]) -> Option<usize> {
        let index = tracks.iter().position(|t| t.mixer_id == Some(self.mixer_id))?;
        (tracks[index].lfos.get(self.slot)?.target == self.target).then_some(index)
    }

    /// The row `steps` down, held at the ends.
    pub fn move_row(&mut self, steps: i32) {
        let at = Row::ALL.iter().position(|r| *r == self.row).unwrap_or(0) as i32;
        self.row = Row::ALL[(at + steps).clamp(0, Row::ALL.len() as i32 - 1) as usize];
    }
}

/// One row of the panel, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Shape,
    Sync,
    Rate,
    Depth,
    Phase,
}

impl Row {
    pub const ALL: [Self; 5] = [Self::Shape, Self::Sync, Self::Rate, Self::Depth, Self::Phase];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Shape => "shape",
            Self::Sync => "sync",
            Self::Rate => "rate",
            Self::Depth => "depth",
            Self::Phase => "phase",
        }
    }
}

/// The free rates h and l walk, in hertz: even steps to the ear, from a
/// slow drift to the top of the range.
const HZ_LADDER: [f32; 19] =
    [0.05, 0.1, 0.2, 0.25, 0.33, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0];

/// How many rungs of the hertz ladder a stride (H, L) jumps.
const HZ_STRIDE: i32 = 4;

/// Turn `row` of `lfo` by `steps` presses — a stride's worth each when
/// `stride` (H, L). Up is more: a faster rate, a deeper swing, a later
/// phase, the next shape. Sync flips whichever way it is turned; each mode
/// keeps its own rate.
pub fn turn(lfo: &mut Lfo, row: Row, steps: i32, stride: bool) {
    match row {
        Row::Shape => {
            let at = Shape::ALL.iter().position(|s| *s == lfo.shape).unwrap_or(0) as i32;
            let count = Shape::ALL.len() as i32;
            lfo.shape = Shape::ALL[(at + steps).rem_euclid(count) as usize];
        }
        Row::Sync => {
            if steps != 0 {
                lfo.sync = !lfo.sync;
            }
        }
        Row::Rate if lfo.sync => {
            for _ in 0..steps.unsigned_abs() {
                lfo.division = if stride { lfo.division.stride(steps > 0) } else { lfo.division.step(steps.signum()) };
            }
        }
        Row::Rate => {
            // From the rung nearest where it is, so a rate typed into a file
            // by hand still steps onto the ladder.
            let near = HZ_LADDER
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - lfo.hz).abs().total_cmp(&(b.1 - lfo.hz).abs()))
                .map_or(0, |(i, _)| i as i32);
            let by = if stride { HZ_STRIDE } else { 1 };
            let at = (near + steps * by).clamp(0, HZ_LADDER.len() as i32 - 1);
            lfo.hz = HZ_LADDER[at as usize].clamp(MIN_HZ, MAX_HZ);
        }
        Row::Depth => {
            let by = if stride { 10 } else { 1 };
            lfo.depth = (i32::from(lfo.depth) + steps * by).clamp(-100, 100) as i8;
        }
        Row::Phase => {
            let by = if stride { 90 } else { 15 };
            lfo.phase = (i32::from(lfo.phase) + steps * by).rem_euclid(360) as u16;
        }
    }
}

/// How `row` of `lfo` reads on the panel.
#[must_use]
pub fn reading(lfo: &Lfo, row: Row) -> String {
    match row {
        Row::Shape => lfo.shape.label().into(),
        Row::Sync => if lfo.sync { "on" } else { "off" }.into(),
        Row::Rate => rate(lfo),
        Row::Depth => depth(lfo),
        Row::Phase => format!("{}\u{00b0}", lfo.phase),
    }
}

/// The rate in its own mode's words: `1/4.` synced, `2.5 Hz` free.
#[must_use]
pub fn rate(lfo: &Lfo) -> String {
    if lfo.sync {
        lfo.division.label().into()
    } else if lfo.hz < 1.0 {
        format!("{:.2} Hz", lfo.hz)
    } else {
        format!("{} Hz", trim(lfo.hz))
    }
}

/// The depth with its sign: `±25%`, `−40%` for a shape turned over.
#[must_use]
pub fn depth(lfo: &Lfo) -> String {
    match lfo.depth {
        d if d < 0 => format!("\u{2212}{}%", d.unsigned_abs()),
        d => format!("\u{00b1}{d}%"),
    }
}

/// An LFO in a line: `sine 1/1 ±25%`.
#[must_use]
pub fn summary(lfo: &Lfo) -> String {
    format!("{} {} {}", lfo.shape.label(), rate(lfo), depth(lfo))
}

/// A number without the zeros it does not need: `1.5`, `2`.
fn trim(value: f32) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

