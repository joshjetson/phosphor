//! The shared widgets: the pieces every screen of the Glow look is drawn
//! from, so that a meter, a knob or a curve looks and behaves the same in a
//! track header, an effect panel and a device page.
//!
//! * [`browser`] — the browser sheet the add and effects browsers share:
//!   its frame, its sections column and its list rows;
//! * [`choices`] — a list to choose one thing from, in place of the rows
//!   that opened it;
//! * [`plot`] — the braille canvas every curve is drawn on, and the
//!   frequency axis responses share;
//! * [`meter`] — eighth-block meters with a peak tick and a clip light, and
//!   the thin fader;
//! * [`knob`] — the knob ring;
//! * [`led`] — dot-matrix digits for the big position display;
//! * [`pictures`] — envelope, filter, compressor and LFO pictures, drawn from
//!   the sound's own arithmetic;
//! * [`flash`] — the value flash, applied once a frame to whatever changed;
//! * [`sheet`] — the veil behind a sheet over the screen, and its sentence
//!   row;
//! * [`short`] — a short line of text on the stack, for what a frame
//!   writes every time it draws.
//!
//! Widgets only draw. They take a buffer, a place and what to show, and ask
//! the theme for their colours by role; where they sit on a screen is the
//! screen's business.

pub(crate) mod browser;
pub(crate) mod choices;
pub(crate) mod flash;
pub(crate) mod knob;
pub(crate) mod led;
pub(crate) mod meter;
mod meter_px;
pub(crate) mod pictures;
pub(crate) mod short;
pub(crate) mod plot;
pub(crate) mod sheet;
pub(crate) mod slider_px;

use ratatui::buffer::Buffer;
use ratatui::style::Style;

/// One character into the buffer, clipped to it: a widget at the edge of a
/// small terminal loses cells rather than panicking.
pub(crate) fn put_char(buf: &mut Buffer, x: u16, y: u16, ch: char, style: Style) {
    if buf.area.contains((x, y).into()) {
        buf[(x, y)].set_char(ch).set_style(style);
    }
}

/// Text into the buffer, a character a cell, clipped to it. Returns the
/// column after the text.
pub(crate) fn put_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) -> u16 {
    let mut at = x;
    for ch in s.chars() {
        put_char(buf, at, y, ch, style);
        at = at.saturating_add(1);
    }
    at
}
