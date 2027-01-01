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

/// The roll's sparks, over what the roll drew.
/// `drawn`, in a window, gathers each dot the sparks lit — its middle in
/// cells and its colour — for the roll's picture to draw them over itself.
pub(in crate::ui) fn draw_roll(buf: &mut Buffer, map: &RollMap, nav: &NavState, mut drawn: Option<&mut Vec<(f32, f32, Color)>>) {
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
        let at = |t: u64| {
            let (dx, dy) = spark.offset(t).unwrap_or((0.0, 0.0));
            let x = map.column(spark.tick) + f64::from(dx);
            let y = f64::from(row) + 0.5 + f64::from(dy);
            ((x * 2.0).floor() as i32, (y * 4.0).floor() as i32)
        };
        let (head, tail) = (at(now), at(now.saturating_sub(STREAK_MS).max(spark.born_ms)));
        streak(tail, head, |p| {
            if super::dot(buf, map.grid, p, fg, room) {
                if let Some(drawn) = drawn.as_deref_mut() {
                    let (x, y) = (f32::from(map.grid.x) + (p.0 as f32 + 0.5) / 2.0, f32::from(map.grid.y) + (p.1 as f32 + 0.5) / 4.0);
                    drawn.push((x, y, fg));
                }
            }
        });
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
