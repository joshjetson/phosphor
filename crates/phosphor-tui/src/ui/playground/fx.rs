//! The playground's fx panel: the active circle's own effects, between the
//! circles and the decks.
//!
//! ```text
//!  fx  break · deck A   eq › delay › reverb off            tab edits
//! ```
//!
//! With the keys (Tab) it opens into the rack a track's clip view shows
//! and, beside it, the open effect's panel or face — drawn by the very
//! functions a track's are (`ui::fx`), so a loop's knobs click, drag and
//! turn as a track's do. On a short screen it takes the circles' room; on
//! a tall one it leaves them a share.
//!
//! The circles carry two marks of it: `fx` on a circle with effects (dim
//! when every one is bypassed), and the pointers either side of the active
//! circle — the one the panel is about.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use phosphor_app::playground::decks::Look;
use phosphor_core::mixer::playground::Views;

use super::super::hit::{HitMap, Spot, Target};
use super::super::kit::{put_char, put_str};
use super::MIXER_ROWS;
use crate::state::{ClipViewFocus, NavState};
use crate::theme;

/// The room the panel's strip needs before it is drawn: the circles keep
/// a few rows of their own.
const STRIP_FROM_ROWS: u16 = 9;
/// The room from which the open panel leaves the circles a share.
const SHARE_FROM_ROWS: u16 = 28;
/// The rack's column, as wide as a track's `[trk fx]` column reads well.
const RACK_COLS: (u16, u16) = (22, 26);

/// The panel's rows in the playground's room of `height` rows.
fn rows(nav: &NavState, height: u16) -> u16 {
    let between = height.saturating_sub(1 + MIXER_ROWS);
    if nav.loop_fx().is_some() {
        if height >= SHARE_FROM_ROWS { between * 3 / 5 } else { between }
    } else if height >= STRIP_FROM_ROWS {
        1
    } else {
        0
    }
}

/// The playground's room split: what the circles, the header and the
/// mixer strip are laid out in — `area` short by the panel — and the
/// panel's own rows, just over the mixer strip.
pub(crate) fn split(nav: &NavState, area: Rect) -> (Rect, Rect) {
    let n = rows(nav, area.height);
    let body = Rect { height: area.height - n, ..area };
    let panel = Rect { y: area.bottom().saturating_sub(MIXER_ROWS + n), height: n, ..area };
    (body, panel)
}

/// The panel in `area`: the strip, or with the keys the rack and the open
/// effect.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, views: &Views, hits: &mut HitMap) {
    if area.height == 0 || area.width < 8 {
        return;
    }
    let bg = Style::default().bg(theme::bg_val());
    for y in area.y..area.bottom() {
        put_str(frame.buffer_mut(), area.x, y, &" ".repeat(usize::from(area.width)), bg);
    }
    if nav.loop_fx().is_some() {
        open(frame, area, nav, views, hits);
    } else {
        strip(frame.buffer_mut(), area, nav, views, hits);
    }
}

/// What the circle is doing, in a word: whether the knobs are live.
fn doing(look: Look) -> String {
    match look {
        Look { playing: Some((deck, _)), .. } => format!("deck {}", deck.letter()),
        Look { waiting: Some(deck), .. } => format!("next {}", deck.letter()),
        Look { cued: true, .. } => "cue".into(),
        _ => "idle".into(),
    }
}

/// The one line: whose effects, what it is doing, the chain in short, and
/// how to reach it.
fn strip(buf: &mut Buffer, area: Rect, nav: &NavState, views: &Views, hits: &mut HitMap) {
    let pg = &nav.playground;
    let y = area.y;
    let mut x = put_str(buf, area.x + 1, y, "fx ", theme::muted().add_modifier(Modifier::BOLD));
    let Some(index) = nav.playground_screen.active(pg.slots.len()) else {
        put_str(buf, x, y, "pick a circle for its effects", theme::dim());
        return;
    };
    hits.add(Rect { height: 1, ..area }, Target::Playground(Spot::Fx));
    let slot = &pg.slots[index];
    let tail = " tab edits ";
    let right = area.right().saturating_sub(tail.chars().count() as u16);
    let name = phosphor_app::state::elide_right(&slot.name, 16);
    x = put_str(buf, x, y, &name, theme::bright());
    x = put_str(buf, x, y, &format!(" \u{b7} {} ", doing(pg.look(slot.id, views))), theme::muted());
    if slot.fx.is_empty() {
        put_str(buf, x + 1, y, "no effects", theme::dim());
    }
    for (n, fx) in slot.fx.iter().enumerate() {
        let label = if fx.is_active() { fx.fx_type.short().into_owned() } else { format!("{} off", fx.fx_type.short()) };
        let sep = if n == 0 { " " } else { " \u{203a} " };
        if x + (sep.chars().count() + label.chars().count()) as u16 >= right {
            put_str(buf, x, y, " \u{2026}", theme::dim());
            break;
        }
        x = put_str(buf, x, y, sep, theme::dim());
        let start = x;
        x = put_str(buf, x, y, &label, if fx.is_active() { theme::normal() } else { theme::dim() });
        hits.add(Rect::new(start, y, x - start, 1), Target::Playground(Spot::FxSlot(n)));
    }
    if right > x {
        put_str(buf, right, y, tail, theme::key_hint());
    }
}

/// With the keys: a header, the rack, and the effect open beside it.
fn open(frame: &mut Frame, area: Rect, nav: &NavState, views: &Views, hits: &mut HitMap) {
    let Some(slot) = nav.loop_fx() else { return };
    let buf = frame.buffer_mut();
    let x = put_str(buf, area.x + 1, area.y, "fx ", theme::amber_bright().add_modifier(Modifier::BOLD));
    let x = put_str(buf, x, area.y, &phosphor_app::state::elide_right(&slot.name, 20), theme::bright());
    put_str(buf, x, area.y, &format!(" \u{b7} {}", doing(nav.playground.look(slot.id, views))), theme::muted());
    let back = " tab circles ";
    put_str(buf, area.right().saturating_sub(back.chars().count() as u16), area.y, back, theme::key_hint());
    let rest = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
    let rack_w = (rest.width / 3).clamp(RACK_COLS.0, RACK_COLS.1).min(rest.width);
    let rack = Rect { width: rack_w, ..rest };
    let device = Rect { x: rack.right() + 1, width: rest.width.saturating_sub(rack_w + 1), ..rest };
    let on_rack = nav.clip_view.focus == ClipViewFocus::FxPanel;
    crate::ui::fx::render_fx_chain(frame, rack, nav, on_rack, hits);
    if device.width == 0 {
        return;
    }
    if nav.clip_view.fx.slot.is_some() {
        crate::ui::fx::render_fx_panel(frame, device, nav, hits);
    } else {
        let words = if slot.fx.is_empty() { "a adds an effect" } else { "enter opens the effect" };
        put_str(frame.buffer_mut(), device.x + 1, device.y, words, theme::dim());
    }
}

/// A circle's marks, its ring at `ring`: `fx` at its top right when it has
/// effects — dim when every one is bypassed — and, on the active circle,
/// a pointer either side of it.
pub(super) fn circle_marks(buf: &mut Buffer, ring: Rect, index: usize, nav: &NavState) {
    let pg = &nav.playground;
    let Some(slot) = pg.slots.get(index) else { return };
    let area = buf.area;
    if !slot.fx.is_empty() && ring.width >= 4 {
        let lit = slot.fx.iter().any(|f| f.is_active());
        let style = if lit { Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD) } else { theme::dim() };
        let at = (ring.right() - 2, ring.y);
        if at.0 + 1 < area.right() && at.1 < area.bottom() {
            put_str(buf, at.0, at.1, "fx", style);
        }
    }
    if nav.playground_screen.active(pg.slots.len()) == Some(index) {
        // A row under the middle: the middle row's cells beside the ring
        // are the wires' — the port a wire leaves by, the arrowhead one
        // comes in on — and a pointer there would read as a link.
        let mid = ring.y + (ring.height / 2 + 1).min(ring.height.saturating_sub(1));
        let style = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
        if ring.x > area.x && mid < area.bottom() {
            put_char(buf, ring.x - 1, mid, '\u{25B8}', style);
        }
        if ring.right() < area.right() && mid < area.bottom() {
            put_char(buf, ring.right(), mid, '\u{25C2}', style);
        }
    }
}

/// The hint bar's words about a place on the panel.
pub(super) fn tip(spot: Spot, nav: &NavState) -> Option<String> {
    let d = "\u{b7}";
    let active = nav.playground_screen.active(nav.playground.slots.len());
    let name = active.and_then(|i| nav.playground.slots.get(i)).map_or_else(String::new, |s| s.name.clone());
    match spot {
        Spot::Fx => Some(format!("{name}'s effects {d} click edits them {d} key tab")),
        Spot::FxSlot(n) => {
            let fx = active.and_then(|i| nav.playground.slots.get(i)?.fx.get(n))?;
            Some(format!("{} {d} click opens it {d} key tab, then enter", fx.fx_type.label()))
        }
        _ => None,
    }
}
