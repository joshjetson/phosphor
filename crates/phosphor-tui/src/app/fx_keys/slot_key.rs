//! Keys → one slot's sidechain key: stepping it, setting it as one undo
//! step, and the key listen that never outlives the panel it was armed
//! from.
//!
//! Each slot that listens to a key has its own ([`phosphor_app::sidechain`]),
//! so everything here is addressed by a [`KeyAt`]: the strip and the slot.

use super::*;

use phosphor_app::sidechain::{self, KeyAt};
use phosphor_core::fx::KeyListen;
use phosphor_plugin::pad_tap::PadRange;

impl App {
    /// Whether the strip under the cursor can take a key, saying why not
    /// when it cannot: a group's or a bus's compressor has no track to name.
    pub(crate) fn strip_takes_key(&mut self) -> bool {
        let Some(track) = self.nav.tracks.get(self.nav.track_cursor) else { return false };
        if sidechain::keys(track) {
            return true;
        }
        let what = if track.is_group() { "a group" } else { "a bus" };
        self.flash(format!("{what} can't be sidechained \u{b7} put it on a track"));
        false
    }

    /// Step the key of the slot at `at`: off, then every other track, each
    /// followed by its pads when it has them — the picker's list, a line a
    /// press. A pad that cannot key now is stepped past.
    ///
    /// The list is made every press rather than kept, so a track or a pad
    /// added or deleted while the panel is open never leaves the source
    /// pointing into a stale list.
    pub(crate) fn step_slot_key(&mut self, at: KeyAt, delta: i32) {
        if !self.strip_takes_key() {
            return;
        }
        let choices = sidechain::choices(&self.nav, at);
        let mut line = sidechain::position(&self.nav, at, &choices) as i32;
        loop {
            line = (line + delta.signum()).clamp(0, choices.len() as i32 - 1);
            let choice = &choices[line as usize];
            if choice.refused.is_none() || line == 0 || line == choices.len() as i32 - 1 {
                break;
            }
        }
        let Some(choice) = choices.get(line as usize).filter(|c| c.refused.is_none()) else { return };
        let (source, pad) = choice.source.map_or((None, None), |(id, pad)| (Some(id), pad));
        self.set_key(at, source, pad);
    }

    /// Point the slot at `at` at another track, or one pad of it, as one
    /// undo step, and say what it keys off now.
    pub(crate) fn set_key(&mut self, at: KeyAt, source: Option<usize>, pad: Option<PadRange>) {
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: at.track });
        self.write_key_source(at, source, pad);
        self.nav.commit_undo(before, "sidechain source");
        let words = self.key_set_words(at, source.is_some());
        self.flash(words);
    }

    /// What a key just set says, in the words of the effect it keys: a
    /// compressor ducks to it, a vocoder sings with it or plays it.
    fn key_set_words(&self, at: KeyAt, set: bool) -> String {
        use phosphor_dsp::fx::vocoder::{role_of, Role};
        let label = sidechain::label(&self.nav, at);
        let fx = self.nav.tracks.get(at.track).and_then(|t| t.fx_chain.get(at.slot));
        let vocoder_role = fx.filter(|fx| fx.fx_type == crate::state::FxType::Vocoder).map(|fx| role_of(&fx.params));
        let filter = fx.is_some_and(|fx| fx.fx_type == crate::state::FxType::Filter);
        let gate = fx.is_some_and(|fx| fx.fx_type == crate::state::FxType::Gate);
        // The source's name gives way so the line fits the narrowest bar.
        let named = |before: &str, after: &str| {
            let room = 60usize.saturating_sub(before.chars().count() + after.chars().count());
            format!("{before}{}{after}", phosphor_app::state::elide_right(&label, room))
        };
        match (vocoder_role, set) {
            (None, true) if filter => named("key \u{25B8} ", " \u{b7} it opens the filter"),
            (None, false) if filter => "key off \u{b7} the filter follows this track".to_string(),
            (None, true) if gate => named("key \u{25B8} ", " \u{b7} it opens the gate"),
            (None, false) if gate => "key off \u{b7} the gate hears this track".to_string(),
            (Some(Role::Key), true) => named("voice \u{25B8} ", " \u{b7} play notes and sing"),
            (Some(Role::Key), false) => "no voice \u{b7} this track plays dry".to_string(),
            (Some(Role::Track), true) => named("carrier \u{25B8} ", " \u{b7} the voice shapes it"),
            (Some(Role::Track), false) => "no carrier \u{b7} the voice passes dry".to_string(),
            (None, true) => named("sidechain \u{25B8} ", " ducks this track"),
            (None, false) => "sidechain off \u{b7} the compressor hears this track".to_string(),
        }
    }

    /// [`Self::set_key`] without the undo step or the words: what undo, a
    /// track coming back and a session load set a key through.
    pub(crate) fn write_key_source(&mut self, at: KeyAt, source: Option<usize>, pad: Option<PadRange>) {
        let name = source.and_then(|id| self.nav.tracks.iter().find(|t| t.mixer_id == Some(id)).map(|t| t.name.clone()));
        let Some(track) = self.nav.tracks.get_mut(at.track) else { return };
        let Some(track_id) = track.mixer_id else { return };
        let Some(fx) = track.fx_chain.get_mut(at.slot) else { return };
        fx.key.source = source;
        fx.key.pad = pad.filter(|_| source.is_some());
        // Remembered only so a key whose track is later deleted can name it.
        if source.is_some() {
            fx.key.source_name = name;
        }
        let key = fx.key.clone();
        self.send_built(|out| phosphor_app::engine_build::sidechain_key(track_id, at.slot, &key, out));
    }

    // ── Key listen ──

    /// Put a slot's key on the monitor path in place of its track's
    /// output, or take it off again.
    ///
    /// One at a time, and the type is what says so: `key_listen` is an
    /// `Option`, on this side and on the audio thread's, so arming a second
    /// one disarms the first without anybody having to remember to.
    pub(crate) fn set_key_listen(&mut self, listen: Option<KeyListen>) {
        if self.nav.key_listen == listen {
            return;
        }
        self.nav.key_listen = listen;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetKeyListen { listen });
    }

    /// The key listen the open panel's slot would arm, on the strip under
    /// the cursor.
    fn key_listen_here(&self) -> Option<KeyListen> {
        KeyAt::panel(&self.nav)?.listen(&self.nav)
    }

    /// Arm or disarm the key listen on the open panel's slot.
    pub(super) fn set_key_listen_here(&mut self, on: bool) {
        let Some(track) = self.nav.current_track() else { return };
        if !matches!(track.kind, TrackKind::Instrument | TrackKind::Audio) {
            self.status_message = Some((
                format!("{} has no key to listen to", if track.is_group() { "a group" } else { "a bus" }),
                std::time::Instant::now(),
            ));
            return;
        }
        let Some(here) = self.key_listen_here() else { return };
        let name = track.name.clone();
        self.set_key_listen(on.then_some(here));
        self.status_message = Some((
            if on {
                format!("key listen: {name} is playing its key \u{2014} esc puts it back")
            } else {
                "key listen off".to_string()
            },
            std::time::Instant::now(),
        ));
    }

    pub(super) fn toggle_key_listen(&mut self) {
        if let Some(why) = super::comp::no_key(&self.nav) {
            return self.flash(why);
        }
        let armed = self.key_listen_here().is_some_and(|here| self.nav.key_listen == Some(here));
        self.set_key_listen_here(!armed);
    }

    /// **Key listen never outlives the panel it was armed from.**
    ///
    /// Called every frame, so that every way out of the panel is covered by
    /// one rule rather than by a clear on each of them: closing it, opening a
    /// different slot, deleting the compressor, switching tracks, loading a
    /// session. If the slot whose panel armed it is not still open, holding
    /// an effect that listens to a key, on the track it names, the monitor
    /// goes back.
    ///
    /// The transport's stop is handled on the other side, by the mixer itself,
    /// so that a front end which has stopped answering cannot leave a mix with
    /// a hole in it either.
    pub(crate) fn enforce_key_listen(&mut self) {
        let Some(armed) = self.nav.key_listen else { return };
        let still_open = self.key_listen_here() == Some(armed)
            && KeyAt::panel(&self.nav).is_some_and(|at| sidechain::slot_key(&self.nav, at).is_some());
        if !still_open {
            self.set_key_listen(None);
        }
    }
}
