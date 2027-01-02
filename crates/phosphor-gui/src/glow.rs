//! The window's glow: how strong the player wants it ([`Glow`], kept in
//! config.json and changed with Cmd+G), how it is laid for the theme
//! ([`look`]), and the brighter light on what the player is working on
//! ([`light_up`]) — the cells the terminal marks as the cursor or the focus,
//! said through [`phosphor_tui::pixels`]. Only a look: the terminal has no
//! glow to set, and nothing here changes what anything does.

use phosphor_tui::pixels::{Ground, Overlays};

use crate::bloom::Look;
use crate::colour;
use crate::grid::CellSize;
use crate::scene::{Quad, GLYPH};

/// How much of a lit cell's extra light its words take.
const TEXT_BOOST: f32 = 0.35;

/// How much glow the player wants, the window's own setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Glow {
    Off,
    Soft,
    #[default]
    Full,
}

/// On a light ground the glow is ink soaking into paper, which reads as a
/// smudge if it is as strong as light on a dark screen: a fraction of it.
const INK: f32 = 0.08;

impl Glow {
    /// The setting as config.json keeps it; full where nothing is kept.
    #[must_use]
    pub fn from_word(word: Option<&str>) -> Self {
        match word {
            Some("off") => Self::Off,
            Some("soft") => Self::Soft,
            _ => Self::Full,
        }
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Soft => "soft",
            Self::Full => "full",
        }
    }

    /// The next setting, as Cmd+G steps: full, soft, off, and round.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Full => Self::Soft,
            Self::Soft => Self::Off,
            Self::Off => Self::Full,
        }
    }

    fn strength(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Soft => 0.5,
            Self::Full => 1.0,
        }
    }

    /// What the bottom bar says when it is changed, and how to change it
    /// again; on a light theme, that the glow there is the ink's.
    #[must_use]
    pub fn words(self, light: bool, mac: bool) -> String {
        let key = if mac { "Cmd+G" } else { "Ctrl+Shift+G" };
        let ink = if light && self != Self::Off { " ink" } else { "" };
        format!("glow (window): {}{ink} \u{b7} {key} changes it", self.word())
    }
}

/// How a frame drawn on `ground` glows at the setting `glow`, its cells
/// `cell` in size.
#[must_use]
pub fn look(glow: Glow, ground: Option<Ground>, cell: CellSize) -> Look {
    let Some(ground) = ground else { return Look { cell_w: cell.w, ..Look::OFF } };
    let strength = glow.strength() * if ground.light { INK } else { 1.0 };
    Look { strength, ground: colour::rgb(ground.colour, colour::DEFAULT_BG), light: ground.light, cell_w: cell.w }
}

/// Light what the player is working on brighter: every quad whose middle
/// is in a lit cell gives off that many times its light. A menu or a card
/// drawn over it is not lit through. `grid` is the room for a strength a
/// cell, kept between frames so a frame allocates nothing.
pub fn light_up(quads: &mut [Quad], overlays: &Overlays, cell: CellSize, (cols, rows): (u16, u16), grid: &mut Vec<f32>) {
    if overlays.lit.is_empty() || cols == 0 || rows == 0 {
        return;
    }
    let (cols, rows) = (usize::from(cols), usize::from(rows));
    grid.clear();
    grid.resize(cols * rows, 1.0);
    let mut paint = |a: phosphor_tui::pixels::Area, value: Option<f32>| {
        for y in usize::from(a.y)..(usize::from(a.y) + usize::from(a.h)).min(rows) {
            for x in usize::from(a.x)..(usize::from(a.x) + usize::from(a.w)).min(cols) {
                let at = &mut grid[y * cols + x];
                *at = value.map_or(1.0, |v| at.max(v));
            }
        }
    };
    for lit in &overlays.lit {
        paint(lit.area, Some(lit.strength));
    }
    for cover in &overlays.covers {
        paint(cover.area, None);
    }
    let (cw, ch) = (cell.w.max(1) as f32, cell.h.max(1) as f32);
    for quad in quads {
        let x = ((quad.pos[0] + quad.size[0] / 2.0) / cw) as usize;
        let y = ((quad.pos[1] + quad.size[1] / 2.0) / ch) as usize;
        if x < cols && y < rows {
            // Words lit only a little more, so a lit value stays sharp to
            // read; its ring, bar or note carries the brighter light.
            let boost = grid[y * cols + x];
            quad.emit *= if quad.mode == GLYPH { 1.0 + (boost - 1.0) * TEXT_BOOST } else { boost };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_tui::pixels::{Area, Cover, Lit};
    use ratatui::style::Color;

    const CELL: CellSize = CellSize { w: 8, h: 18, baseline: 14 };

    fn quad_at(x: f32, y: f32) -> Quad {
        Quad { pos: [x, y], size: [8.0, 18.0], uv: [0.0; 2], colour: [255; 4], mode: crate::scene::BOX, shape: [0.0; 4], colour2: [0; 4], emit: 1.0 }
    }

    #[test]
    fn the_setting_steps_round_and_reads_back() {
        assert_eq!(Glow::default(), Glow::Full, "full on a first run");
        assert_eq!(Glow::Full.next(), Glow::Soft);
        assert_eq!(Glow::Soft.next(), Glow::Off);
        assert_eq!(Glow::Off.next(), Glow::Full);
        for glow in [Glow::Off, Glow::Soft, Glow::Full] {
            assert_eq!(Glow::from_word(Some(glow.word())), glow);
        }
        assert_eq!(Glow::from_word(Some("nonsense")), Glow::Full);
        assert_eq!(Glow::from_word(None), Glow::Full);
    }

    #[test]
    fn the_bar_names_the_window_and_the_key() {
        assert_eq!(Glow::Soft.words(false, true), "glow (window): soft \u{b7} Cmd+G changes it");
        assert_eq!(Glow::Full.words(true, false), "glow (window): full ink \u{b7} Ctrl+Shift+G changes it");
        assert_eq!(Glow::Off.words(true, true), "glow (window): off \u{b7} Cmd+G changes it");
    }

    /// A dark theme glows as set; a light one a fraction of it, as ink; a
    /// frame that says nothing of its ground (a test's, a saved one) none.
    #[test]
    fn the_look_follows_the_theme() {
        let dark = Some(Ground { colour: Color::Rgb(0, 20, 30), light: false });
        let paper = Some(Ground { colour: Color::Rgb(240, 236, 228), light: true });
        assert_eq!(look(Glow::Full, dark, CELL).strength, 1.0);
        assert_eq!(look(Glow::Soft, dark, CELL).strength, 0.5);
        assert_eq!(look(Glow::Off, dark, CELL).strength, 0.0);
        let ink = look(Glow::Full, paper, CELL);
        assert!(ink.light && ink.strength > 0.0 && ink.strength < 0.5, "{ink:?}");
        assert_eq!(ink.ground, [240, 236, 228]);
        assert_eq!(look(Glow::Full, None, CELL).strength, 0.0);
    }

    /// What the player works on gives off more light, and nothing else
    /// does; a menu over it is not lit through.
    #[test]
    fn the_focus_is_lit_and_a_menu_over_it_is_not() {
        let mut overlays = Overlays::new();
        overlays.lit.push(Lit { area: Area { x: 1, y: 0, w: 2, h: 1 }, strength: 2.0 });
        let mut quads = vec![quad_at(0.0, 0.0), quad_at(8.0, 0.0), quad_at(16.0, 0.0), quad_at(8.0, 18.0)];
        let mut grid = Vec::new();
        light_up(&mut quads, &overlays, CELL, (4, 2), &mut grid);
        let emits: Vec<f32> = quads.iter().map(|q| q.emit).collect();
        assert_eq!(emits, vec![1.0, 2.0, 2.0, 1.0]);
        overlays.covers.push(Cover { area: Area { x: 2, y: 0, w: 2, h: 2 }, after: 0 });
        let mut quads = vec![quad_at(8.0, 0.0), quad_at(16.0, 0.0)];
        light_up(&mut quads, &overlays, CELL, (4, 2), &mut grid);
        assert_eq!((quads[0].emit, quads[1].emit), (2.0, 1.0), "the menu's cell is not lit");
    }
}
