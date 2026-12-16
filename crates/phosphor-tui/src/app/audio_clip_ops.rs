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
    fn audio_clip(&self, clip_idx: usize) -> Option<&AudioClip> {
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
        self.edit_audio_clip(clip_idx, "pick take", None, |a| a.active = active);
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
            KeyCode::Char('<') => self.step_clip_tempo(clip_idx, |bpm| bpm - 1.0),
            KeyCode::Char('>') => self.step_clip_tempo(clip_idx, |bpm| bpm + 1.0),
            KeyCode::Char('{') => self.step_clip_tempo(clip_idx, |bpm| bpm / 2.0),
            KeyCode::Char('}') => self.step_clip_tempo(clip_idx, |bpm| bpm * 2.0),
            KeyCode::Char(c @ ('0'..='9' | '.')) => {
                let current = self.audio_clip(clip_idx).and_then(|a| a.bpm);
                self.open_tempo_field(super::stretch_ops::TempoField::Clip(clip_idx), current, Some(c));
            }
            _ => return false,
        }
        true
    }

    /// The tempo the clip's recording was made at, from the song's at the
    /// clip when nothing has said it yet.
    fn clip_start_tempo(&self, clip_idx: usize) -> f64 {
        let start = self.nav.current_track().and_then(|t| t.clips.get(clip_idx)).map_or(0, |c| c.start_tick);
        self.nav.tempo.bpm_at(start)
    }

    fn step_clip_sync(&mut self, clip_idx: usize, steps: i32) {
        let start_bpm = self.clip_start_tempo(clip_idx);
        // Each step its own undo step: a sync is a choice, not a ride.
        self.edit_audio_clip(clip_idx, "clip sync", None, |a| {
            a.bpm.get_or_insert(start_bpm);
            a.sync = a.sync.step(steps);
        });
        let Some(audio) = self.audio_clip(clip_idx) else { return };
        self.flash(format!("clip {}", phosphor_app::stretch::sync_words(audio.sync, audio.bpm)));
    }

    fn step_clip_tempo(&mut self, clip_idx: usize, step: impl FnOnce(f64) -> f64) {
        let start_bpm = self.clip_start_tempo(clip_idx);
        let bpm = phosphor_app::stretch::clamp_source_bpm(step(self.audio_clip(clip_idx).and_then(|a| a.bpm).unwrap_or(start_bpm)));
        let track_idx = self.nav.track_cursor;
        self.set_clip_tempo(clip_idx, bpm, Some(UndoGesture::ClipTempo { track_idx, clip_idx }));
    }

    /// The clip's recording was made at `bpm` — one undo step a ride of
    /// `gesture`, or a step of its own when it was typed.
    pub(crate) fn set_clip_tempo(&mut self, clip_idx: usize, bpm: f64, gesture: Option<UndoGesture>) {
        self.edit_audio_clip(clip_idx, "clip tempo", gesture, |a| {
            a.bpm = Some(bpm);
        });
        let Some(audio) = self.audio_clip(clip_idx) else { return };
        self.flash(format!("clip {}", phosphor_app::stretch::sync_words(audio.sync, audio.bpm)));
    }

    /// `i` on an audio track: hear its input while armed, or not.
    pub(crate) fn toggle_monitoring(&mut self) {
        let Some(on) = self.nav.toggle_monitor() else { return };
        let input = self.nav.current_track().map_or("in1", |t| phosphor_app::audio_track::setup::input_label(t.input));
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
