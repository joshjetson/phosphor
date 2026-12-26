//! The CS-80's own keys, on its panel and on its face.
//!
//! ```text
//! on a channel page (I … or II …)
//!   o   the same control on the other channel (a held control stays held,
//!       so h/l compares the two at once)
//!   y   copy the whole channel        p   paste it onto this channel
//! ```
//!
//! Every other key is the panel's or the face's. On a global page `o`, `y`
//! and `p` say where they work instead of doing nothing.

use crossterm::event::KeyEvent;
use phosphor_dsp::cs80::{ch, channel_of, CH_STRIDE};

use super::*;

/// A channel's name as the panel prints it.
const CHANNEL_NAMES: [&str; 2] = ["I", "II"];

impl App {
    /// A key on a CS-80's panel or face. Answers whether it was one of the
    /// CS-80's own.
    pub(crate) fn cs80_keys(&mut self, key: KeyEvent) -> bool {
        if self.nav.panel().map(|view| view.instrument) != Some(InstrumentType::Cs80) {
            return false;
        }
        let here = channel_of(self.nav.clip_view.synth_param_cursor);
        match (key.code, here) {
            (KeyCode::Char('o'), Some((channel, offset))) => {
                self.nav.clip_view.synth_param_cursor = ch(1 - channel, offset);
                self.flash(format!("channel {} \u{00b7} o goes back", CHANNEL_NAMES[1 - channel]));
            }
            (KeyCode::Char('y'), Some((channel, _))) => {
                self.copy_panel_range(ch(channel, 0)..ch(channel, CH_STRIDE));
                self.copied(Cut::Never("a channel"));
                self.flash(format!("channel {} copied \u{00b7} p on a channel page pastes it", CHANNEL_NAMES[channel]));
            }
            (KeyCode::Char('p'), Some((channel, _))) => self.paste_channel(channel),
            (KeyCode::Char('o'), None) => self.flash("this page is both channels' \u{00b7} o works on an I or II page"),
            (KeyCode::Char('y' | 'p'), None) => self.flash("y and p copy a whole channel \u{00b7} [ ] to an I or II page"),
            _ => return false,
        }
        true
    }

    /// `p` on a channel page: the copied channel laid onto this one, one
    /// undo step.
    fn paste_channel(&mut self, channel: usize) {
        let Some(values) = self.panel_clip_fitting(InstrumentType::Cs80, CH_STRIDE) else {
            self.flash("nothing copied \u{00b7} y on a channel page copies it");
            return;
        };
        self.paste_panel_range(ch(channel, 0), &values);
        self.flash(format!("pasted onto channel {} \u{00b7} u undoes", CHANNEL_NAMES[channel]));
    }
}
