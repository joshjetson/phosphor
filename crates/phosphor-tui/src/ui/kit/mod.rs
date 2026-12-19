//! The shared widgets: the pieces every screen of the Glow look is drawn
//! from, so that a meter, a knob or a curve looks and behaves the same in a
//! track header, an effect panel and a device page.
//!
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
//!   row.
//!
//! Widgets only draw. They take a buffer, a place and what to show, and ask
//! the theme for their colours by role; where they sit on a screen is the
//! screen's business.

pub(crate) mod flash;
pub(crate) mod plot;
pub(crate) mod sheet;

// Drawn by the main screen and the device pages as they are rebuilt; each is
// tested on its own until then.
#[allow(dead_code)]
pub(crate) mod knob;
pub(crate) mod led;
// The vertical meter waits for the device faces.
#[allow(dead_code)]
pub(crate) mod meter;
#[allow(dead_code)]
pub(crate) mod pictures;

use ratatui::buffer::Buffer;
use ratatui::style::Style;

/// One character into the buffer, clipped to it: a widget at the edge of a
/// small terminal loses cells rather than panicking.
pub(crate) fn put_char(buf: &mut Buffer, x: u16, y: u16, ch: char, style: Style) {
    if buf.area.contains((x, y).into()) {
        buf[(x, y)].set_char(ch).set_style(style);
    }
}

/// Text into the buffer, a character a cell, clipped to it.
pub(crate) fn put_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) {
    for (i, ch) in s.chars().enumerate() {
        put_char(buf, x.saturating_add(i as u16), y, ch, style);
    }
}
