//! App methods: loops and recordings following the song's tempo.
//!
//! The work is `phosphor_app::stretch`'s. This is the glue that runs it once
//! a frame — collect a render that has finished, bring every synced sound
//! up to date, ask for what is still missing — and hands the engine the
//! pads and clips whose sound changed. The audio thread only ever re-points
//! a pad or a clip at a buffer the UI already holds, through the same
//! commands every edit of them uses.

use super::*;

use phosphor_app::sampler::{PadRow, SamplerState};
use phosphor_app::state::InputModalKind;
use phosphor_app::stretch::{bpm_label, clamp_source_bpm, follow};
use phosphor_core::tempo_map::parse_bpm;

use crate::state::undo::UndoScope;

/// Whose tempo the "bpm" field is open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TempoField {
    /// The sampler layer under the panel's cursor.
    Layer,
    /// This audio clip on the cursor track.
    Clip(usize),
}

impl App {
    /// Once a frame: every synced pad and audio clip onto the renders for
    /// the song's tempo, as they become ready.
    ///
    /// The pass is a walk over the kit's layers and the audio clips, a few
    /// hundred at most, comparing keys, and it sends nothing unless
    /// something changed. Because it runs every frame, every road that
    /// changes what a sound should play — a tempo change, a sync or bpm
    /// turned, a sound loaded or chopped, a clip moved, an undo, a session
    /// opened — is followed by the same one, with nothing to remember.
    pub(crate) fn follow_tempo(&mut self) {
        self.stretch.poll();
        if self.stretch.take_failure() {
            self.flash("a loop could not be stretched \u{00b7} it plays at its own speed");
        }
        let map = Arc::clone(&self.nav.tempo);
        let song_bpm = map.base_bpm();
        let digest = phosphor_app::stretch::clip::digest(&map);
        let mut asks = follow::Asks::default();
        let mut pads_changed = Vec::new();
        let mut clips_changed = Vec::new();
        for (track_idx, track) in self.nav.tracks.iter_mut().enumerate() {
            if let Some(sampler) = track.sampler.as_deref_mut() {
                if follow::follow_sampler(sampler, song_bpm, &self.stretch, &mut asks) {
                    pads_changed.push(track_idx);
                }
            }
            for clip_idx in follow::follow_clips(&mut track.clips, &map, digest, &self.stretch, &mut asks) {
                clips_changed.push((track_idx, clip_idx));
            }
        }
        // The playground's loops follow by the same pass, and its files
        // land from their loader here.
        let mut playground = engine_build::Commands::new();
        let song = phosphor_app::playground::Song { tracks: &self.nav.tracks, tempo: &map };
        let said = self.nav.playground.follow(song, &self.stretch, &mut asks, &mut playground);
        self.send_built(|out| out.extend(playground));
        for words in said {
            self.flash(words);
        }
        self.stretch.want(asks.jobs, &asks.keys, std::time::Instant::now());
        for track_idx in pads_changed {
            let pads = self.nav.tracks[track_idx].sampler.as_deref().map(SamplerState::sounding_pads);
            if let Some(pads) = pads {
                self.sync_sampler_pads(track_idx, pads);
            }
        }
        for (track_idx, clip_idx) in clips_changed {
            let track = &self.nav.tracks[track_idx];
            if let (Some(mixer_id), Some(clip)) = (track.mixer_id, track.clips.get(clip_idx)) {
                self.send_built(|out| engine_build::clip_audio(mixer_id, clip_idx, clip, out));
            }
        }
    }

    /// Put back a track's renders from the table at once, before what was
    /// restored goes to the engine — an undo, a redo, a track brought back.
    ///
    /// Undo history keeps no renders (see `StateSlice::capture`), so a
    /// restored loop arrives with none. Left to the next frame's pass, the
    /// engine would be handed the plain recording first and the render a
    /// frame later: a loop that lurches. A render the table has is a lookup;
    /// one it lacks is asked for by that next pass, and until it lands the
    /// sound plays as before.
    pub(crate) fn resolve_follows(&mut self, track_idx: usize) {
        let map = Arc::clone(&self.nav.tempo);
        let digest = phosphor_app::stretch::clip::digest(&map);
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return };
        let mut asks = follow::Asks::default();
        if let Some(sampler) = track.sampler.as_deref_mut() {
            follow::follow_sampler(sampler, map.base_bpm(), &self.stretch, &mut asks);
        }
        follow::follow_clips(&mut track.clips, &map, digest, &self.stretch, &mut asks);
    }

    /// A digit (or a point) on a held `bpm`: the field, opened with it
    /// already typed — the number goes straight in, the way it does on
    /// any DAW's tempo box.
    pub(crate) fn open_layer_tempo_field(&mut self, first: char) {
        let current = match self.sampler_row() {
            Some(PadRow::Layer(layer)) => layer.bpm,
            _ => return,
        };
        self.open_tempo_field(TempoField::Layer, current, Some(first));
    }

    /// The field, for `target`, showing `current` as what Enter keeps.
    pub(crate) fn open_tempo_field(&mut self, target: TempoField, current: Option<f64>, first: Option<char>) {
        self.loop_tempo_for = Some(target);
        let shown = current.map_or_else(String::new, bpm_label);
        self.nav.input_modal.open_named(InputModalKind::LoopTempo, &shown);
        if let Some(first) = first {
            self.nav.input_modal.type_char(first);
        }
    }

    /// Enter in the field: the loop's tempo, by the ruler's own rules for a
    /// typed tempo, as one undo step.
    pub(crate) fn loop_tempo_typed(&mut self, text: &str) {
        let Some(target) = self.loop_tempo_for.take() else { return };
        let bpm = match parse_bpm(text) {
            Ok(centibpm) => clamp_source_bpm(f64::from(centibpm) / 100.0),
            Err(why) => return self.flash(format!("{why} \u{00b7} type the tempo again")),
        };
        let words = bpm_label(bpm);
        match target {
            TempoField::Layer => {
                let Some(track_idx) = self.cursor_sampler_track() else { return };
                let layer = self.nav.clip_view.sampler.layer;
                let before = self.nav.undo_checkpoint(UndoScope::Sampler { track_idx });
                let Some(sampler) = self.nav.tracks[track_idx].sampler.as_mut() else { return };
                let title = sampler.edit_title();
                let Some(sound) = sampler.edited_mut().and_then(|state| state.layers.get_mut(layer)) else { return };
                sound.bpm = Some(bpm);
                self.nav.commit_undo(before, "loop tempo");
                self.sync_sampler_edit(track_idx);
                self.flash(format!("{title} bpm: {words}"));
            }
            TempoField::Clip(clip_idx) => self.set_clip_tempo(clip_idx, bpm),
        }
    }

    /// The song's tempo and bar, as a loaded sound's guess is made against:
    /// the tempo pads follow, and how many quarter notes its first bar holds.
    pub(crate) fn guess_context(&self) -> (f64, f64) {
        let map = &self.nav.tempo;
        let quarters = map.signature_at(0).bar_ticks() as f64 / phosphor_core::transport::Transport::PPQ as f64;
        (map.base_bpm(), quarters)
    }
}
