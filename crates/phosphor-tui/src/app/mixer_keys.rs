//! App methods: the mixer's keys.
//!
//! The house grammar on a console: h/l walk the strips (H/L a page), j/k
//! the controls down a strip, Enter holds a knob or a fader — then h/j turn
//! it down and k/l up, the capitals a stride — and throws a switch; Esc
//! lets go, then leaves. Backspace (or Delete) puts the control back where
//! a new strip has it. `m` `s` `r` mute, solo and arm the strip, `e` throws
//! its EQ in or out, `n` names it, `y`/`p` copy its EQ onto another strip;
//! any other letter says which keys do something here.
//!
//! Space still opens the menu, `+`/`-` still ride the tempo, `M` teaches a
//! controller the control under the cursor and `u`/Ctrl+R undo: those fall
//! through to the global keys. Every other key is the mixer's, so nothing
//! typed here reaches the song's panes behind it.

use super::arrows::{capital, Arrows};
use super::*;

impl App {
    /// A key while the mixer is up. Answers whether it was taken.
    pub(crate) fn handle_mixer_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        if !self.nav.mixer.open {
            return false;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) || matches!(key.code, KeyCode::Char(' ' | '+' | '-' | 'M' | '~')) {
            return false;
        }
        let key = capital(capital(key, Arrows::Across), Arrows::UpDown);
        if self.nav.mixer.held && self.held_mix_key(key.code) {
            return true;
        }
        // Any other key lets go first, and is then what it always is.
        self.nav.mixer.held = false;
        let page = self.nav.mixer.fit.max(1) as i32;
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => self.nav.step_mix_strip(-1),
            KeyCode::Char('l') | KeyCode::Right => self.nav.step_mix_strip(1),
            KeyCode::Char('H') => self.nav.step_mix_strip(-page),
            KeyCode::Char('L') => self.nav.step_mix_strip(page),
            KeyCode::Char('j') | KeyCode::Down => self.nav.step_mix_control(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.step_mix_control(-1),
            KeyCode::Enter => self.mix_enter(),
            KeyCode::Backspace | KeyCode::Delete => self.reset_mix(),
            KeyCode::Esc => self.close_mixer(),
            KeyCode::Char('m') => self.nav.toggle_mute(),
            KeyCode::Char('s') => self.solo_key(),
            KeyCode::Char('r') => self.arm_key(),
            KeyCode::Char('e') => self.throw_mix_switch(phosphor_app::state::mixer_view::MixControl::EqIn),
            KeyCode::Char('y') => self.copy_eq(),
            KeyCode::Char('p') => self.paste_eq(),
            KeyCode::Char('n') => self.rename_key(),
            // A letter that means nothing here says what does, rather than
            // nothing at all.
            KeyCode::Char(c) if c.is_ascii_alphanumeric() => {
                self.flash("mixer \u{00b7} hl jk enter \u{232b} m s r e n y p \u{00b7} spc h help");
            }
            _ => {}
        }
        true
    }

    /// A key while a knob or a fader is held: answers whether it was one of
    /// the hold's own.
    fn held_mix_key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('h' | 'j') | KeyCode::Left | KeyCode::Down => self.turn_mix(-1, false),
            KeyCode::Char('k' | 'l') | KeyCode::Up | KeyCode::Right => self.turn_mix(1, false),
            KeyCode::Char('H' | 'J') => self.turn_mix(-1, true),
            KeyCode::Char('K' | 'L') => self.turn_mix(1, true),
            KeyCode::Backspace | KeyCode::Delete => self.reset_mix(),
            KeyCode::Enter | KeyCode::Esc => self.nav.mixer.held = false,
            _ => return false,
        }
        true
    }
}
