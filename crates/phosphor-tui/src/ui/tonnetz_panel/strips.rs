//! Under the lattice: what the keys do from here.
//!
//! In the layers, a ribbon of the whole keyboard first — each layer a
//! stretch of it, the layer of moves the last move key was on lit — so a
//! short keyboard paging with its octave buttons always shows where it is.
//! Then that layer's twelve keys, each a chip in the tint its triangle has
//! on the lattice — warm for the flips, cool for the rest — with its move
//! and the chord it plays from here, a key down lit in the accent. The
//! simple layout has the chips alone, its one layer's; the pads, the two
//! shapes a chord takes on the grid. The grid mode has a ribbon of the
//! octaves, each named with the chord its F plays, and the chips of the
//! octave last played: each key's chord and its numeral.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use phosphor_core::midi_fx::tonnetz::colour::Colour;
use phosphor_core::midi_fx::tonnetz::grid::{chord_of, octave, ANCHOR};
use phosphor_core::midi_fx::tonnetz::lattice::Triad;
use phosphor_core::midi_fx::tonnetz::layers::{key_words, Action, Layer};
use phosphor_core::midi_fx::tonnetz::pads::Grid;
use phosphor_core::midi_fx::tonnetz::walk::Move;
use phosphor_core::midi_fx::tonnetz::Mode;

use super::grid::octave_keys;
use super::lattice::Mark;
use super::{lattice_name, put, Live};
use crate::theme;

/// The rows the twelve keys take, and the ribbon.
const MAP_H: u16 = 3;
const RIBBON_H: u16 = 1;

/// Whether a key's move is one of the three flips, tinted warm.
fn warm(action: Action) -> bool {
    matches!(action, Action::Go(Move::P | Move::L | Move::R, _))
}

/// A key's tag from the chord: its own, in the chord's case where the
/// named moves number it, the colour's mark after it on the colour layer.
fn tag_of(layer: Layer, pc: u8, colour: Colour, from: Triad) -> String {
    let (tag, _) = key_words(layer, pc, from);
    if layer == Layer::Colour { format!("{tag}{}", colour.mark()) } else { tag.to_string() }
}

/// The triangles the layer in play's keys reach from the chord, each by
/// the first key that reaches it.
pub(super) fn marks(live: &Live) -> Vec<Mark> {
    let Some(layer) = live.layer().filter(|l| l.moves()) else { return Vec::new() };
    // A key that strikes the chord again on stay reaches nowhere new.
    let again = layer_pcs(live, live.keys.again, layer);
    let mut out: Vec<Mark> = Vec::with_capacity(12);
    for k in (0..12u8).filter(|k| again & 1 << k == 0) {
        let key = layer.key_at(k);
        let Some((to, colour)) = key.lands(live.walk.chord, live.home) else { continue };
        if to == live.walk.chord || out.iter().any(|m| m.to == to) {
            continue;
        }
        let tag = tag_of(layer, k, colour, live.walk.chord);
        out.push(Mark { to, key: lattice_name(k), tag, warm: warm(key.action) });
    }
    out
}

/// The rows under the lattice, out of `room`.
pub(super) fn height(live: &Live, room: u16) -> u16 {
    match live.mode {
        Mode::Layers | Mode::Grid if room >= 15 => RIBBON_H + MAP_H,
        Mode::Layers | Mode::Grid if room >= 10 => RIBBON_H,
        _ if room >= 12 => MAP_H,
        _ => 0,
    }
}

pub(super) fn draw(frame: &mut Frame, area: Rect, live: &Live, tc: Color) {
    if area.height == 0 {
        return;
    }
    let under = Rect { y: area.y + RIBBON_H, height: area.height.saturating_sub(RIBBON_H), ..area };
    match live.mode {
        Mode::Pads => pad_shapes(frame, area, live),
        Mode::Simple => key_map(frame, area, live, Layer::Single),
        Mode::Layers | Mode::Grid => {
            ribbon(frame, Rect { height: RIBBON_H, ..area }, live);
            if under.height == 0 {
                return;
            }
            if live.mode == Mode::Grid {
                grid_map(frame, under, live, tc);
            } else {
                key_map(frame, under, live, live.played.layer);
            }
        }
    }
}

/// The whole keyboard, A0 to C8, a stretch a layer — on the grid, an
/// octave, with the chord its F plays — the one in play lit.
pub(super) fn ribbon(frame: &mut Frame, area: Rect, live: &Live) {
    if live.mode == Mode::Grid {
        let name = |oct: i32, room: usize| {
            let centre = (oct + 1) * 12 + i32::from(ANCHOR);
            let named = u8::try_from(centre).map(|k| format!("C{oct}\u{00b7}{}", live.named(chord_of(k, live.home), Colour::Plain)));
            // The chord only where it fits whole, a cell to spare.
            match named {
                Ok(named) if room > named.chars().count() => named,
                _ => format!("C{oct}"),
            }
        };
        let here = |oct: i32| live.keys.pressed & octave_keys(oct) != 0;
        return stretches(frame, area, octave, name, here);
    }
    let layer = |id: i32| Layer::from_index(id as u8);
    stretches(frame, area, |k| i32::from(Layer::of_key(k).index()), |id, _| layer(id).name().to_string(), |id| {
        layer(id) == live.played.layer
    });
}

/// A ribbon of the keyboard's 88 keys cut in stretches by `part`, each
/// named by `name` in the room it has and lit where `here` says.
fn stretches(
    frame: &mut Frame,
    area: Rect,
    part: impl Fn(u8) -> i32,
    name: impl Fn(i32, usize) -> String,
    here: impl Fn(i32) -> bool,
) {
    let width = usize::from(area.width);
    if width < 8 {
        return;
    }
    let key_at = |x: usize| (21 + x * 88 / width) as u8;
    let mut spans = Vec::new();
    let mut x = 0;
    while x < width {
        let id = part(key_at(x));
        let end = (x..width).find(|&e| part(key_at(e)) != id).unwrap_or(width);
        let lit = here(id);
        // The stretches alternate a shade, so each reads as its own.
        let field = if lit { theme::glow().accent } else { theme::lattice_rest(id.rem_euclid(2) == 0) };
        let room = end - x;
        let name = name(id, room);
        let text = if room >= name.chars().count() + 2 {
            format!("{name:^room$}")
        } else {
            format!("{:^room$}", name.chars().take(room.saturating_sub(1)).collect::<String>())
        };
        let style = Style::default().fg(theme::ink_on(field)).bg(field);
        spans.push(Span::styled(text, if lit { style.add_modifier(Modifier::BOLD) } else { style }));
        x = end;
    }
    put(frame, area, 0, Line::from(spans));
}

/// One key's chip under the lattice: its name, a tag, the chord it plays,
/// on the field it is tinted.
struct Chip {
    key: String,
    tag: String,
    lands: String,
    field: Color,
}

/// Twelve keys' chips, three rows deep, and `note` dim after the first
/// row — the chips narrowed a cell each to make room for it where they
/// can be, the note left out where they cannot.
fn chips(frame: &mut Frame, area: Rect, chips: &[Chip], note: Option<&str>) {
    let width = usize::from(area.width);
    let note_w = note.map_or(0, |n| n.chars().count() + 1);
    let room = chip_room(width.saturating_sub(note_w));
    let note = note.filter(|_| 1 + 12 * (room + 2) + note_w <= width);
    let mut rows: [Vec<Span>; 3] = [vec![Span::raw(" ")], vec![Span::raw(" ")], vec![Span::raw(" ")]];
    for chip in chips {
        let ink = Style::default().fg(theme::ink_on(chip.field)).bg(chip.field);
        let cut = |text: &str| {
            let text: String = text.chars().take(room).collect();
            format!(" {text:<room$}")
        };
        rows[0].push(Span::styled(cut(&chip.key), ink.add_modifier(Modifier::BOLD)));
        rows[1].push(Span::styled(cut(&chip.tag), ink));
        rows[2].push(Span::styled(cut(&chip.lands), ink));
        for row in &mut rows {
            row.push(Span::raw(" "));
        }
    }
    if let Some(note) = note {
        rows[0].push(Span::styled(note.to_string(), theme::dim()));
    }
    for (dy, row) in rows.into_iter().enumerate() {
        put(frame, area, dy as u16, Line::from(row));
    }
}

/// The cells a chip has for its words, the chips sharing `width`.
fn chip_room(width: usize) -> usize {
    (width.saturating_sub(1) / 12).clamp(4, 9) - 2
}

/// A row of chips drawn with its chords named as they sound where every
/// name fits its chip, and as their bare triads where any would be cut — a
/// cut name, "Cmaj" for Cmaj7, would name the wrong chord — the knob's
/// colour then said once at the row's end ("+11th"), so a colour on is
/// never hidden. The big letters and the status line carry the whole name.
fn fitted_chips(frame: &mut Frame, area: Rect, live: &Live, row: impl Fn(bool) -> Vec<Chip>) {
    let room = chip_room(usize::from(area.width));
    let (full, plain) = (row(true), row(false));
    let cut = |a: &str, b: &str| a != b && a.chars().count() > room;
    if !full.iter().zip(&plain).any(|(f, p)| cut(&f.tag, &p.tag) || cut(&f.lands, &p.lands)) {
        return chips(frame, area, &full, None);
    }
    let base = live.colour(Colour::Plain);
    let note = (base != Colour::Plain).then(|| format!("+{}", base.label()));
    chips(frame, area, &plain, note.as_deref());
}

/// The grid's octave last played, key by key: each key, its chord, and
/// what that is in the start chord's key — the keys sounding lit, the
/// start chord's warm.
fn grid_map(frame: &mut Frame, area: Rect, live: &Live, tc: Color) {
    let Ok(c) = u8::try_from((live.grid_focus() + 1) * 12) else { return };
    let lit = live.grid_lit();
    let row = |coloured: bool| -> Vec<Chip> {
        (c..c.saturating_add(12).min(128))
        .map(|k| {
            let triad = chord_of(k, live.home);
            let field = if lit & 1 << k != 0 {
                theme::glow().accent
            } else if live.keys.pressed & 1 << k != 0 {
                theme::lattice_step(tc, 0, 1)
            } else {
                theme::lattice_reach(triad == live.home)
            };
            // The letter alone: the ribbon above lights the octave, and
            // "C7" over "Gm" would read as a seventh chord.
            Chip {
                key: phosphor_midi::note::pitch_class_spelled(k % 12, false).to_string(),
                tag: live.named_if(coloured, triad, Colour::Plain, None),
                lands: triad.numeral(live.home).to_string(),
                field,
            }
        })
        .collect()
    };
    fitted_chips(frame, area, live, row);
}

/// A layer's twelve keys: each key's name, its move, and the chord it
/// plays from here — the keys down now lit.
fn key_map(frame: &mut Frame, area: Rect, live: &Live, layer: Layer) {
    let down = layer_pcs(live, live.keys.pressed, layer);
    let again = layer_pcs(live, live.keys.again, layer);
    // The word where a chip has room for it, the mark where it has not.
    let again_tag = if chip_room(usize::from(area.width)) >= 5 { "again" } else { "\u{21bb}" };
    let chord = live.walk.chord;
    let row = |coloured: bool| -> Vec<Chip> {
        let mut row = Vec::with_capacity(12);
        for k in 0..12u8 {
            let key = layer.key_at(k);
            let (tag, lands, field) = match key.action {
                Action::Start => {
                    ("pick".to_string(), live.named_if(coloured, Triad::new(k, false), Colour::Plain, None), theme::lattice_reach(false))
                }
                Action::Bass => {
                    ("bass".to_string(), live.named_if(coloured, chord, live.played.colour, Some(k)), theme::lattice_reach(false))
                }
                Action::Voice(_) => (key.tag.to_string(), String::new(), theme::lattice_rest(false)),
                // On stay, the last move's key strikes the chord again.
                Action::Go(..) if again & 1 << k != 0 => {
                    (again_tag.to_string(), live.named_if(coloured, chord, live.played.colour, None), theme::lattice_rest(true))
                }
                Action::Go(..) | Action::Home => {
                    let (to, colour) = key.lands(chord, live.home).unwrap_or((chord, Colour::Plain));
                    let field = if matches!(key.action, Action::Go(Move::Stay, _)) {
                        theme::lattice_rest(true)
                    } else {
                        theme::lattice_reach(warm(key.action))
                    };
                    (tag_of(layer, k, colour, chord), live.named_if(coloured, to, colour, None), field)
                }
            };
            let field = if down & 1 << k != 0 { theme::glow().accent } else { field };
            row.push(Chip { key: lattice_name(k).to_string(), tag, lands, field });
        }
        row
    };
    fitted_chips(frame, area, live, row);
}

/// The pitch classes of `set`'s keys on `layer` — above the split, in the
/// simple layout, where every octave is the one layer of moves.
pub(super) fn layer_pcs(live: &Live, set: u128, layer: Layer) -> u16 {
    let span = if live.mode == Mode::Simple { (live.split, 127) } else { layer.span() };
    (span.0..=span.1).filter(|&n| n < 128 && set & 1 << n != 0).fold(0u16, |m, n| m | 1 << (n % 12))
}

/// The two shapes a chord takes on the pads, and where the grid is.
fn pad_shapes(frame: &mut Frame, area: Rect, live: &Live) {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    let corner = lattice_name(live.played.corner);
    // Only the Launchpad's arrows scroll: elsewhere those are mixer sends.
    let scroll = if live.grid == Grid::Launchpad { " \u{00b7} arrows scroll" } else { "" };
    let lines = [
        Line::from(vec![
            Span::styled(" \u{231E} major ", accent),
            Span::styled("a pad, the one right of it, the one above", theme::muted()),
        ]),
        Line::from(vec![
            Span::styled(" \u{231D} minor ", accent),
            Span::styled("a pad, the one right of it, the one below that", theme::muted()),
        ]),
        Line::from(Span::styled(format!(" bottom-left pad {corner}{scroll} \u{00b7} r learns your pads"), theme::dim())),
    ];
    for (dy, line) in lines.into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
}
