//! The grid drawn: the patch of the lattice the keyboard covers, one row
//! an octave.
//!
//! Each row is twelve triangles, the octave's keys left to right, drawn as
//! six squares cut corner to corner — the major chord in each square's
//! lower half, the minor in its upper — so a key sits straight under the
//! same key an octave up. The rows stack upward with the octaves, each
//! named at its left. Every triangle carries its chord, and its key where
//! there is room; the keys down light theirs in the accent, with their
//! three notes at the corners where the rows are tall. In one, a key held behind the one sounding
//! is lit in the track's colour; the chord sounding shows its copies in
//! the other rows half lit, and `◆` marks the start chord's. A short pane
//! shows a window of the rows, round the row last played; a pane too
//! narrow for the triangles' names lists that row's twelve keys instead.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_app::format::note_name;
use phosphor_core::midi_fx::tonnetz::grid::{cell_of, key_of, HOME_OCTAVE};
use phosphor_core::midi_fx::tonnetz::lattice::{pitch_at, Cell, Triad};
use phosphor_core::midi_fx::tonnetz::colour::Colour;

use super::super::hit::{HitMap, Target};
use super::super::kit::put_str;
use super::lattice::{fill, ground_of, label, name_in, note_at, spelled, Lit, View};
use super::chord_name;
use crate::theme;

/// The octaves a full keyboard plays whole, C1 to C7.
const FULL: (i32, i32) = (1, 7);

/// The octaves a key can be in, C-1 to C9.
const ALL: (i32, i32) = (-1, 9);

/// Cells for the octaves' names at the left.
const NAMES_W: u16 = 4;

/// The narrowest square that still names its two chords.
const MIN_W: f64 = 8.0;

/// Cells a key takes in the strip: "◆F# F#m7 ".
const ENTRY_W: u16 = 10;

/// The tight entry, where the roomy ones would not show all twelve:
/// "◆F# F#m".
const TIGHT_W: u16 = 8;

/// What the grid shows.
pub(super) struct GridScene {
    pub start: Triad,
    /// The chord sounding, or last sounded.
    pub chord: Triad,
    pub sounding: bool,
    /// The keys down, and those of them sounding.
    pub pressed: u128,
    pub lit: u128,
    /// The colour every key's chord sounds in: the chord knob's.
    pub base: Colour,
    /// The key under the pointer.
    pub hover: Option<u8>,
    /// The octave last played, which a window of the rows is kept round.
    pub focus: i32,
    pub tc: Color,
}

impl GridScene {
    /// A key's chord, named as it sounds: in the chord knob's colour,
    /// "in key" in the start chord's.
    fn name(&self, triad: Triad) -> String {
        chord_name(triad, self.base, self.start, None)
    }

    /// The names of `keys`' chords in `room` cells each: as they sound
    /// where every one fits, the bare triads where any would run into its
    /// neighbour — the key sounding is named whole regardless.
    fn names(&self, keys: std::ops::Range<u8>, room: usize) -> impl Fn(u8, Triad) -> String + '_ {
        let fits = keys.clone().all(|k| self.name(cell_of(k, self.start).triad()).chars().count() <= room);
        move |k, triad| {
            if fits || self.lit & 1 << k != 0 { self.name(triad) } else { chord_name(triad, Colour::Plain, self.start, None) }
        }
    }

    /// How a key's triangle is lit.
    fn lit(&self, key: u8, triad: Triad) -> Lit {
        let down = self.pressed & 1 << key != 0;
        // A key sounding stays lit under the pointer that is playing it.
        if self.lit & 1 << key != 0 {
            Lit::Chord
        } else if Some(key) == self.hover {
            Lit::Hover
        } else if down {
            Lit::Step(0)
        } else if self.sounding && triad == self.chord {
            Lit::Partner
        } else {
            Lit::Rest
        }
    }
}

/// The octaves shown, lowest first, for `rows` of room: C1 to C7 where
/// they fit, a window round the octave last played where they do not —
/// and always that octave, so a key off a full keyboard still shows.
pub(super) fn window(rows: i32, focus: i32) -> (i32, i32) {
    let rows = rows.clamp(1, ALL.1 - ALL.0 + 1);
    let focus = focus.clamp(ALL.0, ALL.1);
    let full = FULL.1 - FULL.0 + 1;
    let mut lo = if rows >= full { FULL.0 } else { (focus - (rows - 1) / 2).clamp(FULL.0, FULL.1 + 1 - rows) };
    if focus < lo {
        lo = focus;
    } else if focus > lo + rows - 1 {
        lo = focus + 1 - rows;
    }
    (lo, lo + rows - 1)
}

/// The key on `octave`'s C.
fn c_of(octave: i32) -> Option<u8> {
    u8::try_from((octave + 1) * 12).ok().filter(|&k| k < 128)
}

/// Draw the grid into `area`, and register every triangle for the mouse
/// by its key.
pub(super) fn draw(buf: &mut Buffer, area: Rect, scene: &GridScene, hits: &mut HitMap) {
    if area.width < NAMES_W + 8 || area.height < 2 {
        return;
    }
    let field = Rect { x: area.x + NAMES_W, width: area.width - NAMES_W, ..area };
    // Two cells a row at least, five at most: tall rows make room for the
    // key's name under the chord's.
    let rows = (i32::from(field.height) / 2).min(FULL.1 - FULL.0 + 1);
    let (lo, hi) = window(rows, scene.focus);
    let h = (f64::from(field.height) / f64::from(hi - lo + 1)).floor().clamp(1.0, 5.0);
    // A row spans six squares, or seven half filled at each end when it
    // starts on a minor chord.
    // Every row lies the same way across; C4's stands for them all.
    let first = cell_of(60, scene.start);
    let last = cell_of(71, scene.start);
    let (x_lo, x_hi) = (f64::from(first.x), f64::from(last.x + 1));
    let w = (f64::from(field.width) / (x_hi - x_lo)).floor();
    // Triangles too narrow to carry their names would be a dark pattern:
    // the octave played last is listed key by key instead.
    if w < MIN_W {
        return strip(buf, area, scene, hits);
    }
    let rows_mid = f64::from(lo - HOME_OCTAVE) + f64::from(hi - lo + 1) / 2.0;
    let view = View { area: field, w, h, shear: 0.0, centre: ((x_lo + x_hi) / 2.0, rows_mid) };
    let shown = |cell: Cell| (lo..=hi).contains(&(cell.y + HOME_OCTAVE));
    let key = |cell: Cell| key_of(cell, scene.start).filter(|_| shown(cell));
    let ground = |cell: Cell| {
        key(cell).map(|k| ground_of(cell, scene.lit(k, cell.triad()), scene.sounding, scene.tc, 1))
    };
    fill(buf, &view, &ground, &|cell| key(cell).map(Target::GridKey), hits);

    // Two names side by side on a screen row are a square apart.
    let span = |oct: i32| c_of(oct).map_or(if oct < 0 { 0 } else { 128 }, u8::from);
    let named = scene.names(span(lo)..span(hi + 1), (w as usize).saturating_sub(1));
    for oct in lo..=hi {
        let Some(c) = c_of(oct) else { continue };
        for k in c..c.saturating_add(12).min(128) {
            let cell = cell_of(k, scene.start);
            let triad = cell.triad();
            let lit = scene.lit(k, triad);
            let field = ground_of(cell, lit, scene.sounding, scene.tc, 1);
            let ink = theme::ink_on(field);
            let bold = Style::default().fg(ink).add_modifier(Modifier::BOLD);
            if lit == Lit::Chord {
                let name = scene.name(triad);
                // Rows too short for the big letters still name it.
                if h >= 3.0 {
                    name_in(buf, &view, cell, &name, ink, w * 0.5);
                } else {
                    label(buf, &view, cell, 0, &name, bold);
                }
                // Short rows put a corner's note on the next row's names.
                if h >= 4.0 {
                    corners(buf, &view, cell);
                }
                continue;
            }
            label(buf, &view, cell, 0, &named(k, triad), bold);
            // The wide side of the triangle takes the second line: below
            // its middle for a lower half, above for an upper.
            let kdy = if cell.up { 1 } else { -1 };
            if h >= 4.0 {
                // "key C7", never bare: a key's name alone reads as a
                // seventh chord.
                let name = format!("key {}", note_name(k));
                let mark = if triad == scene.start { format!("\u{25C6}{name}") } else { name };
                label(buf, &view, cell, kdy, &mark, Style::default().fg(ink));
            } else if triad == scene.start {
                label(buf, &view, cell, kdy, "\u{25C6}", Style::default().fg(ink));
            }
        }
        // The octave's name at the left of its row, lit when a key of it
        // is down.
        let (_, sy) = view.to_screen((0.0, f64::from(oct - HOME_OCTAVE) + 0.5));
        let row = sy.floor();
        if row >= f64::from(area.top()) && row < f64::from(area.bottom()) {
            let down = scene.pressed & octave_keys(oct) != 0;
            let style = if down {
                Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::normal_val())
            };
            put_str(buf, area.x, row as u16, &format!("{:>3}", format!("C{oct}")), style);
        }
    }
}

/// The grid too narrow for its triangles: the octave played last, named
/// once at the top, then each key with its chord on the field its
/// triangle has — down the columns, as many across as fit — every key a
/// place the mouse can press. A key is its letter alone, dim, beside its
/// chord, bright: "C7 Gm" would read as a seventh chord.
fn strip(buf: &mut Buffer, area: Rect, scene: &GridScene, hits: &mut HitMap) {
    let oct = scene.focus.clamp(ALL.0, ALL.1);
    let Some(c) = c_of(oct) else { return };
    put_str(buf, area.x, area.y, &format!(" octave {oct}"), Style::default().fg(theme::normal_val()));
    let list = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
    let rows_at = |w: u16| 12u16.div_ceil((list.width / w).max(1));
    // Roomy entries where twelve fit, tight ones where they do not.
    let entry = if rows_at(ENTRY_W) <= list.height { ENTRY_W } else { TIGHT_W };
    let rows = rows_at(entry);
    // Rows that still do not fit scroll to keep the key sounding in view.
    let sounding = (c..c.saturating_add(12).min(128)).rposition(|k| scene.lit & 1 << k != 0);
    let skip = sounding.map_or(0, |i| (i as u16 % rows + 1).saturating_sub(list.height));
    let named = scene.names(c..c.saturating_add(12).min(128), usize::from(entry - 4));
    for (i, k) in (c..c.saturating_add(12).min(128)).enumerate() {
        let (col, row) = (i as u16 / rows, i as u16 % rows);
        let left = col * entry;
        if row < skip || row - skip >= list.height || left >= list.width {
            continue;
        }
        let at = Rect { x: list.x + left, y: list.y + row - skip, width: entry.min(list.width - left), height: 1 };
        let cell = cell_of(k, scene.start);
        let triad = cell.triad();
        let lit = scene.lit(k, triad);
        let field = ground_of(cell, lit, scene.sounding, scene.tc, 1);
        let ink = theme::ink_on(field);
        let name = named(k, triad);
        let mark = if triad == scene.start { "\u{25C6}" } else { " " };
        let key = format!("{mark}{:<3}", phosphor_midi::note::pitch_class_spelled(k % 12, false));
        // The key a shade under its chord, except on the lit field, where
        // a dimmed ink would lose its contrast.
        let key_ink = if lit == Lit::Chord { ink } else { theme::dim_color(ink, 60) };
        let fit = |text: &str, from: u16| text.chars().take(usize::from(at.width.saturating_sub(from))).collect::<String>();
        put_str(buf, at.x, at.y, &format!("{:<w$}", fit(&key, 0), w = usize::from(at.width)), Style::default().fg(key_ink).bg(field));
        put_str(buf, at.x + 4, at.y, &fit(&name, 4), Style::default().fg(ink).bg(field).add_modifier(Modifier::BOLD));
        hits.add(at, Target::GridKey(k));
    }
}

/// The keys of an octave as a set.
pub(super) fn octave_keys(oct: i32) -> u128 {
    c_of(oct).map_or(0, |c| (0..12u8).filter_map(|k| c.checked_add(k).filter(|&n| n < 128)).fold(0, |m, n| m | 1 << n))
}

/// A lit chord's three notes at its corners, cut out of the grid.
fn corners(buf: &mut Buffer, view: &View, cell: Cell) {
    let style = Style::default().fg(theme::glow().accent).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
    for (x, y) in cell.corners() {
        note_at(buf, view, (x, y), spelled(pitch_at(x, y)), style);
    }
}
