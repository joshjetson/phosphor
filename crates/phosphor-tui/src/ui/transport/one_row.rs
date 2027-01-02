//! The transport in one row, for a screen under 24 rows: the branding, the
//! fields, the song strip in whatever room they leave, and the position.

use super::fields::{fields, fit, line_of, register, width_of, Field, Give, Keep};
use super::super::*;
use super::super::motion::readout;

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
    // the branding, the long position, the short labels, what the song is
    // doing here, the clock, where the song is, the limiter's readout, the
    // switches, and last whatever is merely live.
    #[derive(Clone, Copy)]
    enum Mine {
        Brand,
        Position(usize),
    }
    let mut room = (true, 0); // the branding drawn, which position
    let fits = |fields: &[Field], &(brand, position): &(bool, usize)| {
        let used = if brand { BRAND_WIDTH as usize } else { 0 } + width_of(fields) + positions[position].chars().count() + 2;
        used <= usize::from(area.width)
    };
    let gives = [
        Give::Fields(Keep::Spare),
        Give::Fields(Keep::Rest),
        Give::Layout(Mine::Brand),
        Give::Layout(Mine::Position(1)),
        Give::Short,
        Give::Fields(Keep::Here),
        Give::Layout(Mine::Position(2)),
        Give::Fields(Keep::Song),
        Give::Fields(Keep::Meter),
        Give::Fields(Keep::Switch),
        Give::Fields(Keep::Live),
    ];
    fit(&mut fields, &mut room, &gives, fits, |room, give| match give {
        Mine::Brand => room.0 = false,
        Mine::Position(p) => room.1 = p,
    });
    let (brand, position) = room;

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
    // What the track under the cursor is sounding takes the room the song
    // strip would have — first, as it is what is happening now — and the
    // strip whatever is left, when that is enough to read.
    let sounding_w = readout::sounding_width(nav, strip_w);
    if sounding_w > 0 || strip_w >= STRIP_MIN {
        register(&fields, middle.x + 1, area.y, used, hits);
        frame.render_widget(Paragraph::new(line_of(fields)), Rect { x: middle.x + 1, width: used, ..middle });
        let mut x = middle.x + used + 2;
        if sounding_w > 0 {
            readout::draw_sounding(frame.buffer_mut(), Rect::new(x, area.y, sounding_w, 1), nav);
            x += sounding_w + 1;
        }
        let strip_w = (middle.right()).saturating_sub(x + 1);
        if strip_w >= STRIP_MIN {
            super::minimap::render_clickable(frame.buffer_mut(), Rect::new(x, area.y, strip_w, 1), nav, snap, hits);
        }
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
