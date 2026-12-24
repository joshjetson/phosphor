//! The set on the playground's screen: each chained circle's place in its
//! chain, the line that says what a held edit is doing, the strip of a
//! recording's start for setting its downbeat, and the set's news — a
//! recording running, a link being rehearsed — at the top right.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::playground::decks::{clock_words, Deck};
use phosphor_app::playground::screen::Holding;
use phosphor_core::mixer::playground::Views;

use super::super::hit::{HitMap, Spot, Target};
use super::super::kit::put_str;
use crate::state::NavState;
use crate::theme;

/// The circle deck A's circle leads into, when its chain goes on.
pub(super) fn up_next(nav: &NavState, views: &Views) -> Option<usize> {
    nav.playground.linked_to(on_air(nav, views)?)
}

/// Deck A's circle: the one whose link the chain follows.
pub(super) fn on_air(nav: &NavState, views: &Views) -> Option<usize> {
    Some(nav.playground.deck_view(Deck::A, views, super::song(nav))?.index)
}

/// A chained circle's place in its chain, at its ring's top left, in its
/// chain's colour — a click there holds its link, as `t`.
pub(super) fn chain_mark(buf: &mut Buffer, at: (u16, u16), (chain, place): (usize, usize), index: usize, hits: &mut HitMap) {
    let words = place.to_string();
    let style = Style::default().fg(theme::track_color(chain - 1)).add_modifier(Modifier::BOLD);
    let end = put_str(buf, at.0, at.1, &words, style);
    hits.add(Rect::new(at.0, at.1, end - at.0, 1).intersection(buf.area), Target::Playground(Spot::Link(index)));
}

/// The line a link being made or an edit held puts over the circles in
/// place of its chips. Answers whether it drew one.
pub(super) fn held_line(buf: &mut Buffer, area: Rect, nav: &NavState) -> bool {
    let pg = &nav.playground;
    let screen = &nav.playground_screen;
    let name = |i: usize| pg.slots.get(i).map_or("", |s| s.name.as_str());
    let words = if let Some((from, _)) = screen.wiring {
        format!("{} \u{2192} let go on the circle it goes to \u{b7} esc", name(from))
    } else if let Some(from) = screen.linking {
        format!("pick where {} goes \u{2192} enter links", name(from))
    } else if let Some(held) = screen.held.as_ref() {
        match &held.what {
            Holding::Link => {
                let Some(link) = pg.slots.get(held.index).and_then(|s| s.link) else { return false };
                let into = pg.linked_to(held.index).map_or("", name);
                format!(
                    "{} \u{2192} {into} \u{b7} {}x \u{b7} in {} bars from the end \u{b7} mix {}",
                    name(held.index),
                    link.plays,
                    link.start,
                    link.mix
                )
            }
            Holding::Downbeat { .. } => {
                let at = pg.slots.get(held.index).map_or(0.0, |s| s.downbeat);
                format!("{} \u{b7} beat one at {at:.3} s", name(held.index))
            }
            Holding::Move => format!("moving {} \u{b7} enter puts it down \u{b7} esc puts it back", name(held.index)),
        }
    } else {
        return false;
    };
    let text = phosphor_app::state::elide_right(&words, usize::from(area.width.saturating_sub(1)));
    put_str(buf, area.x + 1, area.y, &text, theme::amber_bright());
    true
}

/// The set's news for the top right: the recording running — the REC
/// light, a click on it the `b` that stops it — else the link being
/// rehearsed on the cue.
pub(super) fn right_side(nav: &NavState) -> Option<(String, Style, Option<Spot>)> {
    if let Some(seconds) = nav.playground_screen.recording {
        let on = super::super::meters::blink_on();
        let style = Style::default()
            .fg(if on { theme::rec_active_val() } else { theme::glow().clip })
            .add_modifier(Modifier::BOLD);
        return Some((format!("\u{25CF} REC {} ", clock_words(seconds)), style, Some(Spot::Rec)));
    }
    let pg = &nav.playground;
    let from = pg.rehearsing()?;
    let into = pg.linked_to(from)?;
    let words = format!("  \u{25D6} {} \u{2192} {} ", pg.slots[from].name, pg.slots[into].name);
    Some((phosphor_app::state::elide_right(&words, 26), Style::default().fg(theme::cue_color()), None))
}

/// Grid mode's strip, over the bottom two rows of the circles' room: the
/// start of the recording as peaks, beat one marked on it and the beats
/// after it ticked under — a click there puts beat one where it is.
pub(super) fn strip(buf: &mut Buffer, grid: Rect, nav: &NavState, hits: &mut HitMap) {
    let Some(held) = nav.playground_screen.held.as_ref() else { return };
    let Holding::Downbeat { peaks, seconds } = &held.what else { return };
    if grid.height < 2 || grid.width < 8 || peaks.is_empty() {
        return;
    }
    let pg = &nav.playground;
    let area = Rect { x: grid.x + 1, y: grid.bottom() - 2, width: grid.width - 2, height: 2 };
    let width = usize::from(area.width);
    let bg = Style::default().bg(theme::overlay_bg());
    put_str(buf, area.x, area.y, &" ".repeat(width), bg);
    put_str(buf, area.x, area.y + 1, &" ".repeat(width), bg);
    // The loudest of the peaks each column covers: one pass, a column each.
    const LEVELS: [char; 8] = ['\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];
    let most = peaks.iter().copied().fold(f32::MIN_POSITIVE, f32::max);
    let column = |second: f64| ((second / seconds.max(1e-6)) * width as f64) as usize;
    let downbeat = pg.slots.get(held.index).map_or(0.0, |s| s.downbeat);
    let beat = 60.0 / pg.bpm_of(held.index, super::song(nav)).max(1.0);
    for c in 0..width {
        let from = c * peaks.len() / width;
        let to = ((c + 1) * peaks.len() / width).max(from + 1).min(peaks.len());
        let level = peaks[from..to].iter().copied().fold(0.0f32, f32::max) / most;
        let ch = LEVELS[((level * 7.0).round() as usize).min(7)];
        put_str(buf, area.x + c as u16, area.y, &ch.to_string(), theme::normal().bg(theme::overlay_bg()));
    }
    // The beats from beat one on, the bar lines bold; beat one in the
    // accent, on both rows.
    let quarters = super::song(nav).quarters_per_bar().round().max(1.0) as usize;
    for k in 0.. {
        let c = column(downbeat + k as f64 * beat);
        if c >= width {
            break;
        }
        let (ch, style) = match k {
            0 => ('\u{2503}', Style::default().fg(theme::glow().accent).bg(theme::overlay_bg()).add_modifier(Modifier::BOLD)),
            k if k % quarters == 0 => ('\u{2502}', theme::normal().bg(theme::overlay_bg())),
            _ => ('\u{2575}', theme::muted().bg(theme::overlay_bg())),
        };
        put_str(buf, area.x + c as u16, area.y + 1, &ch.to_string(), style);
        if k == 0 {
            put_str(buf, area.x + c as u16, area.y, &ch.to_string(), style);
        }
    }
    hits.add(area, Target::Playground(Spot::Strip));
}

/// Where on the strip column `x` of `area` is, in seconds of the
/// recording: what a click there puts beat one at.
pub(crate) fn strip_seconds(nav: &NavState, area: Rect, x: u16) -> Option<f64> {
    let Holding::Downbeat { seconds, .. } = &nav.playground_screen.held.as_ref()?.what else { return None };
    let into = f64::from(x.saturating_sub(area.x)) / f64::from(area.width.max(1));
    Some(into * seconds)
}
