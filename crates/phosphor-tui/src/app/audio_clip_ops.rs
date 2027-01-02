//! App methods: what a player does to an audio track and its clips — the
//! take a clip plays, its gain, the track's monitoring — and the input
//! meters' clip lights.

use super::*;

use phosphor_app::audio_track::setup::INTERFACE;
use phosphor_app::state::AudioClip;
use crate::state::undo::{UndoGesture, UndoScope};

/// One press of clip gain, in dB.
const GAIN_STEP_DB: f32 = 1.0;

impl App {
    /// The audio clip at `clip_idx` on the cursor track, if that is one.
    pub(crate) fn audio_clip(&self, clip_idx: usize) -> Option<&AudioClip> {
        self.nav.current_track()?.clips.get(clip_idx)?.audio.as_ref()
    }

    /// Change an audio clip on the cursor track as one undo step — folded
    /// into the one before when `gesture` is given — and tell the engine.
    fn edit_audio_clip(
        &mut self,
        clip_idx: usize,
        label: &'static str,
        gesture: Option<UndoGesture>,
        edit: impl FnOnce(&mut AudioClip),
    ) {
        let track_idx = self.nav.track_cursor;
        let before = self.nav.undo_checkpoint(UndoScope::TrackClips { track_idx });
        let Some(audio) = self
            .nav
            .tracks
            .get_mut(track_idx)
            .and_then(|t| t.clips.get_mut(clip_idx))
            .and_then(|c| c.audio.as_mut())
        else {
            return;
        };
        edit(audio);
        match gesture {
            Some(gesture) => self.nav.commit_undo_coalesced(before, label, gesture),
            None => self.nav.commit_undo(before, label),
        }
        self.sync_clip_to_audio(track_idx, clip_idx);
    }

    /// `[` / `]` on an audio clip: play the take before or after the one
    /// playing. The newest is on top.
    pub(crate) fn step_take(&mut self, clip_idx: usize, steps: i32) {
        let Some(audio) = self.audio_clip(clip_idx) else { return };
        let mut moved = audio.clone();
        if !moved.step_take(steps) {
            self.flash(if audio.takes.len() < 2 {
                "one take on this clip \u{b7} record over it again for another".to_string()
            } else if steps < 0 {
                "this is the oldest take".to_string()
            } else {
                "this is the newest take".to_string()
            });
            return;
        }
        let (active, count) = (moved.active, moved.takes.len());
        // A piece of a comp: its stretch picks the take, and the comp's
        // seams settle round it — a piece now playing what its neighbour
        // plays joins it, rather than crossfading a take with itself.
        let track_idx = self.nav.track_cursor;
        self.edit_comp(track_idx, clip_idx, "pick take", |clips, comp, map| {
            let piece = clips.get_mut(clip_idx)?;
            let (start, end) = (piece.start_tick, piece.end_tick());
            piece.audio.as_mut()?.active = active;
            Some(phosphor_app::state::comp::settle(clips, comp, map, |seam| seam == start || seam == end))
        });
        let missing = self.audio_clip(clip_idx).is_some_and(AudioClip::is_missing);
        self.flash(format!(
            "take {} of {count}{}",
            active + 1,
            if missing { " \u{b7} its file is missing" } else { "" }
        ));
    }

    /// `j` / `k` on an audio clip: its gain, a decibel a press, one undo
    /// step a ride.
    pub(crate) fn step_clip_gain(&mut self, clip_idx: usize, steps: i32) {
        // Asked first on a frozen track: the lanes' gain tag comes here
        // without the clip view's gate in front of it.
        if self.audio_clip(clip_idx).is_none() || self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }
        let Some(audio) = self.audio_clip(clip_idx) else { return };
        let db = phosphor_dsp::meter::db_of(audio.gain).map_or(-40.0, f32::round);
        let top = 20.0 * AudioClip::MAX_GAIN.log10();
        let db = (db + steps as f32 * GAIN_STEP_DB).clamp(-40.0, top);
        let gain = phosphor_core::fx::db_to_gain(db);
        let track_idx = self.nav.track_cursor;
        self.edit_audio_clip(clip_idx, "clip gain", Some(UndoGesture::ClipGain { track_idx, clip_idx }), |a| {
            a.gain = gain;
        });
        self.flash(format!("clip gain {db:+.0} dB"));
    }

    /// Backspace in the clip's view, and a double click on its gain tag on
    /// the lanes: the clip's gain back to 0 dB, as the mixer's faders go
    /// back to their default.
    pub(crate) fn reset_clip_gain(&mut self, clip_idx: usize) {
        // Asked first on a frozen track, from the keys or the mouse alike.
        if self.audio_clip(clip_idx).is_none() || self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }
        let track_idx = self.nav.track_cursor;
        self.edit_audio_clip(clip_idx, "clip gain", Some(UndoGesture::ClipGain { track_idx, clip_idx }), |a| {
            a.gain = 1.0;
        });
        self.flash("clip gain 0 dB");
    }

    /// The keys an audio clip answers about following the tempo, on the
    /// held clip and in its view alike: `w`/`W` steps its sync on and back,
    /// `<`/`>` its tempo a BPM, `{`/`}` halves or doubles it — the roll's
    /// octave keys, an octave of tempo — and a digit types it. Answers
    /// whether the key was one of them.
    pub(crate) fn audio_clip_tempo_key(&mut self, clip_idx: usize, code: KeyCode) -> bool {
        if self.audio_clip(clip_idx).is_none() {
            return false;
        }
        match code {
            KeyCode::Char('w') => self.step_clip_sync(clip_idx, 1),
            KeyCode::Char('W') => self.step_clip_sync(clip_idx, -1),
            KeyCode::Char('<') => self.step_clip_tempo(clip_idx, -1, false),
            KeyCode::Char('>') => self.step_clip_tempo(clip_idx, 1, false),
            KeyCode::Char('{') => self.step_clip_tempo(clip_idx, -1, true),
            KeyCode::Char('}') => self.step_clip_tempo(clip_idx, 1, true),
            KeyCode::Char(c @ ('0'..='9' | '.')) => {
                let current = self.audio_clip(clip_idx).and_then(|a| a.bpm);
                self.open_tempo_field(super::stretch_ops::TempoField::Clip(clip_idx), current, Some(c));
            }
            _ => return false,
        }
        true
    }

    /// Change the clip's sync or tempo, giving it the song's tempo at the
    /// clip first when nothing has said what it was made at — what a
    /// recording was played to.
    fn edit_clip_tempo(&mut self, clip_idx: usize, label: &'static str, gesture: Option<UndoGesture>, edit: impl FnOnce(&mut AudioClip)) {
        let map = Arc::clone(&self.nav.tempo);
        let start = self.nav.current_track().and_then(|t| t.clips.get(clip_idx)).map_or(0, |c| c.start_tick);
        self.edit_audio_clip(clip_idx, label, gesture, |a| {
            a.ensure_tempo(&map, start);
            edit(a);
        });
        let Some(audio) = self.audio_clip(clip_idx) else { return };
        self.flash(format!("clip {}", phosphor_app::stretch::sync_words(audio.sync, audio.bpm)));
    }

    /// `w`/`W`: the next or previous way round. Round, not stopping at the
    /// end, so `w` alone reaches off — the deck has no `W`. Each step its
    /// own undo step: a sync is a choice, not a ride.
    fn step_clip_sync(&mut self, clip_idx: usize, steps: i32) {
        self.edit_clip_tempo(clip_idx, "clip sync", None, |a| a.sync = a.sync.cycle(steps));
    }

    /// `<`/`>` a BPM, `{`/`}` half or double — the pad's own steps.
    fn step_clip_tempo(&mut self, clip_idx: usize, delta: i32, stride: bool) {
        let track_idx = self.nav.track_cursor;
        self.edit_clip_tempo(clip_idx, "clip tempo", Some(UndoGesture::ClipTempo { track_idx, clip_idx }), |a| {
            a.bpm = a.bpm.map(|bpm| phosphor_app::stretch::step_bpm(bpm, delta, stride));
        });
    }

    /// The clip's recording was made at `bpm`, typed: a step of its own.
    pub(crate) fn set_clip_tempo(&mut self, clip_idx: usize, bpm: f64) {
        self.edit_clip_tempo(clip_idx, "clip tempo", None, |a| a.bpm = Some(bpm));
    }

    /// `i` on an audio track: hear its input while armed, or not.
    pub(crate) fn toggle_monitoring(&mut self) {
        let Some(on) = self.nav.toggle_monitor() else { return };
        let input = self.nav.current_track().map_or("in1", |t| phosphor_app::audio_track::setup::input_label(t.input));
        // The computer heard through Phosphor as well as from itself.
        if on && self.nav.current_track().is_some_and(|t| t.input.is_computer()) {
            return self.flash("monitoring on \u{b7} heard twice, a little late");
        }
        self.flash(if on {
            format!("monitoring on \u{b7} {input} is heard while the track is armed")
        } else {
            format!("monitoring off \u{b7} {input} records but is not heard")
        });
    }

    /// Once a frame: a clip on any input lights its meter for a while.
    pub(crate) fn poll_input_clips(&mut self) {
        let clipped: Vec<usize> = self
            .nav
            .tracks
            .iter()
            .filter_map(|t| {
                let handle = t.handle.as_ref()?;
                handle.input_clipped.swap(false, std::sync::atomic::Ordering::Relaxed).then_some(handle.id)
            })
            .collect();
        for id in clipped {
            self.nav.audio_setup.hold_clip(id);
        }
        let interface = self
            .nav
            .audio_setup
            .input
            .as_ref()
            .is_some_and(|i| i.status.clipped.swap(false, std::sync::atomic::Ordering::Relaxed));
        if interface {
            self.nav.audio_setup.hold_clip(INTERFACE);
        }
    }
}
