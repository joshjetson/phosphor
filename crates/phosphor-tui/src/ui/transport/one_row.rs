//! The transport in one row, for a screen under 24 rows: the branding, the
//! fields, the song strip in whatever room they leave, and the position.

use super::fields::{drop_from, fields, line_of, register, width_of, Field, Keep};
use super::super::*;

/// The width the branding takes, when there is room for it.
const BRAND_WIDTH: u16 = 12;

/// The least room the song strip is worth drawing in.
const STRIP_MIN: u16 = 10;

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let mut fields = fields(nav, snap, false);

    // Bar, real time through every tempo change, and bar.beat.tick in the
    // song's own bars and beats — the long form, then shorter ones for a
    // narrow terminal, the bar.beat.tick last of all.
    let map = &nav.tempo;
    let at = map.position(snap.position_ticks);
    let pos = format!("{}.{}.{:03}", at.bar + 1, at.beat + 1, at.tick_in_beat);
    let clock = super::clock(nav, snap);
    let positions = [format!("bar {} \u{00B7} {clock} \u{00B7} {pos}", at.bar + 1), format!("{clock} \u{00B7} {pos}"), pos];

    // What to give up, in order, until the bar fits: the settings at rest,
    // the branding, the long position, the meter and the song's place, the
    // clock, and last whatever is merely live.
    let mut brand = true;
    let mut position = 0;
    let fits = |fields: &[Field], brand: bool, position: usize| {
        let used = if brand { BRAND_WIDTH as usize } else { 0 } + width_of(fields) + positions[position].chars().count() + 2;
        used <= usize::from(area.width)
    };
    #[derive(Clone, Copy)]
    enum Give {
        Fields(Keep),
        Brand,
        Position(usize),
    }
    for give in [
        Give::Fields(Keep::Spare),
        Give::Fields(Keep::Rest),
        Give::Brand,
        Give::Position(1),
        Give::Fields(Keep::Meter),
        Give::Fields(Keep::Here),
        Give::Position(2),
        Give::Fields(Keep::Song),
        Give::Fields(Keep::Live),
    ] {
        if fits(&fields, brand, position) {
            break;
        }
        match give {
            Give::Fields(keep) => drop_from(&mut fields, keep),
            Give::Brand => brand = false,
            Give::Position(p) => position = p,
        }
    }

    let brand_width = if brand { BRAND_WIDTH.min(area.width) } else { 0 };
    let right_width = (positions[position].chars().count() as u16).min(area.width.saturating_sub(brand_width));
    if brand {
        let buf1_style = if nav.focused_pane == Pane::Transport { theme::amber() } else { theme::dim() };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("\u{00B9}", buf1_style), // superscript 1
                Span::styled("phosphor", theme::branding()),
            ])),
            Rect::new(area.x, area.y, brand_width, 1),
        );
    }
    let middle_w = area.width.saturating_sub(brand_width + right_width);
    let used = width_of(&fields) as u16;
    // Room to spare: the fields go left and the song strip takes the rest,
    // a space either side; no room, and the fields sit in the middle as
    // they always did.
    let strip_w = middle_w.saturating_sub(used + 3);
    let middle = Rect::new(area.x + brand_width, area.y, middle_w, 1);
    if strip_w >= STRIP_MIN {
        register(&fields, middle.x + 1, area.y, used, hits);
        frame.render_widget(Paragraph::new(line_of(fields)), Rect { x: middle.x + 1, width: used, ..middle });
        let strip = Rect::new(middle.x + used + 2, area.y, strip_w, 1);
        super::minimap::render(frame.buffer_mut(), strip, nav, snap);
    } else {
        // Centred the way the paragraph centres a line: the spare cells
        // halved, the odd one to the right.
        let left = middle.width.saturating_sub(used) / 2;
        register(&fields, middle.x + left, area.y, middle.width.saturating_sub(left), hits);
        frame.render_widget(Paragraph::new(line_of(fields)).alignment(Alignment::Center), middle);
    }
    frame.render_widget(
        Paragraph::new(Span::styled(positions[position].clone(), theme::muted())).alignment(Alignment::Right),
        Rect::new(area.right().saturating_sub(right_width), area.y, right_width, 1),
    );
}
