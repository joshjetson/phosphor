//! A device's face: one picture as big as the pane allows, the device's
//! sections as pages, and eight knobs — the same layout for a synth, an EQ,
//! a compressor, a reverb and a delay, so the keys and the eye learn it
//! once.
//!
//! What a face shows is the device's business ([`Face`]); where everything
//! sits is this file's. As the pane shrinks the knob rings go from large to
//! small, then fold into two rows of words, and the picture goes before the
//! knobs do: a player can play from the knobs and the numbers without the
//! picture, and not the other way round.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

use crate::theme::{self, lighten};
use crate::ui::hit::{Control, HitMap, Target};
use crate::ui::kit::knob::{knob, KnobSize, Ring};
use crate::ui::kit::{put_char, put_str};

/// One knob on a page.
pub(crate) struct FaceKnob {
    pub name: String,
    /// Where the knob points, 0..1.
    pub value: f32,
    pub bipolar: bool,
    /// The value in the knob's own words.
    pub text: String,
    /// Whether it does anything at these settings; a dead knob is dim.
    pub live: bool,
    /// What modulation moves it over, where anything does.
    pub swing: Option<crate::ui::kit::knob::Swing>,
}

/// What a face shows.
pub(crate) struct Face<'a> {
    pub title: String,
    pub pages: Vec<&'a str>,
    pub page: usize,
    pub knobs: Vec<FaceKnob>,
    /// The knob under the cursor, on this page.
    pub selected: Option<usize>,
    /// The line under the knobs: the selected knob in full.
    pub readout: Line<'static>,
    /// The device's colour: the track's.
    pub ink: Color,
    /// The picture, drawn into the room the knobs leave it, its handles put
    /// on the hit map.
    pub picture: &'a dyn Fn(&mut Buffer, Rect, &mut HitMap),
    /// The readout's numbers a drag turns, by their place among its spans.
    pub readout_controls: &'a [(usize, Control)],
}

/// The fewest rows a picture is worth drawing in.
const PICTURE_MIN_ROWS: u16 = 4;
/// The most pages shown as a row of dots.
const MOST_DOTS: usize = 12;

/// How the knobs are drawn in the room there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Knobs {
    /// Rings and their names: the ring's rows, then one for the name.
    Rings(KnobSize),
    /// No rings: `name value` cells, `per_row` to a row.
    Words { per_row: u16 },
}

impl Knobs {
    fn rows(self) -> u16 {
        match self {
            Self::Rings(size) => size.cells().1 + 1,
            Self::Words { per_row } => 8u16.div_ceil(per_row),
        }
    }
}

/// The knob layout for an area: rings where they fit with a picture still
/// above them, words where they do not.
fn knobs_for(area: Rect) -> Knobs {
    let slot = area.width / 8;
    for size in [KnobSize::Large, KnobSize::Small] {
        let (w, h) = size.cells();
        // Title, page row, readout, the rings and a picture worth having.
        if slot > w && area.height >= 3 + h + 1 + PICTURE_MIN_ROWS {
            return Knobs::Rings(size);
        }
    }
    Knobs::Words { per_row: if area.width >= 60 { 4 } else { 2 } }
}

/// [`draw`] for a test, which has no mouse to keep a map for.
#[cfg(test)]
pub(crate) fn render(buf: &mut Buffer, area: Rect, face: &Face, focused: bool) {
    draw(buf, area, face, focused, &mut HitMap::default(), &Control::Inst);
}

/// Draw a face into `area`, each knob a place a click picks and a drag
/// turns — knob `i` of the page is the control `control(i)` — and each
/// page a place a click turns to.
pub(crate) fn draw(buf: &mut Buffer, area: Rect, face: &Face, focused: bool, hits: &mut HitMap, control: &dyn Fn(usize) -> Control) {
    if area.width < 8 || area.height < 3 {
        return;
    }
    let knobs = knobs_for(area);
    // Title, and where the page is among the pages: a dot a page while they
    // are few, `3/25` once there are more than a row of dots can say.
    let where_ = if face.pages.len() > MOST_DOTS { format!("{}/{}", face.page + 1, face.pages.len()) } else { String::new() };
    let marks_w = if where_.is_empty() { face.pages.len() * 2 } else { where_.len() + 1 };
    let title_room = usize::from(area.width).saturating_sub(marks_w + 2);
    put_str(buf, area.x, area.y, &phosphor_app::state::elide_right(&face.title, title_room), theme::bright().add_modifier(Modifier::BOLD));
    let marks_x = area.right().saturating_sub(marks_w as u16);
    if !where_.is_empty() {
        put_str(buf, marks_x, area.y, &where_, Style::default().fg(theme::glow().accent).bg(theme::bg_val()));
    } else if face.pages.len() > 1 {
        for i in 0..face.pages.len() {
            let here = i == face.page;
            let x = marks_x + i as u16 * 2;
            put_char(
                buf,
                x,
                area.y,
                if here { '\u{25CF}' } else { '\u{25CB}' },
                Style::default().fg(if here { theme::glow().accent } else { theme::dim_val() }).bg(theme::bg_val()),
            );
            hits.add(Rect::new(x, area.y, 1, 1).intersection(area), Target::Page(i));
        }
    }
    let readout_y = area.bottom() - 1;
    let knobs_y = readout_y.saturating_sub(knobs.rows());
    let pages_y = knobs_y.saturating_sub(1);
    let picture = Rect { x: area.x, y: area.y + 1, width: area.width, height: pages_y.saturating_sub(area.y + 1) };
    if picture.height >= PICTURE_MIN_ROWS {
        (face.picture)(buf, picture, hits);
    }
    if pages_y > area.y {
        page_row(buf, Rect { y: pages_y, height: 1, ..area }, &face.pages, face.page, hits);
    }
    let knobs_area = Rect { y: knobs_y, height: knobs.rows(), ..area };
    let spots = match knobs {
        Knobs::Rings(size) => rings(buf, knobs_area, face, size, focused),
        Knobs::Words { per_row } => words(buf, knobs_area, face, per_row, focused),
    };
    for (i, spot) in spots.into_iter().enumerate() {
        hits.add(spot.intersection(area), Target::Control(control(i)));
    }
    let line = crate::ui::fit_line(face.readout.clone(), usize::from(area.width));
    buf.set_line(area.x, readout_y, &line, area.width);
    crate::ui::hit::spans(hits, Rect { y: readout_y, height: 1, ..area }, &line, face.readout_controls);
}

/// `[ OSC  FILTER  ENV ]`, the page under the cursor lit; where they do not
/// all fit, a window of them round it with `…` either side.
pub(crate) fn page_row(buf: &mut Buffer, area: Rect, pages: &[&str], page: usize, hits: &mut HitMap) {
    let bracket = Style::default().fg(theme::glow().accent).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
    // Each page is ` NAME ` and the gap before it; the brackets and the two
    // `…` marks round them.
    let width = |list: &[&str]| list.iter().map(|p| p.chars().count() + 3).sum::<usize>() + 6;
    let room = usize::from(area.width);
    let (mut from, mut to) = (page.min(pages.len().saturating_sub(1)), (page + 1).min(pages.len()));
    // Grow the window outward from the page under the cursor while it fits.
    loop {
        let mut grew = false;
        if to < pages.len() && width(&pages[from..=to]) <= room {
            to += 1;
            grew = true;
        }
        if from > 0 && width(&pages[from - 1..to]) <= room {
            from -= 1;
            grew = true;
        }
        if !grew {
            break;
        }
    }
    let mut x = put_str(buf, area.x, area.y, "[", bracket);
    if from > 0 {
        x = put_str(buf, x, area.y, "\u{2026}", theme::dim());
    }
    let mut lit = None;
    for (i, name) in pages.iter().enumerate().take(to).skip(from) {
        let style = if i == page {
            Style::default().fg(theme::bg_val()).bg(theme::highlight_val()).add_modifier(Modifier::BOLD)
        } else {
            theme::muted()
        };
        let start = x + 1;
        x = put_str(buf, start, area.y, &format!(" {name} "), style);
        if i == page {
            lit = Some((start, x));
        }
        hits.add(Rect::new(start, area.y, x - start, 1).intersection(area), Target::Page(i));
    }
    // In a window the page under the cursor is a rounded key, a little
    // wider than its cells so their square corners are under it.
    if let Some((start, end)) = lit {
        crate::pixels::add(buf, Rect { height: 1, ..area }, crate::pixels::Takes::Nothing, |pen| {
            use crate::pixels::{Ink, Shape};
            let at = [f32::from(start) - 0.4, f32::from(area.y) - 0.1, f32::from(end) + 0.4, f32::from(area.y) + 1.1];
            let c = theme::highlight_val();
            pen.shape(Shape::Glow { at, soft: 6.0, ink: Ink::faded(c, 60) });
            pen.shape(Shape::Shade { at, round: 7.0, top: Ink::solid(theme::lighten(c, 16)), bottom: Ink::solid(c) });
        });
    }
    if to < pages.len() {
        x = put_str(buf, x + 1, area.y, "\u{2026}", theme::dim());
    }
    put_str(buf, x + 1, area.y, "]", bracket);
}

/// The style a knob's words take.
fn word_style(face: &Face, i: usize, focused: bool) -> Style {
    let knob = &face.knobs[i];
    if face.selected == Some(i) && focused {
        Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)
    } else if !knob.live {
        theme::dim()
    } else {
        theme::normal()
    }
}

/// Where each of a page's knobs was drawn, for the hit map; a knob not
/// drawn has no room.
type Spots = [Rect; 8];

/// Eight slots across, a ring in each with its value in the gap and its name
/// under it.
fn rings(buf: &mut Buffer, area: Rect, face: &Face, size: KnobSize, focused: bool) -> Spots {
    let slot = area.width / 8;
    let (w, h) = size.cells();
    let mut spots = Spots::default();
    for (i, k) in face.knobs.iter().enumerate().take(8) {
        let sx = area.x + i as u16 * slot;
        spots[i] = Rect { x: sx, width: slot.saturating_sub(1), ..area };
        let here = face.selected == Some(i) && focused;
        if here {
            crate::pixels::light(Rect { x: sx, width: slot.saturating_sub(1), ..area }.intersection(area), crate::pixels::FOCUS);
            for y in area.y..area.bottom() {
                for x in sx..sx + slot.saturating_sub(1) {
                    if buf.area.contains((x, y).into()) {
                        buf[(x, y)].set_bg(lighten(theme::bg_val(), 6));
                    }
                }
            }
        }
        let lit = if here {
            theme::glow().knob_lit
        } else if k.live {
            face.ink
        } else {
            theme::dim_val()
        };
        let text = crate::ui::params::fit_reading(&k.text, usize::from(w));
        knob(buf, sx + (slot - w) / 2, area.y, &Ring { value: k.value, bipolar: k.bipolar, lit, text: &text, size, swing: k.swing });
        let name = phosphor_app::state::elide_right(&k.name, usize::from(slot.saturating_sub(1)));
        let nx = sx + (slot.saturating_sub(name.chars().count() as u16)) / 2;
        let bg = buf[(nx.min(area.right() - 1), area.y + h)].bg;
        put_str(buf, nx, area.y + h, &name, word_style(face, i, focused).bg(bg));
    }
    spots
}

/// No room for rings: each knob as `name value`, `per_row` to a row, the
/// selected one lit.
fn words(buf: &mut Buffer, area: Rect, face: &Face, per_row: u16, focused: bool) -> Spots {
    let cell = area.width / per_row;
    let mut spots = Spots::default();
    for (i, k) in face.knobs.iter().enumerate().take(8) {
        let (col, row) = (i as u16 % per_row, i as u16 / per_row);
        let (x, y) = (area.x + col * cell, area.y + row);
        if y >= area.bottom() {
            break;
        }
        spots[i] = Rect::new(x, y, cell.saturating_sub(1), 1);
        let here = face.selected == Some(i) && focused;
        let style = if here {
            crate::pixels::light(spots[i], crate::pixels::FOCUS);
            Style::default().fg(theme::bg_val()).bg(theme::glow().accent).add_modifier(Modifier::BOLD)
        } else {
            word_style(face, i, focused)
        };
        let room = usize::from(cell.saturating_sub(1));
        let value = crate::ui::params::fit_reading(&k.text, room.saturating_sub(4).max(3));
        let name = phosphor_app::state::elide_right(&k.name, room.saturating_sub(value.chars().count() + 1));
        let text = format!("{name:<w$} {value}", w = room.saturating_sub(value.chars().count() + 1));
        put_str(buf, x, y, &phosphor_app::state::elide_right(&text, room), style);
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face<'a>(picture: &'a dyn Fn(&mut Buffer, Rect, &mut HitMap)) -> Face<'a> {
        Face {
            title: "Juno-60 \u{00b7} STRINGS".into(),
            pages: vec!["PATCH", "LFO", "DCO", "FILTER", "AMP", "ENV", "CHORUS"],
            page: 3,
            knobs: (0..7)
                .map(|i| FaceKnob {
                    name: format!("knob {i}"),
                    value: i as f32 / 7.0,
                    bipolar: false,
                    text: format!("{}%", i * 10),
                    live: true,
                    swing: None,
                })
                .collect(),
            selected: Some(1),
            readout: Line::from("res 62%"),
            ink: Color::Rgb(90, 160, 170),
            picture,
            readout_controls: &[],
        }
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Big, middling, small and silly sizes all draw without a panic, every
    /// size keeps the selected knob's words, and the picture is drawn only
    /// where there is room for one.
    #[test]
    fn every_size_keeps_the_knobs() {
        for (w, h) in [(136, 20), (100, 14), (35, 8), (60, 7), (20, 4), (8, 3), (7, 2), (0, 0)] {
            let drew = std::cell::Cell::new(false);
            let picture = |_: &mut Buffer, _: Rect, _: &mut HitMap| drew.set(true);
            let f = face(&picture);
            let mut buf = Buffer::empty(Rect::new(0, 0, w.max(1), h.max(1)));
            render(&mut buf, Rect::new(0, 0, w, h), &f, true);
            // Title, page row, two rows of four knobs or four of two, and
            // the readout: the least a face needs to show all of itself.
            if w >= 20 && h >= 7 {
                let t = text(&buf);
                assert!(t.contains("FILTER"), "{w}x{h} lost the page row:\n{t}");
                assert!(t.contains("10%"), "{w}x{h} lost the selected knob's value:\n{t}");
            }
            if h <= 8 {
                assert!(!drew.get(), "{w}x{h} squeezed a picture in");
            }
        }
    }

    /// A long list of pages shows a window round the one under the cursor.
    #[test]
    fn many_pages_window_round_the_cursor() {
        let picture = |_: &mut Buffer, _: Rect, _: &mut HitMap| {};
        let mut f = face(&picture);
        f.pages = vec!["ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN"];
        f.page = 8;
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        render(&mut buf, Rect::new(0, 0, 30, 12), &f, true);
        let t = text(&buf);
        assert!(t.contains("NINE"), "{t}");
        assert!(t.contains('\u{2026}'), "{t}");
        // The window stops short of the edge, so the row is closed.
        assert!(t.lines().any(|l| l.starts_with('[') && l.trim_end().ends_with(']')), "the page row runs off the edge:\n{t}");
    }
}
