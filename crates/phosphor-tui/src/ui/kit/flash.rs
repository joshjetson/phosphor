//! The value flash: whatever a change just moved on the screen lights in
//! the theme's flash colour and drains back over 150 ms, so the eye finds
//! what moved even when it was on the picture and not the number.
//!
//! # One place, every panel
//!
//! Nothing here knows about knobs, faders or panels. Every change a player
//! makes lands on the undo stack, and the stack's edit id moves with every
//! edit, undo and redo — so a frame whose id differs from the last frame's
//! is the first frame showing a change. That frame is compared with the one
//! before it, and the text that differs is what changed: the knob's value,
//! the fader's dB, the step that toggled, the band's frequency. No panel has
//! to say where its cursor is drawn, and a panel written next year flashes
//! without being told to.
//!
//! What is not a change of the player's is kept out three ways:
//!
//! * text that was already changing — the position counter while playing, a
//!   meter's number — differed between the two frames before the change too,
//!   and is passed over;
//! * pictures are not text: braille, block elements and box lines are left
//!   to move on their own (the curve moves with the value anyway);
//! * a change that rewrites more than a few rows — a track added, a song
//!   opened — is a new screen, not a value, and lights nothing. The bottom
//!   row, where the status message goes, never lights.
//!
//! # Cost
//!
//! Two copies of the frame are kept, refreshed every frame: a pass over the
//! cells, the same order of work as ratatui's own diff of the frame it
//! sends, and no allocation once the size is settled. The comparison runs
//! once per change, not per frame.

use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::style::Modifier;

use crate::theme::{self, blend, FLASH_PEAK_PCT};

/// How long a flash takes to drain.
pub(crate) const FLASH_FOR: Duration = Duration::from_millis(150);

/// More rows than this changed at once is a new screen, not a value.
const MOST_ROWS: usize = 3;

/// The run of cells lit on one row, both ends included.
#[derive(Debug, Clone, PartialEq)]
struct Lit {
    y: u16,
    from: u16,
    to: u16,
}

/// The flash's memory between frames.
#[derive(Default)]
pub(crate) struct ValueFlash {
    /// The undo stack's edit id the last frame showed.
    seen: Option<u64>,
    /// The last frame as drawn, before any flash was painted on it, and the
    /// frame before that.
    last: Buffer,
    before: Buffer,
    lit: Vec<Lit>,
    since: Option<Instant>,
}

impl ValueFlash {
    /// Called once a frame, after everything is drawn: notice a change,
    /// remember the frame, paint the flash if one is lit.
    pub(crate) fn apply(&mut self, buf: &mut Buffer, edit_id: u64, now: Instant) {
        if self.seen.is_some_and(|seen| seen != edit_id) {
            let found = self.changed(buf, now);
            if !found.is_empty() {
                self.lit = found;
                self.since = Some(now);
            }
        }
        self.seen = Some(edit_id);
        self.remember(buf);
        let heat = self.heat(now);
        if heat > 0 {
            self.paint(buf, heat);
        }
    }

    /// How lit the flash is now: [`FLASH_PEAK_PCT`] at the change, nothing
    /// [`FLASH_FOR`] later.
    pub(crate) fn heat(&self, now: Instant) -> u16 {
        let Some(since) = self.since else { return 0 };
        let gone = now.saturating_duration_since(since);
        if gone >= FLASH_FOR {
            return 0;
        }
        let left = 1.0 - gone.as_secs_f32() / FLASH_FOR.as_secs_f32();
        (f32::from(FLASH_PEAK_PCT) * left).round() as u16
    }

    /// Keep this frame, clean, as the last; the last becomes the one before.
    fn remember(&mut self, buf: &Buffer) {
        std::mem::swap(&mut self.last, &mut self.before);
        if self.last.area == buf.area {
            self.last.content.clone_from(&buf.content);
        } else {
            self.last = buf.clone();
        }
    }

    /// The runs of text this frame changed, or none when it is not a value
    /// that changed.
    fn changed(&self, buf: &Buffer, now: Instant) -> Vec<Lit> {
        let area = buf.area;
        if self.last.area != area || self.before.area != area {
            return Vec::new();
        }
        let lit_now = self.heat(now) > 0;
        let mut found: Vec<Lit> = Vec::new();
        // The bottom row is the status bar: a change's message, not a value.
        for y in area.top()..area.bottom().saturating_sub(1) {
            let mut row: Option<(u16, u16)> = None;
            for x in area.left()..area.right() {
                let (now_s, last_s) = (buf[(x, y)].symbol(), self.last[(x, y)].symbol());
                // Text that changed, and not a picture moving over text: a
                // curve leaving a gridline's dots uncovers text that never
                // changed.
                let picture = is_picture(now_s) || is_picture(last_s);
                if now_s == last_s || picture || !(is_text(now_s) || is_text(last_s)) {
                    continue;
                }
                // Already moving before the change — unless it is the value
                // being held down, whose key repeat keeps it moving.
                let steady = last_s == self.before[(x, y)].symbol();
                if !steady && !(lit_now && self.is_lit(x, y)) {
                    continue;
                }
                row = Some(row.map_or((x, x), |(a, _)| (a, x)));
            }
            if let Some((from, to)) = row {
                if found.len() == MOST_ROWS {
                    return Vec::new();
                }
                let (from, to) = word(buf, y, from, to);
                found.push(Lit { y, from, to });
            }
        }
        found
    }

    fn is_lit(&self, x: u16, y: u16) -> bool {
        self.lit.iter().any(|l| l.y == y && (l.from..=l.to).contains(&x))
    }

    /// Push the lit runs' background toward the flash colour, and their
    /// ink toward the flash's own, by `heat` percent of the way.
    fn paint(&self, buf: &mut Buffer, heat: u16) {
        let g = theme::glow();
        let ink_pct = heat * 100 / FLASH_PEAK_PCT.max(1);
        for l in &self.lit {
            for x in l.from..=l.to {
                if !buf.area.contains((x, l.y).into()) {
                    continue;
                }
                let c = &mut buf[(x, l.y)];
                // A cell in inverse video — a held control — already has
                // dark ink on a light ground; lightening its ink would wash
                // it out, so only its ground is tinted.
                let inverse = brightness(c.bg) > brightness(c.fg);
                c.set_bg(blend(c.bg, g.flash, heat));
                if !inverse {
                    c.set_fg(blend(c.fg, g.flash_ink, ink_pct));
                }
                c.modifier.insert(Modifier::BOLD);
            }
        }
    }
}

/// How light a colour is, roughly: enough to tell a light ground from a
/// dark one.
fn brightness(c: ratatui::style::Color) -> u16 {
    u16::from(theme::tc_r(c)) + u16::from(theme::tc_g(c)) + u16::from(theme::tc_b(c))
}

/// Whether a cell holds part of a picture: braille, block elements and box
/// lines are drawings.
fn is_picture(symbol: &str) -> bool {
    symbol.chars().next().is_some_and(|c| {
        ('\u{2800}'..='\u{28FF}').contains(&c) || ('\u{2580}'..='\u{259F}').contains(&c) || ('\u{2500}'..='\u{257F}').contains(&c)
    })
}

/// Whether a cell holds text: neither a picture nor a blank.
fn is_text(symbol: &str) -> bool {
    !is_picture(symbol) && symbol.chars().next().is_some_and(|c| !c.is_whitespace())
}

/// Widen a run to the whole words at its ends, and a cell either side: a
/// value that went from 1.8k to 1.9k changed one character, and the whole
/// of 1.9k is what moved.
fn word(buf: &Buffer, y: u16, mut from: u16, mut to: u16) -> (u16, u16) {
    let area = buf.area;
    while from > area.left() && is_text(buf[(from - 1, y)].symbol()) {
        from -= 1;
    }
    while to + 1 < area.right() && is_text(buf[(to + 1, y)].symbol()) {
        to += 1;
    }
    (from.saturating_sub(1).max(area.left()), (to + 1).min(area.right() - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Color;

    fn screen(lines: &[&str]) -> Buffer {
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, lines.len() as u16));
        for (y, line) in lines.iter().enumerate() {
            buf.set_string(0, y as u16, line, ratatui::style::Style::default().fg(Color::Rgb(50, 50, 50)).bg(Color::Rgb(10, 10, 10)));
        }
        buf
    }

    /// Draw frames through the flash, the edit id given per frame; answer
    /// the lit runs after the last.
    fn run(frames: &[(&[&str], u64)], at: Instant) -> ValueFlash {
        let mut flash = ValueFlash::default();
        for (lines, id) in frames {
            let mut buf = screen(lines);
            flash.apply(&mut buf, *id, at);
        }
        flash
    }

    const STATUS: &str = "status";

    /// A knob's value that changed lights, the whole word and a cell
    /// either side; the rest of the screen does not.
    #[test]
    fn a_changed_value_lights() {
        let t = Instant::now();
        let flash = run(&[(&["cut  1.8k", "res  62%", STATUS], 1), (&["cut  1.8k", "res  62%", STATUS], 1), (&["cut  1.9k", "res  62%", STATUS], 2)], t);
        assert_eq!(flash.lit, vec![Lit { y: 0, from: 4, to: 9 }]);
        assert_eq!(flash.heat(t), FLASH_PEAK_PCT);
    }

    /// No edit, no flash, however much the screen moves.
    #[test]
    fn nothing_lights_without_an_edit() {
        let t = Instant::now();
        let flash = run(&[(&["a 1", STATUS], 1), (&["a 2", STATUS], 1), (&["a 3", STATUS], 1)], t);
        assert!(flash.lit.is_empty());
        assert_eq!(flash.heat(t), 0);
    }

    /// The position counter rolling while playing is not the change.
    #[test]
    fn text_that_was_already_moving_does_not_light() {
        let t = Instant::now();
        let flash = run(&[(&["17.1  1.8k", STATUS], 1), (&["17.2  1.8k", STATUS], 1), (&["17.3  1.9k", STATUS], 2)], t);
        assert_eq!(flash.lit.len(), 1);
        assert_eq!(flash.lit[0].from, 5, "the counter lit: {:?}", flash.lit);
    }

    /// A curve moving off a dotted gridline uncovers dots that never
    /// changed: the value lights, the gridline does not.
    #[test]
    fn a_curve_leaving_a_gridline_does_not_light_it() {
        let t = Instant::now();
        let flash = run(
            &[(&["g 1.0", "\u{28C0}\u{28C0}\u{00B7}\u{00B7}", STATUS], 1), (&["g 1.0", "\u{28C0}\u{28C0}\u{00B7}\u{00B7}", STATUS], 1),
              (&["g 1.5", "\u{00B7}\u{00B7}\u{00B7}\u{00B7}", STATUS], 2)],
            t,
        );
        assert_eq!(flash.lit.len(), 1, "{:?}", flash.lit);
        assert_eq!(flash.lit[0].y, 0);
    }

    /// A new screen — more rows than a value — lights nothing, and the
    /// status bar never does.
    #[test]
    fn a_new_screen_and_the_status_bar_do_not_light() {
        let t = Instant::now();
        let flash = run(&[(&["a", "b", "c", "d", "x"], 1), (&["a", "b", "c", "d", "x"], 1), (&["A", "B", "C", "D", "x"], 2)], t);
        assert!(flash.lit.is_empty());
        let flash = run(&[(&["a", "saved"], 1), (&["a", "saved"], 1), (&["a", "fader -3 dB"], 2)], t);
        assert!(flash.lit.is_empty());
    }

    /// It drains: lit at the change, half at half time, gone at 150 ms.
    #[test]
    fn it_drains_in_150_ms() {
        let t = Instant::now();
        let flash = run(&[(&["v 1", STATUS], 1), (&["v 1", STATUS], 1), (&["v 2", STATUS], 2)], t);
        assert_eq!(flash.heat(t + FLASH_FOR / 2), FLASH_PEAK_PCT / 2);
        assert_eq!(flash.heat(t + FLASH_FOR), 0);
    }

    /// A held key's repeats keep the value lit rather than strobing it:
    /// each repeat finds the same place again, though it was moving.
    #[test]
    fn a_held_key_stays_lit() {
        let t = Instant::now();
        let mut flash = ValueFlash::default();
        for (i, text) in ["v 10", "v 10", "v 11", "v 12", "v 13"].iter().enumerate() {
            let mut buf = screen(&[text, STATUS]);
            flash.apply(&mut buf, i.saturating_sub(1) as u64, t + Duration::from_millis(30 * i as u64));
        }
        assert_eq!(flash.heat(t + Duration::from_millis(120)), FLASH_PEAK_PCT);
    }

    /// The paint pushes the lit cells and only those, and a resize between
    /// frames is no change at all.
    #[test]
    fn it_paints_the_lit_cells_and_survives_a_resize() {
        let t = Instant::now();
        let mut flash = ValueFlash::default();
        for (lines, id) in [(["q 1", STATUS], 1), (["q 1", STATUS], 1), (["q 2", STATUS], 2)] {
            let mut buf = screen(&lines);
            flash.apply(&mut buf, id, t);
            if id == 2 {
                assert_ne!(buf[(2, 0)].bg, Color::Rgb(10, 10, 10));
                assert_eq!(buf[(0, 0)].bg, Color::Rgb(10, 10, 10));
            }
        }
        let mut small = Buffer::empty(Rect::new(0, 0, 3, 2));
        flash.apply(&mut small, 3, t);
    }

    /// A held control drawn in inverse keeps its dark ink while it flashes,
    /// so the value stays readable on its light ground.
    #[test]
    fn an_inverse_cell_keeps_its_ink() {
        let t = Instant::now();
        let mut flash = ValueFlash::default();
        let (ink, ground) = (Color::Rgb(20, 20, 30), Color::Rgb(250, 236, 200));
        for (text, id) in [("q 1", 1), ("q 1", 1), ("q 2", 2)] {
            let mut buf = screen(&[text, STATUS]);
            buf[(2, 0)].set_fg(ink).set_bg(ground);
            flash.apply(&mut buf, id, t);
            if id == 2 {
                assert_eq!(buf[(2, 0)].fg, ink);
                assert_ne!(buf[(2, 0)].bg, ground);
            }
        }
    }
}
