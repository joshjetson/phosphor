//! Under the lattice: what the keys do from here.
//!
//! In the layers, a ribbon of the whole keyboard first — each layer a
//! stretch of it, the one the last key was on lit, the keys the keyboard
//! reaches with its octave buttons where they are bracketed under it — so
//! a short keyboard always shows which layer it is on. Then that layer's
//! twelve keys, each a chip in the tint its triangle has on the lattice —
//! warm for the flips, cool for the rest — with its move and the chord it
//! plays from here, a key down lit in the accent. The simple layout has
//! the chips alone, its one layer's; the pads, the two shapes a chord
//! takes on the grid.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use phosphor_core::midi_fx::tonnetz::lattice::Triad;
use phosphor_core::midi_fx::tonnetz::layers::{size_span, Action, Colour, Layer, SIZE_LABELS};
use phosphor_core::midi_fx::tonnetz::walk::Move;
use phosphor_core::midi_fx::tonnetz::Mode;

use super::lattice::Mark;
use super::{chord_name, lattice_name, put, Live};
use crate::theme;

/// The rows the twelve keys take, and the ribbon.
const MAP_H: u16 = 3;
const RIBBON_H: u16 = 2;

/// Whether a key's move is one of the three flips, tinted warm.
fn warm(action: Action) -> bool {
    matches!(action, Action::Go(Move::P | Move::L | Move::R, _))
}

/// The triangles the layer in play's keys reach from the chord, each by
/// the first key that reaches it.
pub(super) fn marks(live: &Live) -> Vec<Mark> {
    let Some(layer) = live.layer().filter(|l| l.moves()) else { return Vec::new() };
    let mut out: Vec<Mark> = Vec::with_capacity(12);
    for k in 0..12u8 {
        let key = layer.key_at(k);
        let Some((to, colour)) = key.lands(live.walk.chord, live.home) else { continue };
        if to == live.walk.chord || out.iter().any(|m| m.to == to) {
            continue;
        }
        let tag = if layer == Layer::Colour { format!("{}{}", key.tag, colour.mark()) } else { key.tag.to_string() };
        out.push(Mark { to, key: lattice_name(k), tag, warm: warm(key.action) });
    }
    out
}

/// The rows under the lattice, out of `room`.
pub(super) fn height(live: &Live, room: u16) -> u16 {
    match live.mode {
        Mode::Layers if room >= 16 => RIBBON_H + MAP_H,
        Mode::Layers if room >= 10 => RIBBON_H,
        _ if room >= 12 => MAP_H,
        _ => 0,
    }
}

pub(super) fn draw(frame: &mut Frame, area: Rect, live: &Live) {
    if area.height == 0 {
        return;
    }
    match live.mode {
        Mode::Pads => pad_shapes(frame, area, live),
        Mode::Simple => key_map(frame, area, live, Layer::Single),
        Mode::Layers => {
            ribbon(frame, Rect { height: area.height.min(RIBBON_H), ..area }, live);
            if area.height > RIBBON_H {
                key_map(frame, Rect { y: area.y + RIBBON_H, height: area.height - RIBBON_H, ..area }, live, live.played.layer);
            }
        }
    }
}

/// The whole keyboard, A0 to C8, a stretch a layer, the one in play lit;
/// with a second row, the keys the keyboard reaches bracketed.
pub(super) fn ribbon(frame: &mut Frame, area: Rect, live: &Live) {
    let width = usize::from(area.width);
    if width < 8 {
        return;
    }
    let (lo, hi) = size_span(live.size);
    let shift = i16::from(live.played.page) * 12;
    let (lo, hi) = ((i16::from(lo) + shift).clamp(0, 127) as u8, (i16::from(hi) + shift).clamp(0, 127) as u8);
    let key_at = |x: usize| (21 + x * 88 / width) as u8;
    let x_of = |key: u8| (usize::from(key.saturating_sub(21)) * width).div_ceil(88).min(width);
    let mut spans = Vec::new();
    let mut x = 0;
    while x < width {
        let layer = Layer::of_key(key_at(x));
        let end = (x..width).find(|&e| Layer::of_key(key_at(e)) != layer).unwrap_or(width);
        let (a, b) = layer.span();
        let field = if layer == live.played.layer {
            theme::glow().accent
        } else if b >= lo && a <= hi {
            theme::lattice_reach(false)
        } else {
            theme::lattice_rest(true)
        };
        let room = end - x;
        let name = layer.name();
        let text = if room >= name.len() + 2 {
            format!("{name:^room$}")
        } else {
            format!("{:^room$}", name.chars().take(room.saturating_sub(1)).collect::<String>())
        };
        let mut style = Style::default().fg(theme::ink_on(field)).bg(field);
        if layer == live.played.layer {
            style = style.add_modifier(Modifier::BOLD);
        }
        spans.push(Span::styled(text, style));
        // A hair between two stretches.
        x = end;
    }
    put(frame, area, 0, Line::from(spans));
    if area.height < 2 {
        return;
    }
    let (a, b) = (x_of(lo), x_of(hi.saturating_add(1)).max(x_of(lo) + 2));
    let inner = b.saturating_sub(a + 2);
    let size = SIZE_LABELS.get(usize::from(live.size)).copied().unwrap_or("61");
    let words = match live.played.page {
        0 => format!(" {size} keys "),
        p => format!(" {size} keys {p:+} oct "),
    };
    let fill = inner.saturating_sub(words.chars().count());
    let bracket = format!(
        "{}\u{2514}{}{}{}\u{2518}",
        " ".repeat(a),
        "\u{2500}".repeat(fill / 2),
        if inner >= words.chars().count() { words.as_str() } else { "" },
        "\u{2500}".repeat(if inner >= words.chars().count() { fill - fill / 2 } else { inner }),
    );
    put(frame, area, 1, Line::from(Span::styled(bracket, theme::muted())));
}

/// A layer's twelve keys: each key's name, its move, and the chord it
/// plays from here — the keys down now lit.
fn key_map(frame: &mut Frame, area: Rect, live: &Live, layer: Layer) {
    let col_w = (usize::from(area.width).saturating_sub(1) / 12).clamp(4, 9);
    // The keys down on this layer — above the split, in the simple layout.
    let span = if live.mode == Mode::Simple { (live.split, 127) } else { layer.span() };
    let down = (span.0..=span.1).filter(|&n| n < 128 && live.keys.pressed & 1 << n != 0).fold(0u16, |m, n| m | 1 << (n % 12));
    let chord = live.walk.chord;
    let mut rows: [Vec<Span>; 3] = [vec![Span::raw(" ")], vec![Span::raw(" ")], vec![Span::raw(" ")]];
    for k in 0..12u8 {
        let key = layer.key_at(k);
        let name = lattice_name(k);
        let (tag, lands, field) = match key.action {
            Action::Start => ("pick".to_string(), chord_name(Triad::new(k, false), Colour::Plain, None), theme::lattice_reach(false)),
            Action::Bass => ("bass".to_string(), chord_name(chord, live.played.colour, Some(k)), theme::lattice_reach(false)),
            Action::Voice(_) => (key.tag.to_string(), String::new(), theme::lattice_rest(false)),
            Action::Go(..) | Action::Home => {
                let (to, colour) = key.lands(chord, live.home).unwrap_or((chord, Colour::Plain));
                let tag = if layer == Layer::Colour { format!("{}{}", key.tag, colour.mark()) } else { key.tag.to_string() };
                let field = if matches!(key.action, Action::Go(Move::Stay, _)) {
                    theme::lattice_rest(true)
                } else {
                    theme::lattice_reach(warm(key.action))
                };
                (tag, chord_name(to, colour, None), field)
            }
        };
        let field = if down & 1 << k != 0 { theme::glow().accent } else { field };
        let ink = Style::default().fg(theme::ink_on(field)).bg(field);
        let chip = |text: &str| {
            let text: String = text.chars().take(col_w - 2).collect();
            format!(" {text:<w$}", w = col_w - 2)
        };
        rows[0].push(Span::styled(chip(name), ink.add_modifier(Modifier::BOLD)));
        rows[1].push(Span::styled(chip(&tag), ink));
        rows[2].push(Span::styled(chip(&lands), ink));
        for row in &mut rows {
            row.push(Span::raw(" "));
        }
    }
    for (dy, row) in rows.into_iter().enumerate() {
        put(frame, area, dy as u16, Line::from(row));
    }
}

/// The two shapes a chord takes on the pads, and where the grid is.
fn pad_shapes(frame: &mut Frame, area: Rect, live: &Live) {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    let corner = lattice_name(live.played.corner);
    let lines = [
        Line::from(vec![
            Span::styled(" \u{231E} major ", accent),
            Span::styled("a pad, the one right of it, the one above", theme::muted()),
        ]),
        Line::from(vec![
            Span::styled(" \u{231D} minor ", accent),
            Span::styled("a pad, the one right of it, the one below that", theme::muted()),
        ]),
        Line::from(Span::styled(
            format!(" bottom-left pad {corner} \u{00b7} arrows scroll \u{00b7} r learns your pads"),
            theme::dim(),
        )),
    ];
    for (dy, line) in lines.into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
}
