//! The pieces a sheet over the screen is built from: the veil that dims
//! what is behind it, and the sentence row that spells out, in words, what
//! the item under the cursor does.
//!
//! The Space menu and the add-instrument browser are both sheets. The
//! screen behind one stays in sight, dimmed, so the player keeps their place
//! in the song; and both end on one line that says in full what Enter is
//! about to do, so a short label never has to carry the whole meaning.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::put_str;
use crate::theme::{self, blend, lighten};

/// How far the veil sinks the screen behind a sheet into the background,
/// in percent: far enough that the sheet is plainly in front, not so far
/// that the song behind it is lost.
const VEIL_PCT: u16 = 72;

/// Sink everything already drawn in `area` toward the background: ink and
/// fill both, so a lit clip reads as a shadow of itself.
pub(crate) fn veil(buf: &mut Buffer, area: Rect) {
    let bg = theme::bg_val();
    let area = area.intersection(buf.area);
    // A window's pictures under the veil go with it: what shows is the
    // sunk cells.
    crate::pixels::cover(area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            let fg = cell.fg;
            let under = cell.bg;
            cell.set_fg(sink(fg, bg));
            cell.set_bg(sink(under, bg));
            cell.modifier.remove(Modifier::BOLD);
        }
    }
}

/// One colour sunk into the background. Anything that is not an RGB colour
/// — the terminal's own default — is the background already.
fn sink(c: Color, bg: Color) -> Color {
    match c {
        Color::Rgb(..) => blend(c, bg, VEIL_PCT),
        _ => bg,
    }
}

/// The sentence row: a key in the accent, then what it does, on a band a
/// shade lighter than the sheet so it reads as the sheet's last word. Cut
/// text ends in `…`, so a cut sentence says it was cut.
pub(crate) fn sentence(buf: &mut Buffer, area: Rect, key: &str, text: &str) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    let band = lighten(theme::bg_val(), 8);
    let fill = Style::default().bg(band);
    for x in area.left()..area.right() {
        buf[(x, area.y)].set_char(' ').set_style(fill);
    }
    let key_w = key.chars().count() as u16;
    put_str(buf, area.x + 1, area.y, key, Style::default().fg(theme::glow().accent).bg(band).add_modifier(Modifier::BOLD));
    let room = usize::from(area.width.saturating_sub(key_w + 3));
    let said = phosphor_app::state::elide_right(text, room);
    put_str(buf, area.x + key_w + 2, area.y, &said, Style::default().fg(theme::highlight_val()).bg(band));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()
    }

    /// The veil keeps the text and sinks its colour; a cell in the
    /// terminal's own colours takes the background's.
    #[test]
    fn the_veil_sinks_colour_and_keeps_the_text() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 1));
        buf[(0, 0)].set_char('a').set_fg(Color::Rgb(255, 255, 255));
        veil(&mut buf, Rect::new(0, 0, 3, 1));
        assert_eq!(buf[(0, 0)].symbol(), "a");
        assert_ne!(buf[(0, 0)].fg, Color::Rgb(255, 255, 255));
        assert_eq!(buf[(1, 0)].bg, theme::bg_val());
        // Past the buffer's edge it draws nothing rather than panicking.
        veil(&mut buf, Rect::new(2, 0, 9, 9));
    }

    /// The sentence names its key and ends in an ellipsis where it was cut.
    #[test]
    fn a_cut_sentence_says_it_was_cut() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        sentence(&mut buf, Rect::new(0, 0, 20, 1), "enter", "adds a Juno-60 after the bass line");
        let r = row(&buf, 0);
        assert!(r.starts_with(" enter adds"), "{r}");
        assert!(r.trim_end().ends_with('\u{2026}'), "{r}");
        // Too narrow to say anything: nothing, and no panic.
        sentence(&mut buf, Rect::new(0, 0, 3, 1), "enter", "x");
    }
}
