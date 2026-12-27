//! The roll's sparks and glowing notes, and the lanes' lit clips and
//! flashes: what the playhead is striking, drawn where it strikes.
//!
//! Sparks fly only over empty grid — the rows' own grounds and their
//! gridlines — so they never cover a note, the cursor, a selection or the
//! playhead. Each is a braille dot and a two-dot streak behind it: at most
//! three times [`POOL`] dots a frame, one lookup each.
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
    theme::glow().accent
}

/// The roll's sparks, over what the roll drew.
pub(in crate::ui) fn draw_roll(buf: &mut Buffer, map: &RollMap, nav: &NavState) {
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
        // The spark and a short streak behind it — where it was a moment
        // ago — so it reads as flying rather than as a stray dot.
        for behind in TRAIL_MS {
            let Some((dx, dy)) = now.checked_sub(behind).and_then(|t| spark.offset(t)) else { continue };
            let x = map.column(spark.tick) + f64::from(dx);
            let y = f64::from(row) + 0.5 + f64::from(dy);
            super::dot(buf, map.grid, ((x * 2.0).floor() as i32, (y * 4.0).floor() as i32), fg, room);
        }
    }
}

/// How far behind a spark its streak's dots are, in milliseconds.
const TRAIL_MS: [u64; 3] = [0, 20, 40];

/// Whether `clip` on row `track` is under the playhead and lit: while the
/// song plays, with motion on, on a track the mix hears — the engine's own
/// rule, mute, group mute and solo, asked last and so only of the clips
/// under the playhead.
pub(in crate::ui) fn clip_lit(nav: &NavState, snap: &TransportSnapshot, track: usize, clip: &Clip) -> bool {
    super::on(nav)
        && snap.playing
        && (clip.start_tick..clip.start_tick + clip.length_ticks).contains(&snap.position_ticks)
        && phosphor_app::state::groups::heard(&nav.tracks, track)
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
    strike::struck(clip, (at - Motion::flash_ticks(nav, at), at), |_, _| struck = true);
    struck
}
