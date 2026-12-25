//! The pads' view: the grid itself, note for note, and under it the
//! notes the pads are sounding on a keyboard as wide as the panel.
//!
//! The grid is the lattice laid square — a pad at each point, the
//! triangles between them the chords three pads make. The pads held are
//! cut out in the accent and their chord named in its triangle; the
//! triangles one pad away from it — where a finger goes next — are tinted
//! and named, as the keys' moves are in the other modes; the same chord's
//! other copies glow half way. Under it, the chord's name and its notes,
//! the keys sounding lit on the keyboard with their names beneath, so a
//! chord found on the pads can be learnt on the keys.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use phosphor_core::midi_fx::tonnetz::colour::Colour;
use phosphor_core::midi_fx::tonnetz::lattice::{Cell, Triad};
use phosphor_core::midi_fx::tonnetz::pads::{corner_point, pad_pitch, Grid};

use super::super::hit::{HitMap, Target};
use super::super::keyboard::{Marks, Shape, MARGIN};
use super::lattice::{fill, ground_of, label, name_in, note_at, spelled, Lit, Scene, View};
use super::{lattice_name, put, voice_paint, Live};
use crate::theme;

/// The pad grid as the knobs and the engine have it: its size, the note
/// the bottom-left pad plays, the note each pad sends, the pads down now.
pub(super) struct PadScene {
    pub cols: u8,
    pub rows: u8,
    pub corner: u8,
    pub notes: [[Option<u8>; 8]; 8],
    /// One bit a pad, column + 8 × row.
    pub pressed: u64,
    /// The pitch classes the pads down play.
    pub held: u16,
    /// The pitch classes sounding.
    pub sounding: u16,
}

impl PadScene {
    pub(super) fn of(live: &Live) -> Self {
        let (cols, rows) = live.grid.size();
        let mut notes = [[None; 8]; 8];
        let mut pressed = 0u64;
        let mut held = 0u16;
        for r in 0..rows {
            for c in 0..cols {
                let note = live.grid.note_of((c, r), live.first);
                notes[usize::from(r)][usize::from(c)] = note;
                if note.is_some_and(|n| live.keys.pressed & 1 << n != 0) {
                    pressed |= 1 << (c + 8 * r);
                    held |= 1 << pad_pitch(live.played.corner, (c, r));
                }
            }
        }
        Self { cols, rows, corner: live.played.corner, notes, pressed, held, sounding: live.sounding_pcs() }
    }
}

/// The triad three pads make, by the notes they send.
pub(super) fn pad_triad(live: &Live, notes: [u8; 3]) -> Option<Triad> {
    let mut mask = 0u16;
    for n in notes {
        let pad = live.grid.pad_of(n, live.first)?;
        mask |= 1 << pad_pitch(live.played.corner, pad);
    }
    (0..24u8).map(Triad::from_index).find(|t| t.mask() == mask)
}

/// Draw the pad grid into `area` — every pad a note at its place, the
/// triangles between them lit where the pads down make a chord — and
/// register every triangle for the mouse by its three pads.
pub(super) fn draw_grid(buf: &mut Buffer, area: Rect, scene: &Scene, pads: &PadScene, hits: &mut HitMap) {
    if area.width < 8 || area.height < 3 || pads.cols < 2 || pads.rows < 2 {
        return;
    }
    let (cols, rows) = (f64::from(pads.cols - 1), f64::from(pads.rows - 1));
    // A pad is square, and a cell twice as tall as it is wide: a step
    // across is about twice a step up, the grid as big as the area lets.
    // Whole cells, so every row and column of pads sits evenly.
    let h = ((f64::from(area.height) - 1.0) / rows).min((f64::from(area.width) - 5.0) / cols / 2.2).floor().max(1.0);
    let w = ((f64::from(area.width) - 5.0) / cols).min(h * 3.4).floor().max(3.0);
    let x0 = corner_point(pads.corner);
    // Centred where it fits; where it does not, held by its bottom-left
    // pad — the start chord's corner, where a hand begins — so what is cut
    // is the far side.
    let mid = (f64::from(area.x) + f64::from(area.width) / 2.0, f64::from(area.y) + f64::from(area.height) / 2.0);
    let cx = if cols * w + 4.0 <= f64::from(area.width) {
        f64::from(x0) + cols / 2.0
    } else {
        f64::from(x0) + (mid.0 - f64::from(area.x) - 2.0) / w
    };
    // The bottom row of pads on the area's last row of cells, any room
    // left over above the grid: it sits on the keyboard under it, and a
    // half row would cut the top or bottom row of pads off.
    let cy = (f64::from(area.bottom()) - 1.0 - mid.1) / h;
    let view = View { area, w, h, shear: 0.0, centre: (cx, cy) };
    let pad = |cell_point: (i32, i32)| -> Option<(u8, u8)> {
        let (c, r) = (cell_point.0 - x0, cell_point.1);
        (c >= 0 && r >= 0 && c < i32::from(pads.cols) && r < i32::from(pads.rows)).then_some((c as u8, r as u8))
    };
    let pressed = |p: (u8, u8)| pads.pressed & 1 << (p.0 + 8 * p.1) != 0;
    let inside = |cell: Cell| cell.x >= x0 && cell.x < x0 + i32::from(pads.cols) - 1 && cell.y >= 0 && cell.y < i32::from(pads.rows) - 1;
    let corners = |cell: Cell| cell.corners().map(pad);
    let lit = |cell: Cell| -> Lit {
        let down = corners(cell).iter().filter(|p| p.is_some_and(pressed)).count();
        if down == 3 {
            Lit::Chord
        } else if Some(cell.triad()) == scene.hover {
            Lit::Hover
        } else if cell.triad().mask() & !pads.sounding == 0 {
            // The same chord elsewhere on the grid: the lattice repeats.
            Lit::Partner
        } else if down == 2 {
            // Two of its pads held: one finger from it, where a hand goes
            // next.
            Lit::Reach(false)
        } else {
            Lit::Rest
        }
    };
    let ground = |cell: Cell| inside(cell).then(|| ground_of(cell, lit(cell), scene.sounding, scene.tc, 0));
    let target = |cell: Cell| {
        if !inside(cell) {
            return None;
        }
        let notes = corners(cell).map(|p| p.and_then(|(c, r)| pads.notes[usize::from(r)][usize::from(c)]));
        Some(Target::PadTriangle([notes[0]?, notes[1]?, notes[2]?]))
    };
    fill(buf, &view, &ground, &target, hits);

    // The chords the pads down make, named in their triangles; the ones a
    // finger away named small, where a name fits between the pads.
    for y in 0..i32::from(pads.rows) - 1 {
        for x in x0..x0 + i32::from(pads.cols) - 1 {
            for up in [true, false] {
                let cell = Cell { x, y, up };
                let triad = cell.triad();
                match lit(cell) {
                    Lit::Chord => {
                        // The chord knob colours a triad the pads hold
                        // exactly; pads holding more sound as they are.
                        let colour = if pads.held == triad.mask() { scene.base } else { Colour::Plain };
                        let name = super::chord_name(triad, colour, scene.home, None);
                        let ink = theme::ink_on(ground_of(cell, Lit::Chord, scene.sounding, scene.tc, 0));
                        name_in(buf, &view, cell, &name, ink, w * 0.5);
                    }
                    // A step of two rows has no row between the pads' own.
                    Lit::Reach(_) if h >= 3.0 && w >= 5.0 => {
                        let name = super::chord_name(triad, Colour::Plain, scene.home, None);
                        let ink = theme::ink_on(ground_of(cell, Lit::Reach(false), scene.sounding, scene.tc, 0));
                        label(buf, &view, cell, 0, &name, Style::default().fg(ink));
                    }
                    _ => {}
                }
            }
        }
    }

    // A note on every pad: the pads down cut out in the accent, a note
    // sounding elsewhere on the grid in the partner's tint.
    let accent = theme::glow().accent;
    let bg = theme::bg_val();
    for r in 0..pads.rows {
        for c in 0..pads.cols {
            let p = (x0 + i32::from(c), i32::from(r));
            let pc = pad_pitch(pads.corner, (c, r));
            // Pads closer than a padded name sit bare.
            let text = if w >= 5.0 { format!(" {} ", spelled(pc)) } else { spelled(pc).to_string() };
            let style = if pressed((c, r)) {
                Style::default().fg(theme::ink_on(accent)).bg(accent).add_modifier(Modifier::BOLD)
            } else if pads.sounding & 1 << pc != 0 {
                let field = theme::lattice_partner();
                Style::default().fg(theme::ink_on(field)).bg(field).add_modifier(Modifier::BOLD)
            } else {
                // A pad at rest: a key cap a shade off the field, the
                // corner — where the start chord's root sits — in bold.
                let style = Style::default().fg(theme::bright_val()).bg(theme::lighten(bg, 10));
                if (c, r) == (0, 0) { style.add_modifier(Modifier::BOLD) } else { style }
            };
            note_at(buf, &view, p, &text, style);
        }
    }
}

/// The lowest and highest key the keyboard under the pads may show: an
/// 88's.
const KEYS: (u8, u8) = (21, 108);

/// The rows the keyboard under the pads takes out of `room` beside a grid
/// of `pad_rows`: its words, two to four rows of keys, the names under
/// them and the pads' two shapes. The grid keeps two rows a step where it
/// can — a step of one squashes its triangles flat — and the keyboard
/// shrinks to fit, down to its words, two rows of keys and their names.
pub(super) fn keys_height(room: u16, pad_rows: u8) -> u16 {
    let grid = u16::from(pad_rows.saturating_sub(1)) * 2 + 1;
    let keys = room.saturating_sub(grid).min(8);
    if keys >= 4 {
        keys
    } else if room >= 12 {
        4
    } else {
        0
    }
}

/// Under the grid: the chord the pads sound and its notes, those notes lit
/// on a keyboard as wide as `area`, each named under its key, and the two
/// shapes a chord takes on the pads.
pub(super) fn draw_keys(frame: &mut Frame, area: Rect, live: &Live, tc: Color) {
    if area.height < 4 || area.width < 20 {
        return;
    }
    let notes = sounding(live);
    put(frame, area, 0, notes_line(live, "the notes you hear, on the keys", "hold pads: their notes light up here"));
    // Words, keys, names, shapes: the keys take what is left, three to
    // four rows; a second row of names where two would touch.
    let name_rows = if area.height >= 8 { 2 } else { 1 };
    let shapes = u16::from(area.height >= 6);
    let rows = (area.height - 1 - name_rows - shapes).clamp(2, 4);
    // The grand keyboard's keys on the band's dark rest, not ivory: a lit
    // key must stand out from the white keys around it in every theme
    // (see the contrast test), as on the voicing's small keyboard.
    let shape = Shape { ivory: false, ..Shape::grand(usize::from(rows)) };
    let width = usize::from(area.width);
    let (from, to) = match (notes.first(), notes.last()) {
        (Some(&lo), Some(&hi)) => (lo, hi),
        // Resting: the range the pads' notes are voiced in.
        _ => (live.low, live.high),
    };
    let lo = shape.window_lo(KEYS.0, KEYS.1, width, from, to);
    let paint = voice_paint(live, tc);
    for (dy, line) in shape.draw(lo, KEYS.1, width, &paint).into_iter().enumerate() {
        put(frame, area, 1 + dy as u16, line);
    }
    // Each note's name under its key, in its key's colour, on the first
    // row with room for it.
    let mut lines = [Marks::new(width), Marks::new(width)];
    let mut ends = [0usize; 2];
    for &n in notes.iter().filter(|&&n| n >= lo) {
        let ink = Style::default().fg(paint(n).bg).add_modifier(Modifier::BOLD);
        let name = phosphor_app::format::note_name(n);
        let at = shape.column_of(lo, n).saturating_sub(name.chars().count() / 2).max(MARGIN);
        if let Some(row) = (0..usize::from(name_rows)).find(|&r| ends[r] == 0 || at > ends[r]) {
            lines[row].text(at, &name, ink);
            ends[row] = at + name.chars().count();
        }
    }
    for (dy, marks) in lines.into_iter().take(usize::from(name_rows)).enumerate() {
        put(frame, area, 1 + rows + dy as u16, marks.line());
    }
    if shapes > 0 {
        put(frame, area, area.height - 1, shapes_line(live));
    }
}

/// The notes the pads are sounding, lowest first.
fn sounding(live: &Live) -> Vec<u8> {
    let chord = if live.sounding { live.keys.chord } else { 0 };
    (0..128u8).filter(|&n| chord & 1 << n != 0).collect()
}

/// The chord the pads sound and its notes by name, `after` them — or, with
/// nothing sounding, `resting`: the keyboard's words, and the whole of it
/// on a panel too short for the keyboard.
pub(super) fn notes_line(live: &Live, after: &str, resting: &str) -> Line<'static> {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    let notes = sounding(live);
    if notes.is_empty() {
        return Line::from(vec![Span::styled(" no chord ", accent), Span::styled(format!("\u{00b7} {resting}"), theme::muted())]);
    }
    let names: Vec<String> = notes.iter().map(|&n| phosphor_app::format::note_name(n)).collect();
    let mut spans = vec![
        Span::styled(format!(" {} ", live.name()), accent),
        Span::styled("\u{00b7} ", theme::dim()),
        Span::styled(names.join("  "), theme::bright()),
    ];
    if !after.is_empty() {
        spans.push(Span::styled(format!("  \u{00b7} {after}"), theme::muted()));
    }
    Line::from(spans)
}

/// The two shapes a chord takes on the pads, and where the grid is, on
/// one line.
pub(super) fn shapes_line(live: &Live) -> Line<'static> {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    let corner = lattice_name(live.played.corner);
    // Only the Launchpad's arrows scroll: elsewhere those are mixer sends.
    let scroll = if live.grid == Grid::Launchpad { " \u{00b7} arrows scroll" } else { "" };
    Line::from(vec![
        Span::styled(" \u{231E} major ", accent),
        Span::styled("pad, right, above  ", theme::muted()),
        Span::styled("\u{231D} minor ", accent),
        Span::styled("pad, right, below that", theme::muted()),
        Span::styled(format!("  \u{00b7} bottom-left {corner}{scroll} \u{00b7} r learns"), theme::dim()),
    ])
}
