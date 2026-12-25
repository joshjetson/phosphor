//! The keys every other program uses, alongside the vim ones: Ctrl+C
//! copies, Ctrl+X cuts, Ctrl+V pastes, Ctrl+Z undoes, Ctrl+Y and
//! Ctrl+Shift+Z redo — and Cmd the same, where the terminal reports it.
//!
//! None of them has an action of its own. Each becomes the vim key it
//! stands for — `y`, `p`, `u`, Ctrl+R — and goes down the road that key
//! takes, so a shortcut can never do anything its letter would not, on any
//! screen, and a screen that learns a new `y` gets its Ctrl+C with it.
//! What is decided here is only what the letter cannot know: whether
//! anything was copied (Ctrl+C asks to quit when nothing was), and how the
//! thing just copied is taken away (Ctrl+X).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;
use crate::state::{ClipTab, ConfirmKind, Pane, TrackElement};

/// A standard shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chord {
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
}

impl Chord {
    /// The shortcut a key is, if it is one: Ctrl and the letter — the plain
    /// control bytes every terminal sends — or Cmd and the letter, which
    /// arrives as Super when the terminal is set to send the kitty
    /// protocol's sequence for it (`ESC [99;9u` for Cmd+C; see the
    /// README). Not with Alt: Alt+c is another key.
    ///
    /// Ctrl+Shift+Z is redo only from a terminal that sends it apart from
    /// Ctrl+Z; most send the one byte, and that byte is undo. Ctrl+Y is the
    /// redo that works in every terminal.
    pub(crate) fn of(key: &KeyEvent) -> Option<Chord> {
        let held = key.modifiers & (KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT);
        if held != KeyModifiers::CONTROL && held != KeyModifiers::SUPER {
            return None;
        }
        let KeyCode::Char(letter) = key.code else { return None };
        match (letter, key.modifiers.contains(KeyModifiers::SHIFT)) {
            ('c', false) => Some(Chord::Copy),
            ('x', false) => Some(Chord::Cut),
            ('v', false) => Some(Chord::Paste),
            ('z', false) => Some(Chord::Undo),
            ('z' | 'Z', _) | ('y', false) => Some(Chord::Redo),
            _ => None,
        }
    }
}

/// How the thing a `y` just copied is taken away, said by the copy itself
/// — it is the one place that knows what it took. Ctrl+X does this next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    /// The key that deletes it where it was copied, asking where that key
    /// asks.
    Key(char),
    /// The piano roll's highlighted notes. `y` lets the highlight go, so
    /// what it covered is kept here for the delete.
    Notes(Option<(usize, usize)>, Option<(u8, u8)>),
    /// The clip under the lanes' cursor, deleted the way Space+D deletes
    /// it.
    Clip,
    /// Copied, but there is no taking it away from here: what it is called.
    Never(&'static str),
}

/// What the shortcuts remember from one key to the next.
#[derive(Debug, Default)]
pub(crate) struct Shortcuts {
    /// How the last copy is cut — set by the copy, read straight after the
    /// `y` a Ctrl+C or Ctrl+X sent.
    copied: Option<Cut>,
    /// The key before this one was a Ctrl+C that copied. Another asks to
    /// quit: a player pressing Ctrl+C to get out of a terminal program
    /// would otherwise copy the same clip for ever.
    again_quits: bool,
}

/// A key as a plain terminal would have sent it. With the kitty keyboard
/// protocol on — the computer keyboard asks for it — Ctrl+[, Ctrl+I and
/// Ctrl+M arrive as themselves, not as the Esc, Tab and Enter they are
/// everywhere else, and a vim hand's Ctrl+[ would reach a pane's `[`.
pub(crate) fn plain_meaning(key: KeyEvent) -> KeyEvent {
    if key.modifiers != KeyModifiers::CONTROL {
        return key;
    }
    let code = match key.code {
        KeyCode::Char('[') => KeyCode::Esc,
        KeyCode::Char('i') => KeyCode::Tab,
        KeyCode::Char('m') => KeyCode::Enter,
        _ => return key,
    };
    KeyEvent { code, modifiers: KeyModifiers::NONE, ..key }
}

/// A press of `code` with nothing held, as the vim key would arrive.
fn plain(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

impl App {
    /// Said by every copy that took something: how Ctrl+X takes it away.
    pub(crate) fn copied(&mut self, cut: Cut) {
        self.standard_keys.copied = Some(cut);
    }

    /// Whether the song's own keys reach the panes: nothing being typed,
    /// and no menu, question or card up that has keys of its own. `u`
    /// undoes only then, and the shortcuts copy and paste only then.
    pub(crate) fn song_keys_reach(&self) -> bool {
        let nav = &self.nav;
        !nav.typing()
            && !nav.space_menu.open
            && !nav.confirm_modal.open
            && !nav.instrument_modal.open
            && !nav.fx_menu.open
            && !nav.quantize_modal.open
            && !nav.preset_modal.open
            && !nav.midi_learn.list_open
            && !nav.versions.open
            && !nav.history.open
            && !nav.prog_editor.open
            && !nav.practice.open
            && !nav.export.open
            && !nav.audio_setup.open
    }

    /// A standard shortcut, done as its vim key. Answers whether the key
    /// was one — or a Cmd key that is not, which is swallowed; any other
    /// key is left to the road it was on.
    pub(crate) fn standard_key(&mut self, key: KeyEvent) -> bool {
        let again = std::mem::take(&mut self.standard_keys.again_quits);
        let Some(chord) = Chord::of(&key) else {
            // Cmd and any other letter is not that letter: Cmd+D must never
            // delete, nor Cmd+Q quit. The handlers below read the key code
            // and would not know the difference.
            return key.modifiers.intersects(KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META);
        };
        crate::debug_log::user(&format!("{chord:?} shortcut"));
        // The startup card swallows every key, and Ctrl+C still quits
        // through it, as it always has.
        if self.nav.whats_new.open {
            if chord == Chord::Copy {
                self.request_quit();
            }
            return true;
        }
        // At a question, Ctrl+C is the yes to quitting — so pressing it
        // again and again always gets a player out — and the no to anything
        // else.
        if self.nav.confirm_modal.open {
            if chord == Chord::Copy {
                if matches!(self.nav.confirm_modal.kind, ConfirmKind::Quit | ConfirmKind::QuitOverChanges) {
                    self.nav.confirm_modal.close();
                    self.quit_past_changes();
                } else {
                    self.dispatch_event(plain(KeyCode::Char('n')));
                }
            }
            return true;
        }
        // In a text field Ctrl+C lets the field go, as Esc does, and the
        // rest leave the typing alone: the song is never copied, undone or
        // pasted from the middle of a word. Text pastes the terminal's own
        // way, as typing.
        if self.nav.typing() {
            if chord == Chord::Copy {
                self.dispatch_event(plain(KeyCode::Esc));
            }
            return true;
        }
        match chord {
            // The undo history's list has `u` and Ctrl+R of its own.
            Chord::Undo if self.song_keys_reach() || self.nav.history.open => {
                self.dispatch_event(plain(KeyCode::Char('u')));
            }
            Chord::Redo if self.song_keys_reach() || self.nav.history.open => {
                self.dispatch_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
            }
            Chord::Undo | Chord::Redo => {}
            Chord::Copy => {
                if !again && self.copy_here() {
                    self.standard_keys.again_quits = true;
                } else {
                    self.ask_quit();
                }
            }
            Chord::Cut => self.cut_here(),
            Chord::Paste => self.paste_here(),
        }
        true
    }

    /// `y` where the player is, when the song's keys reach there. Answers
    /// whether it copied anything.
    fn copy_here(&mut self) -> bool {
        if !self.song_keys_reach() {
            return false;
        }
        self.standard_keys.copied = None;
        self.dispatch_event(plain(KeyCode::Char('y')));
        self.standard_keys.copied.is_some()
    }

    /// Ctrl+X: `y`, then the way the copied thing is deleted.
    fn cut_here(&mut self) {
        let said = self.status_message.as_ref().map(|(_, at)| *at);
        if !self.copy_here() {
            // The `y` may have said why it took nothing; that is the better
            // answer, and it stands.
            if self.status_message.as_ref().map(|(_, at)| *at) == said {
                self.flash("nothing to cut here \u{b7} Ctrl+X works where y does");
            }
            return;
        }
        match self.standard_keys.copied.take() {
            Some(Cut::Key(c)) => self.dispatch_event(plain(KeyCode::Char(c))),
            Some(Cut::Notes(columns, rows)) => self.delete_highlighted_notes(columns, rows),
            Some(Cut::Clip) => self.handle_delete_request(),
            Some(Cut::Never(what)) => self.flash(format!("copied \u{b7} {what} can't be cut")),
            None => {}
        }
        // A delete that asks: the question's y/n is the line to read, not
        // the copy's words — as when the delete is asked for on its own.
        if self.nav.confirm_modal.open {
            self.status_message = None;
        }
    }

    /// Ctrl+V: `p` where the player is — or `P` on a track's name, where
    /// `y` took every clip and `P` is what lays them down.
    fn paste_here(&mut self) {
        // Two places where `p` is not a paste: source mode's take kind and
        // the chop screen's audition.
        let p_is_other = self.nav.focused_pane == Pane::ClipView
            && self.nav.clip_view.clip_tab == ClipTab::Pads
            && (self.in_sampler_source() || self.chop_has_the_keys());
        if !self.song_keys_reach() || p_is_other {
            return self.flash("nothing pastes here \u{b7} Ctrl+V works where p does");
        }
        let on_name = self.nav.focused_pane == Pane::Tracks
            && self.nav.track_selected
            && !self.nav.element_locked
            && self.nav.track_element == TrackElement::Label;
        self.dispatch_event(plain(KeyCode::Char(if on_name { 'P' } else { 'p' })));
    }
}
