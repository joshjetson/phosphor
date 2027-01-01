//! The organ's face: its drawbars as the console has them, a page a set.
//!
//! A bar grows down as it is pulled out, eight rows for positions 1 to 8,
//! coloured as on the instrument — brown for the two sub-harmonics, white
//! for the octaves, black for the rest — with its footage over it and its
//! number under it. Beside the bars, while there is room, the other sets
//! as organists write them (`88 8000 000`) and the tablets in words; on the
//! smallest screens the numbers alone. The PATCH page is that whole
//! console in words; SWITCHES is every switch and knob as `name value`.
//!
//! Everything drawn is a place the mouse can use: a bar's cells pull it to
//! that position and its footage pushes it in; a switch is a control as on
//! any face; the page row turns pages.

use phosphor_app::device::organ::{OrganPage, SWITCHES};
use phosphor_dsp::organ::{self, Set};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::face::page_row;
use crate::theme;
use crate::ui::hit::{Control, HitMap, Target};
use crate::ui::kit::{put_char, put_str};

/// What the face is drawn from.
pub(crate) struct Organ<'a> {
    pub title: String,
    pub params: &'a [f32],
    pub cursor: usize,
    pub focused: bool,
    /// A control's name and its reading, as the panel words them.
    pub name: &'a dyn Fn(usize) -> String,
    pub reading: &'a dyn Fn(usize) -> String,
}

/// The fewest rows a bar is drawn in; under this the set is its numbers.
const BAR_ROWS_MIN: u16 = 2;
/// Positions on a bar, and so the most rows one takes.
const POSITIONS: u16 = 8;
/// The room the words beside the bars want.
const SIDE_W: u16 = 30;

/// Draw the face into `area`.
pub(crate) fn draw(buf: &mut Buffer, area: Rect, organ: &Organ, hits: &mut HitMap) {
    if area.width < 16 || area.height < 4 {
        return;
    }
    let page = OrganPage::of(organ.cursor);
    let x = area.x;
    let room = usize::from(area.width);
    put_str(buf, x, area.y, &phosphor_app::state::elide_right(&organ.title, room), theme::bright().add_modifier(Modifier::BOLD));
    if let OrganPage::Bars(set) = page {
        let registration = format!("{}  {}", set.name(), set.registration(organ.params));
        let at = area.right().saturating_sub(registration.chars().count() as u16);
        if at > x + organ.title.chars().count() as u16 + 1 {
            put_str(buf, at, area.y, &registration, Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD));
        }
    }
    let names: Vec<&str> = OrganPage::ALL.iter().map(|p| p.name()).collect();
    page_row(buf, Rect { y: area.y + 1, height: 1, ..area }, &names, page.index(), hits);
    let body = Rect { y: area.y + 2, height: area.height.saturating_sub(3), ..area };
    match page {
        OrganPage::Bars(set) => bars_page(buf, body, organ, set, hits),
        OrganPage::Patch => console_words(buf, body, organ.params, None),
        OrganPage::Switches => switches(buf, body, organ, hits),
    }
    if page == OrganPage::Patch {
        hits.add(Rect { y: area.y, height: 1, ..area }, Target::Control(Control::Inst(organ.cursor)));
    }
    readout(buf, Rect { y: area.bottom() - 1, height: 1, ..area }, organ, page);
}

/// A bar page: the set's bars, and the rest of the console beside them.
fn bars_page(buf: &mut Buffer, area: Rect, organ: &Organ, set: Set, hits: &mut HitMap) {
    let col_w = if area.width >= set.bars() as u16 * 4 + SIDE_W { 4 } else { 3 };
    let bars_w = set.bars() as u16 * col_w;
    let selected = organ.cursor.checked_sub(set.first()).filter(|&i| i < set.bars());
    bars(buf, Rect { width: bars_w.min(area.width), ..area }, organ.params, set, selected, organ.focused, Some(hits));
    let side = Rect { x: area.x + bars_w + 2, width: area.width.saturating_sub(bars_w + 2), ..area };
    if side.width >= 20 {
        console_words(buf, side, organ.params, Some(set));
    }
}

/// The colour of bar `bar` of a manual's set.
fn bar_color(set: Set, bar: usize) -> Color {
    match (set, bar) {
        (Set::Pedal, _) | (_, 0 | 1) => theme::drawbar_brown(),
        (_, 2 | 3 | 5 | 8) => theme::drawbar_white(),
        _ => theme::drawbar_black(),
    }
}

/// A set's bars in `area`: footages on the top row, the bars growing down
/// under them, each bar's number on the bottom row. `selected` is lit while
/// the face has the keys; a bar the percussion has taken is drawn as
/// silent. With `hits`, each cell is a place a click pulls the bar to.
pub(crate) fn bars(buf: &mut Buffer, area: Rect, params: &[f32], set: Set, selected: Option<usize>, lit: bool, mut hits: Option<&mut HitMap>) {
    let col_w = (area.width / set.bars() as u16).min(4);
    let rows = area.height.saturating_sub(2).min(POSITIONS);
    if col_w < 2 || rows < BAR_ROWS_MIN {
        put_str(buf, area.x, area.y, &set.registration(params), theme::bright());
        return;
    }
    let bar_w = col_w - 1;
    let silenced = set.silenced(params);
    for (bar, position) in set.positions(params).into_iter().enumerate() {
        let x = area.x + bar as u16 * col_w;
        let here = selected == Some(bar) && lit;
        let silent = silenced == Some(bar);
        let color = if here { theme::glow().accent } else if silent { theme::dim_val() } else { bar_color(set, bar) };
        let label = Style::default().fg(if here { theme::glow().accent } else { theme::normal_val() });
        let label = if here { label.add_modifier(Modifier::BOLD) } else { label };
        // In a three-cell column the foot mark goes, so neighbours keep a
        // gap: `16 5⅓ 8` rather than `16'5⅓'8'`.
        let footage = set.footages()[bar];
        put_str(buf, x, area.y, if col_w < 4 { footage.trim_end_matches('\'') } else { footage }, label);
        let param = set.first() + bar;
        if let Some(hits) = hits.as_deref_mut() {
            hits.add(Rect::new(x, area.y, bar_w, 1), Target::Drawbar { param, level: 0 });
        }
        for row in 0..rows {
            // Each row stands for an eighth of the bar's travel, or more
            // where there are fewer rows than positions.
            let full = f64::from(row + 1) * f64::from(POSITIONS) / f64::from(rows);
            let start = f64::from(row) * f64::from(POSITIONS) / f64::from(rows);
            let glyph = if position >= full - 1.0e-6 {
                '\u{2588}'
            } else if position > start + 1.0e-6 {
                '\u{2580}'
            } else {
                '\u{2591}'
            };
            let style = if glyph == '\u{2591}' { theme::dim() } else { Style::default().fg(color) };
            let y = area.y + 1 + row;
            for dx in 0..bar_w {
                put_char(buf, x + dx, y, if silent && glyph != '\u{2591}' { '\u{00b7}' } else { glyph }, style);
            }
            if let Some(hits) = hits.as_deref_mut() {
                hits.add(Rect::new(x, y, bar_w, 1), Target::Drawbar { param, level: full.round() as u8 });
            }
        }
        let number = if silent { "\u{00d7}".to_string() } else if (position - position.round()).abs() < 0.05 { format!("{position:.0}") } else { format!("{position:.1}") };
        put_str(buf, x, area.y + 1 + rows, &number, label);
    }
    let slots = Rect { y: area.y + 1, height: rows, width: col_w * set.bars() as u16, ..area };
    crate::pixels::add(buf, slots, crate::pixels::Takes::Ink, |pen| {
        drawbar_pictures(pen, slots, params, set, (col_w, bar_w), |bar| {
            let here = selected == Some(bar) && lit;
            if here { theme::glow().accent } else if silenced == Some(bar) { theme::dim_val() } else { bar_color(set, bar) }
        });
    });
}

/// The bars in full resolution, for a window: each slot a dark channel
/// under a rail, the bar pulled down it to exactly where it stands, shaded
/// as a rounded stick, with a wider grip at its end — the colours and
/// places the cells were drawn from.
fn drawbar_pictures(pen: &mut crate::pixels::Pen, slots: Rect, params: &[f32], set: Set, (col_w, bar_w): (u16, u16), colour: impl Fn(usize) -> Color) {
    use crate::pixels::{Ink, Shape};
    use crate::ui::kit::pictures::smooth::plain_ground;
    plain_ground(pen, slots);
    let bg = theme::bg_val();
    let (top, tall) = (f32::from(slots.y), f32::from(slots.height));
    let rail = Ink::solid(theme::lighten(bg, 22));
    for (bar, position) in set.positions(params).into_iter().enumerate() {
        let x = f32::from(slots.x + bar as u16 * col_w);
        let (left, right) = (x + 0.15, x + f32::from(bar_w) - 0.15);
        pen.shape(Shape::Box { at: [left, top, right, top + tall], inset: 0.0, round: 3.0, hollow: 0.0, ink: Ink::solid(theme::lighten(bg, 6)) });
        let reach = top + (position as f32 / f32::from(POSITIONS)) * tall;
        let c = colour(bar);
        if reach > top + 0.05 {
            let stick = [left + 0.2, top, right - 0.2, reach];
            pen.shape(Shape::Shade { at: stick, round: 2.0, top: Ink::solid(theme::dim_color(c, 70)), bottom: Ink::solid(c) });
        }
        // The grip: a little wider than the stick, at its end.
        let grip = [left, (reach - 0.55).max(top), right, reach.max(top + 0.55)];
        pen.shape(Shape::Shade { at: grip, round: 3.0, top: Ink::solid(theme::lighten(c, 18)), bottom: Ink::solid(theme::dim_color(c, 80)) });
        let mid = (grip[1] + grip[3]) / 2.0;
        pen.shape(Shape::Line { at: [left + 0.3, mid, right - 0.3, mid], width: 1.0, ink: Ink::faded(bg, 120) });
    }
    pen.shape(Shape::Line { at: [f32::from(slots.x), top, f32::from(slots.right()), top], width: 2.0, ink: rail });
}

/// The console in words: each set's registration — the set a manual is
/// playing marked — then the tablets and the Leslie. `showing` is the set
/// drawn as bars beside, left out here.
fn console_words(buf: &mut Buffer, area: Rect, params: &[f32], showing: Option<Set>) {
    let mut lines: Vec<(String, Style)> = Set::ALL
        .into_iter()
        .filter(|set| Some(*set) != showing)
        .map(|set| {
            let playing = if set.in_use(params) && set != Set::Pedal { " \u{25c0}" } else { "" };
            let style = if set.in_use(params) { theme::bright() } else { theme::muted() };
            (format!("{:<9}{}{playing}", set.name(), set.registration(params)), style)
        })
        .collect();
    let label = |index: usize| organ::discrete_label(index, params.get(index).copied().unwrap_or(0.0)).unwrap_or("");
    let on = |index: usize| label(index) == "on";
    let perc = if on(organ::P_PERC) {
        let lost = if Set::UpperB.silenced(params).is_some() { " \u{00b7} 1' off" } else { "" };
        format!("PERC   on \u{00b7} {} \u{00b7} {} \u{00b7} {}{lost}", label(organ::P_PERC_SOFT), label(organ::P_PERC_FAST), label(organ::P_PERC_THIRD))
    } else {
        "PERC   off".to_string()
    };
    lines.push((perc, theme::normal()));
    lines.push((
        format!("VIB    {} \u{00b7} upper {} \u{00b7} lower {}", label(organ::P_VIBRATO), label(organ::P_VIB_UPPER), label(organ::P_VIB_LOWER)),
        theme::normal(),
    ));
    lines.push((format!("LESLIE {}  (t)", label(organ::P_LESLIE)), theme::normal()));
    for (row, (text, style)) in lines.into_iter().enumerate().take(usize::from(area.height)) {
        put_str(buf, area.x, area.y + row as u16, &phosphor_app::state::elide_right(&text, usize::from(area.width)), style);
    }
}

/// The narrowest a switch's cell is drawn: `sus ped leslie` whole.
const SWITCH_CELL_MIN: u16 = 16;

/// SWITCHES: every switch and knob as `name value`, in columns down the
/// page, the cursor's lit. Where the columns do not all fit at a readable
/// width, as many as do are shown, the cursor's among them, and the rest
/// scroll in as the cursor reaches them.
fn switches(buf: &mut Buffer, area: Rect, organ: &Organ, hits: &mut HitMap) {
    let count = SWITCHES.clone().count() as u16;
    let rows = area.height.max(1);
    let columns = count.div_ceil(rows);
    let shown = (area.width / SWITCH_CELL_MIN).clamp(1, columns.max(1));
    let cell = (area.width / shown).min(24);
    let cursor_column = organ.cursor.checked_sub(*SWITCHES.start()).map_or(0, |k| k as u16 / rows);
    let first = cursor_column.min(columns.saturating_sub(1)).saturating_sub(shown - 1);
    for (k, index) in SWITCHES.enumerate() {
        let (col, row) = (k as u16 / rows, k as u16 % rows);
        let Some(col) = col.checked_sub(first) else { continue };
        let rect = Rect::new(area.x + col * cell, area.y + row, cell.saturating_sub(1), 1);
        if rect.right() > area.right() {
            break;
        }
        let here = index == organ.cursor && organ.focused;
        let style = if here {
            Style::default().fg(theme::bg_val()).bg(theme::glow().accent).add_modifier(Modifier::BOLD)
        } else {
            theme::normal()
        };
        let room = usize::from(rect.width);
        let reading = (organ.reading)(index);
        let name = phosphor_app::state::elide_right(&(organ.name)(index), room.saturating_sub(reading.chars().count() + 1));
        let text = format!("{name:<w$} {reading}", w = room.saturating_sub(reading.chars().count() + 1));
        put_str(buf, rect.x, rect.y, &phosphor_app::state::elide_right(&text, room), style);
        hits.add(rect, Target::Control(Control::Inst(index)));
    }
}

/// The bottom line: the control under the cursor in full, and what the
/// keys do here.
fn readout(buf: &mut Buffer, area: Rect, organ: &Organ, page: OrganPage) {
    let what = format!(" {} {}", (organ.name)(organ.cursor), (organ.reading)(organ.cursor));
    let keys = match page {
        OrganPage::Bars(_) => "  \u{00b7} h/l bar \u{00b7} j/k out/in \u{00b7} 0-8 dial",
        _ => "  \u{00b7} j/k control \u{00b7} h/l turn",
    };
    let x = put_str(buf, area.x, area.y, &what, theme::amber_bright().add_modifier(Modifier::BOLD));
    if x < area.right() {
        let room = usize::from(area.right() - x);
        put_str(buf, x, area.y, &phosphor_app::state::elide_right(keys, room), theme::dim());
    }
}
