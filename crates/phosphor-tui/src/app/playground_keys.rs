//! App methods: the playground's keys.
//!
//! The house grammar: h/j/k/l walk the circles, j off the bottom row onto
//! the mixer strip and k back; Enter launches; Esc backs out — the add
//! list, then the strip, then the screen. `a` adds, `d` deletes (asking),
//! `n` names, `y`/`p` copy, `u`/Ctrl+R undo through the global keys. The
//! rest are the decks': `e` the cue, `x` stop (`X` both), `m` the mix,
//! `1`/`2` the decks' cue switches, `q` the quantum, `[`/`]` the mix's
//! length, `o` once, `{`/`}` a tempo halved or doubled — the keys an audio
//! clip's tempo takes too.
//!
//! Space still opens the menu (Space Space plays the song), and `+`/`-`
//! still ride the tempo: those fall through. Every other key is the
//! screen's, so nothing typed here reaches the song's panes behind it.

use super::*;
use super::arrows::{capital, Arrows};
use phosphor_app::playground::decks::Deck;
use phosphor_app::playground::screen::Focus;

impl App {
    /// A key while the playground is up. Answers whether it was taken.
    pub(crate) fn handle_playground_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        if !self.nav.playground_screen.open {
            return false;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL)
            || matches!(key.code, KeyCode::Char(' ' | '+' | '-' | '\''))
        {
            return false;
        }
        if self.nav.playground_screen.adding.is_some() {
            self.add_list_key(key.code);
            return true;
        }
        // A deck's cue switch, by the key its strip and the hints name.
        let deck = Deck::BOTH.into_iter().find(|&d| key.code == KeyCode::Char(crate::ui::playground::deck_key(d)));
        if let Some(deck) = deck {
            self.cue_deck(deck);
            return true;
        }
        let count = self.nav.playground.slots.len();
        let key = capital(key, Arrows::Across);
        let on_mixer = self.nav.playground_screen.focus == Focus::Mixer;
        let cursor = self.playground_cursor();
        let step = |app: &mut Self, dx: i32, dy: i32| app.nav.playground_screen.step(dx, dy, count);
        match key.code {
            // The mixer strip's own.
            KeyCode::Char('h') | KeyCode::Left if on_mixer => self.nudge_crossfader(-1),
            KeyCode::Char('l') | KeyCode::Right if on_mixer => self.nudge_crossfader(1),
            KeyCode::Char('H') if on_mixer => self.put_crossfader(0.0),
            KeyCode::Char('L') if on_mixer => self.put_crossfader(1.0),
            KeyCode::Enter if on_mixer => self.toggle_mix(),
            KeyCode::Esc if on_mixer => step(self, 0, -1),
            // The circles'.
            KeyCode::Char('h') | KeyCode::Left => step(self, -1, 0),
            KeyCode::Char('l') | KeyCode::Right => step(self, 1, 0),
            KeyCode::Char('j') | KeyCode::Down => step(self, 0, 1),
            KeyCode::Char('k') | KeyCode::Up => step(self, 0, -1),
            KeyCode::Enter => match cursor {
                Some(index) => self.launch_circle(index),
                None => self.open_add_list(),
            },
            KeyCode::Esc => self.close_playground(),
            KeyCode::Char('a') => self.open_add_list(),
            KeyCode::Char('p') => self.paste_circle(),
            KeyCode::Char('X') => self.stop_decks(),
            KeyCode::Char('m') => self.toggle_mix(),
            KeyCode::Char('q') => self.step_launch_quantum(true),
            KeyCode::Char('Q') => self.step_launch_quantum(false),
            KeyCode::Char(']') => self.step_mix_length(true),
            KeyCode::Char('[') => self.step_mix_length(false),
            KeyCode::Char(c) => match (c, cursor) {
                ('e', Some(i)) => self.cue_circle(i),
                ('x', Some(i)) => self.stop_circle(i),
                ('d', Some(i)) => self.ask_delete_circle(i),
                ('n', Some(i)) => self.ask_circle_name(i),
                ('y', Some(i)) => self.copy_circle(i),
                ('o', Some(i)) => self.toggle_circle_once(i),
                ('}', Some(i)) => self.scale_circle_bpm(i, 2.0),
                ('{', Some(i)) => self.scale_circle_bpm(i, 0.5),
                ('e' | 'x' | 'd' | 'n' | 'y' | 'o' | '{' | '}', None) => {
                    self.flash("no circle here \u{b7} a adds one");
                }
                _ => {}
            },
            _ => {}
        }
        true
    }

    /// A key on the add list: j/k walk it, Enter chooses, Esc puts it away.
    fn add_list_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.nav.playground_screen.step_add(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.playground_screen.step_add(-1),
            KeyCode::Enter => {
                let at = self.nav.playground_screen.adding.as_ref().map_or(0, |(_, at)| *at);
                self.choose_add_row(at);
            }
            KeyCode::Esc => self.nav.playground_screen.adding = None,
            _ => {}
        }
    }
}
