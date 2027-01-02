//! App methods: freezing a track — `F` renders it on its own thread with a
//! progress line and Esc to cancel, and unfreezes it again; an edit that
//! reaches a frozen track asks to unfreeze it first.
//!
//! The rendering and the files are `phosphor_app::freeze`'s; this file is
//! the glue: the job, the engine, the undo step, the questions.

use std::sync::atomic::Ordering;

use phosphor_app::export::Running;
use phosphor_app::freeze::{self, Frozen};
use phosphor_app::render::Progress;

use super::*;
use crate::state::undo::UndoScope;

/// What recording onto a frozen track is told.
/// Why an external synth neither freezes nor bounces: its sound is the
/// synth's, made in the room, and a render has no synth to play.
pub(crate) const EXTERNAL_OFFLINE: &str = "an external synth can't render offline \u{b7} record it to audio";

/// What a Dream track whose layers send to a return says to a freeze, or
/// to a bounce in its place: one sound cannot carry a layer's own sends.
pub(crate) const LAYER_SENDS: &str = "layer sends can't go in one audio track \u{b7} send 0% first";

pub(crate) fn record_refusal(name: &str) -> String {
    format!("unfreeze '{name}' to record on it")
}

/// A freeze rendering on its own thread.
pub(crate) struct FreezeJob {
    thread: std::thread::JoinHandle<Result<Frozen, String>>,
    progress: Arc<Progress>,
    running: Running,
    /// The track, by identity: rows can move while it renders.
    track_id: usize,
    name: String,
    /// What the render is of, to tell an edit made while it ran.
    sound: Sound,
}

/// What a frozen — or bounced — track's audio holds of it: its music, its
/// patch, its effects and its pads. (A sequencer's patterns are not
/// compared: its state carries the step cursor too, which moving is not an
/// edit.)
#[derive(PartialEq)]
pub(crate) struct Sound {
    clips: Vec<crate::state::Clip>,
    params: Vec<f32>,
    chain: Vec<crate::state::FxInstance>,
    rack: Vec<crate::state::MidiFxInstance>,
    sampler: Option<phosphor_app::sampler::SamplerState>,
    follow: phosphor_core::midi_fx::Follow,
    /// A Dream track's patch: its layers' sounds and effects are not in
    /// its controls.
    dream: Option<phosphor_app::dream::snapshot::DreamTrack>,
}

impl Sound {
    pub(crate) fn of(track: &crate::state::TrackState) -> Self {
        Self {
            clips: track.clips.clone(),
            params: track.synth_params.clone(),
            chain: track.fx_chain.clone(),
            rack: track.midi_fx.clone(),
            sampler: track.sampler.as_deref().cloned(),
            follow: track.follow,
            dream: track.dream_track().cloned(),
        }
    }
}

impl App {
    /// `F`: freeze the track under the cursor, or unfreeze it.
    pub(crate) fn freeze_or_unfreeze(&mut self) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        if track.frozen.is_some() {
            return self.unfreeze_current();
        }
        if track.instrument_type.is_none() {
            return self.flash("only instrument tracks freeze");
        }
        if track.plays_hardware() {
            return self.flash(EXTERNAL_OFFLINE);
        }
        // A frozen track is one sound: its layers' own sends into the
        // returns would be lost from the song.
        if track.dream_track().is_some_and(phosphor_app::dream::snapshot::DreamTrack::sends) {
            return self.flash(LAYER_SENDS);
        }
        if self.freeze_job.is_some() {
            return self.flash("a freeze is already running \u{00b7} esc on its row cancels it");
        }
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first (spc+r) \u{00b7} then freeze");
        }
        let Some(session) = self.session_path.clone() else {
            return self.flash(freeze::save_first("frozen"));
        };
        // The freeze builds its own plugins from the state each slot holds,
        // so that state is read from the live ones first: what freezes is
        // what was being heard — and what the finished freeze is checked
        // against, so it is not taken for a changed track.
        self.nav.refresh_plugins();
        let track = &self.nav.tracks[index];
        let (Some(track_id), name, sound) = (track.mixer_id, track.name.clone(), Sound::of(track)) else { return };
        let job = match freeze::Job::new(&self.nav.tracks, index, (&self.nav.tempo, &self.nav.chords, &self.nav.chord_map), self.nav.sample_rate, &session) {
            Ok(job) => job,
            Err(why) => return self.flash(why),
        };
        let progress = Arc::new(Progress::default());
        let running = job.running(Arc::clone(&progress));
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-freeze".into()).spawn(move || job.run(&watched)) {
            Ok(thread) => {
                crate::debug_log::user(&format!("freeze \u{2192} {name}"));
                self.freeze_job = Some(FreezeJob { thread, progress, running, track_id, name, sound });
                self.say_freeze_progress();
            }
            Err(e) => self.flash(format!("the freeze could not start: {e}")),
        }
    }

    /// "freezing synth · bar 12 of 48 · esc on its row cancels".
    fn say_freeze_progress(&mut self) {
        let Some(job) = &self.freeze_job else { return };
        let words = format!("freezing {} \u{00b7} {} \u{00b7} esc on its row cancels", job.name, job.running.line());
        self.flash(words);
    }

    /// Whether Esc is for the running freeze: the cursor on the freezing
    /// track's row in the tracks pane, nothing selected, locked or open
    /// that Esc would back out of first.
    pub(crate) fn esc_reaches_freeze(&self) -> bool {
        self.freeze_job.as_ref().is_some_and(|job| self.esc_reaches_row(job.track_id))
    }

    /// Whether Esc is for a job rendering the track `track_id`: the cursor
    /// on its row in the tracks pane, nothing selected, locked or open that
    /// Esc would back out of first. A freeze's, and a bounce's.
    pub(crate) fn esc_reaches_row(&self, track_id: usize) -> bool {
        let nav = &self.nav;
        let on_row = nav.tracks.get(nav.track_cursor).is_some_and(|t| t.mixer_id == Some(track_id));
        on_row
            && nav.focused_pane == crate::state::Pane::Tracks
            && !nav.track_selected
            && !nav.element_locked
            && !nav.space_menu.open
            && !nav.fx_menu.open
            && !nav.ruler.open
            && !nav.confirm_modal.open
    }

    /// Esc while a freeze renders: stop it. It notices within a block and
    /// takes its `.part` file with it.
    pub(crate) fn cancel_freeze(&mut self) {
        if let Some(job) = &mut self.freeze_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
            job.running.cancelling = true;
        }
        self.say_freeze_progress();
    }

    /// Once a frame: the progress line, or the finished freeze.
    pub(crate) fn poll_freeze(&mut self) {
        match &self.freeze_job {
            Some(job) if job.thread.is_finished() => self.finish_freeze(),
            Some(_) => self.say_freeze_progress(),
            None => {}
        }
        self.follow_frozen_keys();
    }

    /// After any edit, undo or redo: a frozen track whose key track now
    /// sounds otherwise — the voice under a vocoder moved, the kick a
    /// compressor ducks to rewritten — plays live until it is frozen
    /// again. One comparison a frame while nothing is edited.
    fn follow_frozen_keys(&mut self) {
        let id = self.nav.undo_stack.edit_id();
        if id == self.frozen_keys_seen {
            return;
        }
        self.frozen_keys_seen = id;
        let nav = &mut self.nav;
        if freeze::keys::refresh(&mut nav.tracks, (&nav.tempo, &nav.chord_map)) {
            self.sync_frozen();
        }
    }

    /// Quitting: stop a freeze that is still rendering and wait for it.
    pub(crate) fn abandon_freeze(&mut self) {
        let Some(job) = self.freeze_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// The render is done: the track plays its frozen audio from now on —
    /// one undo step — or the reason it does not is said.
    fn finish_freeze(&mut self) {
        let Some(job) = self.freeze_job.take() else { return };
        let outcome = job.thread.join().unwrap_or_else(|_| Err("the freeze stopped".to_string()));
        let frozen = match outcome {
            Ok(frozen) => frozen,
            Err(why) => return self.flash(why),
        };
        // The track may have moved, or gone, while it rendered.
        let Some(index) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(job.track_id)) else {
            return self.flash(format!("{} is gone \u{00b7} nothing frozen", job.name));
        };
        // Changed while it rendered: the audio is of a track that is no
        // longer there. Nothing is frozen; the file goes with the next save.
        if Sound::of(&self.nav.tracks[index]) != job.sound {
            return self.flash(format!("{} changed while freezing \u{00b7} F again", job.name));
        }
        let before = self.nav.undo_checkpoint(UndoScope::Frozen { track_idx: index });
        self.nav.tracks[index].frozen = Some(frozen);
        // A frozen track records nothing: its arm goes, in the same step,
        // so undoing the freeze arms it again — and unfreezing does too.
        let armed = self.nav.tracks[index].armed;
        self.nav.tracks[index].arm_on_unfreeze = armed;
        if armed {
            self.nav.toggle_arm_at(index);
        }
        self.sync_frozen();
        self.nav.commit_undo(before, "freeze");
        // A track keyed off this one heard its sound before its effects;
        // frozen, that is gone, and the engine keys it off its own sound.
        let keyed = self.nav.tracks.iter().find(|t| phosphor_app::sidechain::keys_off(t, job.track_id)).map(|t| t.name.clone());
        self.flash(match keyed {
            Some(other) => format!("{} frozen \u{00b7} '{other}' keys off its own sound till F unfreezes", job.name),
            None => format!("{} frozen \u{00b7} its instrument and effects rest \u{00b7} F unfreezes", job.name),
        });
    }

    /// "unfreeze it to edit?" answered yes: unfrozen, and the key that
    /// asked is played again, so the edit it was for happens — one undo
    /// step for each, the edit's first.
    pub(crate) fn unfreeze_and_replay(&mut self) {
        let asked = self.unfreeze_asked.take();
        match asked.and_then(|id| self.nav.tracks.iter().position(|t| t.mixer_id == Some(id))) {
            Some(index) => self.unfreeze_at(index),
            // The track went while the question was up: nothing to do.
            None => {
                self.unfreeze_replay = None;
                return;
            }
        }
        if let Some(key) = self.unfreeze_replay.take() {
            let answering = self.key_in_hand.replace(key);
            self.take_event(crossterm::event::Event::Key(key));
            self.key_in_hand = answering;
        }
    }

    /// Unfreeze the track under the cursor: its instrument and inserts play
    /// again. One undo step, which freezes it again without rendering.
    pub(crate) fn unfreeze_current(&mut self) {
        self.unfreeze_at(self.nav.track_cursor);
    }

    /// Unfreeze the track at `index`, wherever the cursor is.
    fn unfreeze_at(&mut self, index: usize) {
        if self.nav.tracks.get(index).is_none_or(|t| t.frozen.is_none()) {
            return;
        }
        let before = self.nav.undo_checkpoint(UndoScope::Frozen { track_idx: index });
        self.nav.tracks[index].frozen = None;
        // The arm the freeze took comes back, in the same undo step.
        if self.nav.tracks[index].arm_on_unfreeze && !self.nav.tracks[index].armed {
            self.nav.toggle_arm_at(index);
        }
        self.sync_frozen();
        self.nav.commit_undo(before, "unfreeze");
        self.flash(format!("{} unfrozen \u{00b7} u freezes it again", self.nav.tracks[index].name));
    }

    /// Tell the engine what every frozen track plays — its audio, or,
    /// where that is missing or out of date, its instrument — where that
    /// has changed since it was last told. After a freeze, an unfreeze, an
    /// undo, a load and every change of the tempo map; a song with nothing
    /// frozen sends nothing, and audio playing on is never restarted.
    pub(crate) fn sync_frozen(&mut self) {
        // A new tempo or new chords can put a key track's own freeze out
        // of date, and so the tracks keyed to it.
        let nav = &mut self.nav;
        freeze::keys::refresh(&mut nav.tracks, (&nav.tempo, &nav.chord_map));
        let held = std::mem::take(&mut self.engine_frozen);
        // Through the one road every build takes, which keeps the audio
        // pinned so the audio thread never frees it.
        let (tracks, tempo, chords) = (&self.nav.tracks, &self.nav.tempo, &self.nav.chord_map);
        self.engine_frozen = self.send_built(|out| engine_build::frozen(tracks, tempo, chords, &held, out));
    }

    /// Recording about to start with a frozen track armed — or `arming`,
    /// the track loop recording arms itself: refused, naming it — what it
    /// recorded would go into clips its frozen audio does not play.
    pub(crate) fn refuse_frozen_recording(&mut self, arming: Option<usize>) -> bool {
        let recorded = |(i, t): &(usize, &crate::state::TrackState)| t.armed || Some(*i) == arming;
        let Some((_, track)) = self.nav.tracks.iter().enumerate().filter(recorded).find(|(_, t)| t.frozen.is_some()) else {
            return false;
        };
        let words = record_refusal(&track.name);
        self.flash(words);
        true
    }

    /// Whether `key` on the tracks pane leaves a frozen track's music,
    /// patch and inserts alone: moving about, the mix (fader, pan, sends,
    /// mute, solo), the arm (which says no), the row keys — groups, F,
    /// zoom, rename, copy, razor mode, a bounce (which prints the frozen
    /// audio). Everything else asks to unfreeze it first. One list, so a
    /// key added to the pane is an edit until it is put here.
    pub(crate) fn frozen_track_lets(&self, key: crossterm::event::KeyEvent) -> bool {
        use crate::state::TrackElement as E;
        let element = self.nav.track_element;
        let mix = matches!(element, E::Volume | E::Pan | E::SendA | E::SendB);
        if self.nav.element_locked {
            return mix || key.code == KeyCode::Esc;
        }
        match key.code {
            KeyCode::Enter => {
                !self.nav.track_selected
                    || mix
                    || matches!(element, E::Label | E::Mute | E::Solo | E::RecordArm)
            }
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab
            | KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right => true,
            // `g` groups rows, but on a clip it joins clips: an edit.
            KeyCode::Char('g') => self.nav.cursor_clip().is_none(),
            // `t` only turns razor mode on: a cut asks for itself. `I`
            // imports, and an import never lands on a frozen track.
            KeyCode::Char(c) => "hjklHLmsrRFgGfJKzZ[]qDnyY0123456789tIbB".contains(c),
            _ => false,
        }
    }

    /// Whether `key` in the clip view only moves the cursor — Esc, Tab,
    /// j/k and the up and down arrows everywhere, and h/l and the left and
    /// right arrows where they walk the piano roll rather than turn a
    /// knob. A frozen track lets these through; the rest are edits.
    pub(crate) fn only_moves_here(&self, key: crossterm::event::KeyEvent) -> bool {
        let cv = &self.nav.clip_view;
        let roll = &cv.piano_roll;
        // Where a held control or a mode turns the cursor keys into edits —
        // note editing, a stretch, the automation lane, a locked knob,
        // notes highlighted on the roll, which the cursor keys carry —
        // only Esc and Tab are moves.
        let sideways = cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == ClipTab::PianoRoll;
        let held = roll.edit_mode
            || roll.highlight_locked
            || roll.automation_focus
            || (sideways && roll.has_highlights())
            || cv.sequencer.locked
            || cv.fx.locked
            || cv.sampler.locked;
        match key.code {
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => true,
            _ if held => false,
            // Onto Tune's strip and along its notes: moves, as j/k are.
            _ if self.tune_key_moves(key.code) => true,
            KeyCode::Up | KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('k') => true,
            KeyCode::Char('h') | KeyCode::Char('l') | KeyCode::Left | KeyCode::Right => sideways,
            // The roll's window — zoom, whole clip, a bar, another clip,
            // the ends, the pages — moves the view and nothing in it.
            KeyCode::Char('z' | 'Z' | 'w' | 'G' | '(' | ')')
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::PageUp
            | KeyCode::PageDown => sideways,
            _ => false,
        }
    }

    /// An edit in the clip view, refused on a frozen track — asked about —
    /// or on a clip with a copy on one — said — or on a pattern clip's
    /// notes, which come from its text. Answers whether it was. The keys
    /// ask before every edit, and a mouse drag before each step.
    pub(crate) fn clip_view_edit_refused(&mut self) -> bool {
        // A playground circle's effects belong to the circle, not to the
        // track under the cursor: nothing frozen stands behind them, and the
        // keys and the mouse edit them alike without asking.
        if self.nav.playground_screen.open && self.nav.loop_fx().is_some() {
            return false;
        }
        self.ask_unfreeze_to_edit(self.nav.track_cursor) || self.refuse_frozen_copy() || self.refuse_pattern_edit()
    }

    /// An edit reaching the frozen track at `index` asks to unfreeze it
    /// first, and does not happen. Returns whether it asked.
    pub(crate) fn ask_unfreeze_to_edit(&mut self, index: usize) -> bool {
        let Some(track) = self.nav.tracks.get(index).filter(|t| t.frozen.is_some()) else { return false };
        let question = format!("{} is frozen \u{00b7} unfreeze it to edit?  y/n", track.name);
        // A yes unfreezes that track and then makes the edit the key asked
        // for. The cursor stays where the player has it — the edit may
        // start on another track (a paste, a carry) and replays from there.
        self.unfreeze_replay = self.key_in_hand;
        self.unfreeze_asked = track.mixer_id;
        self.nav.confirm_modal.show(ConfirmKind::Unfreeze, &question);
        true
    }

    /// A song-wide edit — a section moved or stamped, a stretch cut or
    /// pasted — over `start..end` that would change a frozen track's music
    /// there: refused in words, naming the track, rather than leaving its
    /// frozen audio playing the old notes. Anywhere else it goes ahead.
    pub(crate) fn refuse_if_frozen_music(
        &mut self,
        (start, end): (i64, i64),
        landing: Option<&crate::state::SectionClipboard>,
    ) -> bool {
        let Some(name) = self.nav.frozen_music_in(start, end, landing) else { return false };
        let words = freeze::frozen_words(name);
        self.flash(words);
        true
    }
}
