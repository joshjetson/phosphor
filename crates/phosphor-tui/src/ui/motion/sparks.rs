//! The roll's sparks and glowing notes, and the lanes' lit clips and
//! flashes: what the playhead is striking, drawn where it strikes.
//!
//! Sparks fly only over empty grid — the rows' own grounds and their
//! gridlines — so they never cover a note, the cursor, a selection or the
//! playhead. Each is a short streak of braille dots along its flight: at
//! most a dozen dots for each of the [`POOL`]'s sparks a frame, one lookup
//! each.
//!
//! [`POOL`]: phosphor_app::motion::sparks::POOL

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::Color;

use phosphor_app::motion::{strike, Motion};
use phosphor_app::state::{Clip, NavState};
use phosphor_core::transport::TransportSnapshot;

use crate::theme;

/// Where the roll put things this frame, for the sparks drawn over it.
pub(in crate::ui) struct RollMap {
    /// The note grid: its first column and first row.
    pub grid: Rect,
    /// Each pitch's row in the grid, or `u16::MAX` off the screen.
    pub row_of: [u16; 128],
    /// The clip's content length, and the stretch of it on screen as
    /// fractions: where it starts and how much shows.
    pub clip_len: i64,
    pub scroll_frac: f64,
    pub visible_frac: f64,
}

impl RollMap {
    /// The column, in cells from the grid's left, where content tick
    /// `tick` falls — the left edge of a note starting there.
    fn column(&self, tick: i64) -> f64 {
        ((tick as f64 / self.clip_len.max(1) as f64) - self.scroll_frac) / self.visible_frac * f64::from(self.grid.width)
    }
}

/// The open clip's content position under the playhead, when its notes
/// glow there: while the song plays, with motion on.
pub(in crate::ui) fn glow_at(nav: &NavState, snap: &TransportSnapshot, clip: Option<&Clip>) -> Option<i64> {
    if !super::on(nav) || !snap.playing {
        return None;
    }
    clip?.content_position(snap.position_ticks)
}

/// The colour a sounding note is drawn in.
pub(in crate::ui) fn glow_colour() -> Color {
    // The live lanes' own sounding colour: the accent, as bright as a mark
    // reads on the theme's ground — one glow for everything that sounds.
    theme::lane_glow()
}

/// A spark as a window draws it: where it really is, in cells, not on the
/// nearest dot, and where it was a moment ago and before — its trail, the
/// head first — and its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::ui) struct Flying {
    pub trail: [(f32, f32); TRAIL],
    pub colour: Color,
}

/// The points a window's spark trail is drawn through, the head first.
pub(in crate::ui) const TRAIL: usize = 6;
/// How far apart in time they are: the trail a spark leaves is six of these
/// long, long while it flies fast and gathering in as it slows.
const TRAIL_STEP_MS: u64 = 18;

/// The roll's sparks, over what the roll drew.
/// `drawn`, in a window, gathers each spark that lit a dot — where it
/// really is and its colour — for the roll's picture to draw it over
/// itself as a soft light with a trail.
pub(in crate::ui) fn draw_roll(buf: &mut Buffer, map: &RollMap, nav: &NavState, mut drawn: Option<&mut Vec<Flying>>) {
    if !super::on(nav) {
        return;
    }
    let now = nav.motion.now_ms;
    let accent = glow_colour();
    let bg = theme::bg_val();
    let grounds = [theme::piano_white_bg(), theme::piano_black_bg(), theme::chord_tone_bg(), theme::scale_tone_bg()];
    let room = |cell: &Cell| matches!(cell.symbol(), " " | "\u{00B7}" | "\u{2506}" | "\u{2502}") && grounds.contains(&cell.bg);
    for spark in nav.motion.sparks.live(now) {
        let row = map.row_of[usize::from(spark.pitch & 0x7F)];
        if row == u16::MAX {
            continue;
        }
        let fg = theme::blend(bg, accent, spark.brightness(now).max(25));
        // A streak from where it was a moment ago to where it is: long
        // while it is fast, a dot as it slows — so it reads as flying.
        // Where it is at `t`, in cells from the grid's top left.
        let place = |t: u64| {
            let (dx, dy) = spark.offset(t).unwrap_or((0.0, 0.0));
            (map.column(spark.tick) + f64::from(dx), f64::from(row) + 0.5 + f64::from(dy))
        };
        let dots = |(x, y): (f64, f64)| ((x * 2.0).floor() as i32, (y * 4.0).floor() as i32);
        let (head, tail) = (place(now), place(now.saturating_sub(STREAK_MS).max(spark.born_ms)));
        // Whether the head found room: the streak's last dot. A window draws
        // a spark only while its head is over empty grid, as the terminal's
        // dots are, so a light never sits on a note.
        let mut lit = false;
        streak(dots(tail), dots(head), |p| lit = super::dot(buf, map.grid, p, fg, room));
        if let Some(drawn) = drawn.as_deref_mut().filter(|_| lit) {
            let cells = |(x, y): (f64, f64)| (f32::from(map.grid.x) + x as f32, f32::from(map.grid.y) + y as f32);
            let trail = std::array::from_fn(|k| cells(place(now.saturating_sub(k as u64 * TRAIL_STEP_MS).max(spark.born_ms))));
            drawn.push(Flying { trail, colour: fg });
        }
    }
}

/// How far behind its head a spark's streak starts, in milliseconds.
const STREAK_MS: u64 = 60;

/// The longest streak, in dots: a bound on the work of one spark.
const MOST_STREAK: i32 = 12;

/// Every dot on the straight run from `from` to `to`, the last
/// [`MOST_STREAK`] of it — the end nearest the head.
fn streak(from: (i32, i32), to: (i32, i32), mut dot: impl FnMut((i32, i32))) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs()).max(1);
    for k in (steps - steps.min(MOST_STREAK))..=steps {
        dot((from.0 + dx * k / steps, from.1 + dy * k / steps));
    }
}

/// Whether `clip` on row `track` is under the playhead and lit: while the
/// song plays, with motion on, on a track the mix hears — the engine's own
/// rule, mute, group mute and solo, asked last and so only of the clips
/// under the playhead.
pub(in crate::ui) fn clip_lit(nav: &NavState, snap: &TransportSnapshot, track: usize, clip: &Clip) -> bool {
    super::on(nav)
        && snap.playing
        && clip.covers(snap.position_ticks)
        && phosphor_app::state::groups::heard(&nav.tracks, track)
}

/// How far behind the playhead a lit clip's glow trails on the lanes: a
/// beat, so the light travels with the music rather than filling clips.
pub(in crate::ui) const TRAIL_TICKS: i64 = phosphor_core::transport::Transport::PPQ;

/// How strongly column `c` glows in a trail running from column `from`
/// (faintest) to `to` (the playhead, brightest), 0 to 100 percent.
pub(in crate::ui) fn trail_strength(c: usize, from: usize, to: usize) -> u16 {
    if c > to || c < from {
        return 0;
    }
    ((c - from + 1) * 100 / (to - from + 1)) as u16
}

/// Whether a lit clip struck a note in the last moment — the lane's
/// flash, on full motion only. Worked out from the playhead itself, so
/// it needs no memory: the window behind it is 120 ms at the tempo.
pub(in crate::ui) fn lane_flash(nav: &NavState, snap: &TransportSnapshot, clip: &Clip) -> bool {
    if !nav.motion.level.lane_flashes() || clip.audio.is_some() {
        return false;
    }
    let at = snap.position_ticks;
    let mut struck = false;
    phosphor_app::state::note_order::with_order(nav, clip, |order| {
        strike::struck(clip, order, (at - Motion::flash_ticks(nav, at), at), |_, _| struck = true);
    });
    struck
}
