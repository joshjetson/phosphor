//! App methods: the playground's keys.
//!
//! The house grammar: h/j/k/l walk to the nearest circle that way, j with
//! none below onto the mixer strip and k back; `v` holds a circle to carry
//! it about the canvas (`-- MOVE --`: h/j/k/l a step, capitals four, Enter
//! puts it down, Esc back); Enter launches; Esc backs out — the add
//! list, then the strip, then the screen. `a` adds, `d` deletes (asking),
//! `n` names, `y`/`p` copy, `u`/Ctrl+R undo through the global keys. The
//! rest are the decks': `e` the cue, `x` stop (`X` both), `m` the mix,
//! `1`/`2` the decks' cue switches, `q` the quantum, `[`/`]` the mix's
//! length, `o` once, `{`/`}` a tempo halved or doubled — the keys an audio
//! clip's tempo takes too. The set's: `L` links a circle into the next one
//! picked, `t` holds its link's transition (`-- TRANSITION --`), `E`
//! rehearses it in the headphones, `g` holds its downbeat (`-- GRID --`),
//! `,` `.` and `<` `>` nudge a deck, `b` records the set. A loop's own
//! effects: Tab hands the keys to the active circle's rack (`-- LOOP FX --`,
//! see `loop_fx`) and back, `B` throws its whole chain's bypass.
//!
//! Space still opens the menu (Space Space plays the song), and `+`/`-`
//! still ride the tempo: those fall through. Every other key is the
//! screen's, so nothing typed here reaches the song's panes behind it.

use super::*;
use super::arrows::{capital, Arrows};
use phosphor_app::playground::canvas::Way;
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
        // The fx panel, while it has the keys: see `loop_fx`.
        if self.nav.loop_fx().is_some() {
            return self.loop_fx_keys(key);
        }
        // A deck's cue switch, by the key its strip and the hints name.
        let deck = Deck::BOTH.into_iter().find(|&d| key.code == KeyCode::Char(crate::ui::playground::deck_key(d)));
        if let Some(deck) = deck {
            self.cue_deck(deck);
            return true;
        }
        let key = capital(key, Arrows::Across);
        let step = |app: &mut Self, way: Way| app.nav.playground_screen.step(way, &app.nav.playground);
        if self.held_keys(key.code) || self.linking_keys(key.code, step) {
            return true;
        }
        let on_mixer = self.nav.playground_screen.focus == Focus::Mixer;
        let cursor = self.playground_cursor();
        match key.code {
            // The mixer strip's own.
            KeyCode::Char('h') | KeyCode::Left if on_mixer => self.nudge_crossfader(-1),
            KeyCode::Char('l') | KeyCode::Right if on_mixer => self.nudge_crossfader(1),
            KeyCode::Char('H') if on_mixer => self.put_crossfader(0.0),
            KeyCode::Char('L') if on_mixer => self.put_crossfader(1.0),
            KeyCode::Enter if on_mixer => self.toggle_mix(),
            KeyCode::Esc if on_mixer => step(self, Way::Up),
            // The circles'.
            KeyCode::Char('h') | KeyCode::Left => step(self, Way::Left),
            KeyCode::Char('l') | KeyCode::Right => step(self, Way::Right),
            KeyCode::Char('j') | KeyCode::Down => step(self, Way::Down),
            KeyCode::Char('k') | KeyCode::Up => step(self, Way::Up),
            KeyCode::Enter => match cursor {
                Some(index) => self.launch_circle(index),
                None => self.open_add_list(),
            },
            KeyCode::Esc => self.close_playground(),
            KeyCode::Tab => self.take_loop_fx(),
            KeyCode::Char('a') => self.open_add_list(),
            KeyCode::Char('p') => self.paste_circle(),
            KeyCode::Char('X') => self.stop_decks(),
            KeyCode::Char('m') => self.toggle_mix(),
            KeyCode::Char('q') => self.step_launch_quantum(true),
            KeyCode::Char('Q') => self.step_launch_quantum(false),
            KeyCode::Char(']') => self.step_mix_length(true),
            KeyCode::Char('[') => self.step_mix_length(false),
            KeyCode::Char('b') => self.toggle_set_recording(),
            KeyCode::Char('.') => self.nudge_deck(true, false),
            KeyCode::Char(',') => self.nudge_deck(false, false),
            KeyCode::Char('>') => self.nudge_deck(true, true),
            KeyCode::Char('<') => self.nudge_deck(false, true),
            KeyCode::Char(c) => match (c, cursor) {
                ('L', Some(i)) => self.start_link(i),
                ('v', Some(i)) => self.hold_circle_place(i),
                ('t', Some(i)) => self.hold_link(i),
                ('E', Some(i)) => self.toggle_rehearsal(i),
                ('g', Some(i)) => self.hold_downbeat(i),
                ('e', Some(i)) => self.cue_circle(i),
                ('x', Some(i)) => self.stop_circle(i),
                ('d', Some(i)) => self.ask_delete_circle(i),
                ('n', Some(i)) => self.ask_circle_name(i),
                ('y', Some(i)) => self.copy_circle(i),
                ('o', Some(i)) => self.toggle_circle_once(i),
                ('}', Some(i)) => self.scale_circle_bpm(i, 2.0),
                ('{', Some(i)) => self.scale_circle_bpm(i, 0.5),
                ('B', Some(i)) => self.toggle_circle_fx(i),
                ('e' | 'x' | 'd' | 'n' | 'y' | 'o' | '{' | '}' | 'L' | 'v' | 't' | 'E' | 'g' | 'B', None) => {
                    self.flash("no circle here \u{b7} a adds one");
                }
                _ => {}
            },
            _ => {}
        }
        true
    }

    /// A key while an edit is held open on a circle — its link's transition
    /// or its downbeat. Answers whether one is.
    fn held_keys(&mut self, code: KeyCode) -> bool {
        use phosphor_app::playground::chain::Part;
        use phosphor_app::playground::screen::Holding;
        let Some(held) = self.nav.playground_screen.held.as_ref() else { return false };
        let index = held.index;
        if held.what == Holding::Move {
            let (dx, dy) = match code {
                KeyCode::Char('h') | KeyCode::Left => (-1, 0),
                KeyCode::Char('l') | KeyCode::Right => (1, 0),
                KeyCode::Char('k') | KeyCode::Up => (0, -1),
                KeyCode::Char('j') | KeyCode::Down => (0, 1),
                KeyCode::Char('H') => (-4, 0),
                KeyCode::Char('L') => (4, 0),
                KeyCode::Char('K') => (0, -4),
                KeyCode::Char('J') => (0, 4),
                KeyCode::Enter | KeyCode::Char('v') => {
                    self.put_circle_down(true);
                    return true;
                }
                KeyCode::Esc => {
                    self.put_circle_down(false);
                    return true;
                }
                code => return !Self::plays_on(code),
            };
            self.carry_held_circle(dx, dy);
        } else if matches!(held.what, Holding::Link) {
            match code {
                // l brings the next in later — fewer bars before the end.
                KeyCode::Char('h') | KeyCode::Left => self.step_held_link(Part::Start, 1),
                KeyCode::Char('l') | KeyCode::Right => self.step_held_link(Part::Start, -1),
                KeyCode::Char('H') => self.step_held_link(Part::Mix, -1),
                KeyCode::Char('L') => self.step_held_link(Part::Mix, 1),
                KeyCode::Char('k') | KeyCode::Up => self.step_held_link(Part::Plays, 1),
                KeyCode::Char('j') | KeyCode::Down => self.step_held_link(Part::Plays, -1),
                KeyCode::Char('E') => self.toggle_rehearsal(index),
                KeyCode::Char('d') => self.ask_unlink(),
                KeyCode::Enter | KeyCode::Char('t') => self.settle_held(true),
                KeyCode::Esc => self.settle_held(false),
                code => return !Self::plays_on(code),
            }
        } else {
            let beat = self.beat_seconds(index);
            let step = phosphor_app::playground::downbeat::STEP_SECONDS;
            match code {
                KeyCode::Char('h') | KeyCode::Left => self.move_downbeat(Some(-step)),
                KeyCode::Char('l') | KeyCode::Right => self.move_downbeat(Some(step)),
                KeyCode::Char('H') => self.move_downbeat(Some(-beat)),
                KeyCode::Char('L') => self.move_downbeat(Some(beat)),
                KeyCode::Char('G') => self.move_downbeat(None),
                KeyCode::Char('e') => self.cue_circle(index),
                KeyCode::Enter | KeyCode::Char('g') => self.settle_held(true),
                KeyCode::Esc => self.settle_held(false),
                code => return !Self::plays_on(code),
            }
        }
        true
    }

    /// Whether `code` is a performance key that goes on working while an
    /// edit is held — the set never waits on an edit: recording, nudges,
    /// stops, the mix, the quantum.
    fn plays_on(code: KeyCode) -> bool {
        matches!(code, KeyCode::Char('b' | ',' | '.' | '<' | '>' | 'x' | 'X' | 'm' | 'q' | 'Q'))
    }

    /// A key while a link is being made: the cursor walks to the circle
    /// it will lead into, Enter links, Esc lets it go. Answers whether one
    /// is.
    fn linking_keys(&mut self, code: KeyCode, step: impl Fn(&mut Self, Way)) -> bool {
        if self.nav.playground_screen.linking.is_none() {
            return false;
        }
        match code {
            KeyCode::Char('h') | KeyCode::Left => step(self, Way::Left),
            KeyCode::Char('l') | KeyCode::Right => step(self, Way::Right),
            KeyCode::Char('j') | KeyCode::Down => step(self, Way::Down),
            KeyCode::Char('k') | KeyCode::Up => step(self, Way::Up),
            KeyCode::Enter => match self.playground_cursor() {
                Some(to) => self.finish_link(to),
                None => self.flash("pick a circle to lead into"),
            },
            KeyCode::Esc => {
                self.nav.playground_screen.linking = None;
                self.flash("no link made");
            }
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
