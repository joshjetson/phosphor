//! App methods: the song's key — the transport's key cell. Enter locks it
//! (`-- KEY --`): h/l move the tonic a semitone, j/k walk the scales with
//! `off` first, Esc or Enter let go. One locked session is one undo step,
//! held the way a carried ruler point is — see [`App::drop_held_edit`].
//!
//! The key itself is `phosphor_app::chords::SongKey`, and it lives on the
//! chord track, so it reaches the engine through the chord track's one
//! door, [`App::push_chord_map`]. The piano roll's `f`, which folds the
//! rows to the key, is here too: the key is the whole of what it reads.

use super::*;
use crate::state::undo::UndoScope;
use phosphor_app::chords::SongKey;
use phosphor_core::chord_vocab::KEY_SCALES;

impl App {
    /// Enter on the key cell: lock it. A song with no key gets one at once
    /// — the chord track's first chord's root and scale, or C major — so
    /// the first press already does something a player can hear.
    pub(crate) fn lock_song_key(&mut self) {
        self.drop_held_edit();
        let key = self.nav.chords.key().unwrap_or_else(|| self.suggested_key());
        self.nav.transport_ui.key_tonic = key.tonic;
        self.nav.transport_ui.editing = true;
        self.set_song_key(Some(key));
        self.flash(format!("key {} \u{00b7} h/l tonic \u{00b7} j/k scale", key.name()));
    }

    /// The key a song's chords suggest: the first chord's.
    fn suggested_key(&self) -> SongKey {
        self.nav.chords.points().iter().find_map(|p| p.chord).map_or(SongKey::C_MAJOR, |c| SongKey::of_chord(&c))
    }

    /// Keys while the key cell is locked.
    pub(crate) fn handle_key_lock(&mut self, key: crossterm::event::KeyEvent) {
        // The live key's tonic, so a `u` or Ctrl+R inside the lock is the
        // key j/k step from; the remembered one only while it is off.
        let tonic = self.nav.chords.key().map_or(self.nav.transport_ui.key_tonic, |k| k.tonic);
        // The list j/k walk: `off`, then every scale.
        let at = self.nav.chords.key().map_or(0, |k| k.scale + 1);
        let listed = |i: usize| i.checked_sub(1).map(|scale| SongKey { tonic, scale });
        let next = match key.code {
            KeyCode::Esc | KeyCode::Enter => return self.release_song_key(),
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('l') | KeyCode::Right => {
                let Some(current) = self.nav.chords.key() else {
                    return self.flash("key off \u{00b7} j picks a scale");
                };
                let up = matches!(key.code, KeyCode::Char('l') | KeyCode::Right);
                let tonic = (current.tonic + if up { 1 } else { 11 }) % 12;
                self.nav.transport_ui.key_tonic = tonic;
                Some(SongKey { tonic, ..current })
            }
            KeyCode::Char('j') | KeyCode::Down => listed((at + 1).min(KEY_SCALES.len())),
            KeyCode::Char('k') | KeyCode::Up => listed(at.saturating_sub(1)),
            _ => return,
        };
        self.set_song_key(next);
        self.flash(key_words(next));
    }

    /// Let go of the key cell: the turns made while it was locked become
    /// one undo step.
    pub(crate) fn release_song_key(&mut self) {
        self.nav.transport_ui.editing = false;
        self.drop_held_edit();
    }

    /// The key lock never outlives the transport pane's focus: a player who
    /// jumps to another pane has let go of it, and its step is committed
    /// then rather than whenever the next edit happens to come along.
    pub(crate) fn enforce_key_lock(&mut self) {
        if self.nav.focused_pane != Pane::Transport {
            self.release_key_lock();
        }
    }

    /// Let go of the key cell if it is locked: a mode opened over it, or
    /// the pane left behind.
    pub(crate) fn release_key_lock(&mut self) {
        let tu = &self.nav.transport_ui;
        if tu.editing && tu.element == TransportElement::Key {
            self.release_song_key();
        }
    }

    /// `f` on the piano roll: fold the rows to the song's key — its notes,
    /// and any row a note sits on — or unfold them.
    pub(crate) fn toggle_roll_fold(&mut self) {
        if self.nav.clip_view.piano_roll.folded {
            self.nav.clip_view.piano_roll.folded = false;
            self.nav.refresh_piano_rows();
            return self.flash("rows unfolded \u{00b7} every note has a row");
        }
        if !self.nav.roll_is_pitched() {
            return self.flash("drum rows are sounds \u{00b7} they don't fold");
        }
        let Some(key) = self.nav.chords.key() else {
            return self.flash("no key yet \u{00b7} Space+1, then key, sets one");
        };
        self.nav.clip_view.piano_roll.folded = true;
        self.nav.refresh_piano_rows();
        self.flash(format!("rows fold to {} \u{00b7} f unfolds", key.name()));
    }

    /// Make `key` the song's key, opening the lock's undo step on its first
    /// change — or again after a `u` inside the lock closed the last one.
    fn set_song_key(&mut self, key: Option<SongKey>) {
        if self.nav.chords.key() == key {
            return;
        }
        if self.held_edit.is_none() {
            self.held_edit = Some((self.nav.undo_checkpoint(UndoScope::Chords), "song key"));
        }
        self.nav.chords = self.nav.chords.clone().keyed(key);
        self.push_chord_map();
    }
}

/// What a key change says: the key and what it does, or that it is off —
/// short enough for the status line beside a mode tag on the smallest
/// terminal.
fn key_words(key: Option<SongKey>) -> String {
    match key {
        Some(key) => format!("key {} \u{00b7} fol scale snaps to it", key.name()),
        None => "key off \u{00b7} scale follow uses chords only".to_string(),
    }
}
