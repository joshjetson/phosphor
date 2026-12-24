//! The playground as a session keeps it: its circles, its quantum and its
//! crossfader. Absent from every song that never used it, so those files
//! read and write byte for byte as they did.
//!
//! A file slot names its file as a sampler's layer does, and a file not
//! found keeps its slot — drawn in red — with its tempo and bars, ready for
//! the file to come back. A track slot names its track by its place in the
//! file's own track list, as a sidechain key does.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use phosphor_core::mixer::playground::Quantum;

use super::{PlaygroundState, SlotSource};
use crate::stretch::SyncMode;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionPlayground {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<SessionSlot>,
    /// The launch quantum's word; absent at a bar, the default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quantum: String,
    #[serde(default, skip_serializing_if = "crate::session::is_zero")]
    pub crossfader: f32,
    /// The bars an automatic mix takes; absent at the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix_bars: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSlot {
    pub name: String,
    /// A file slot's file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<u32>,
    /// A track slot's track, by its place in the file, and its clip by the
    /// tick it starts on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_tick: Option<i64>,
    /// The sync's word; absent at beats, the default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sync: String,
    #[serde(default, skip_serializing_if = "crate::session::is_false")]
    pub once: bool,
    /// A file's first downbeat, seconds in; absent at its very start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downbeat: Option<f64>,
    /// The link out of it, the circle it leads into by its place in this
    /// list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<SessionLink>,
    /// Where it stands on the canvas, across and down; absent until a
    /// circle of the song is moved, when the grid lays them out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u16; 2]>,
    /// Its own effects, as a track's chain is kept; absent with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<crate::session::SessionFx>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLink {
    pub to: usize,
    pub start: u32,
    pub mix: u32,
    pub plays: u32,
}

impl PlaygroundState {
    /// What a session writes: nothing for a playground never used.
    /// `position_of` turns a track's mixer id into its place in the file.
    #[must_use]
    pub fn to_session(&self, position_of: impl Fn(usize) -> Option<usize>) -> Option<SessionPlayground> {
        if self.is_empty() {
            return None;
        }
        let slots = self
            .slots
            .iter()
            .map(|slot| {
                let mut saved = SessionSlot {
                    name: slot.name.clone(),
                    file: None,
                    bpm: None,
                    bars: None,
                    track: None,
                    clip_tick: None,
                    sync: if slot.sync == SyncMode::Beats { String::new() } else { slot.sync.label().into() },
                    once: slot.once,
                    downbeat: (slot.downbeat > 0.0).then_some(slot.downbeat),
                    link: slot.link.and_then(|l| {
                        let to = self.index_of(l.to)?;
                        Some(SessionLink { to, start: l.start, mix: l.mix, plays: l.plays })
                    }),
                    at: slot.at.map(|p| [p.x, p.y]),
                    fx: crate::session::chain_to_session(&slot.fx),
                };
                match &slot.source {
                    SlotSource::File { path, bpm, bars, .. } => {
                        saved.file = Some(crate::sampler::session::portable_path(path));
                        (saved.bpm, saved.bars) = (Some(*bpm), Some(*bars));
                    }
                    SlotSource::Track { track, clip_start } => {
                        (saved.track, saved.clip_tick) = (position_of(*track), Some(*clip_start));
                    }
                }
                saved
            })
            .collect();
        Some(SessionPlayground {
            slots,
            quantum: if self.quantum == Quantum::default() { String::new() } else { self.quantum.label().into() },
            crossfader: self.crossfader,
            mix_bars: (self.mix_bars != super::decks::DEFAULT_MIX_BARS).then_some(self.mix_bars),
        })
    }

    /// Put the playground a session saved in place of this one — the
    /// meter the engine writes kept — its files read off the screen's
    /// thread, from `session_dir` first. `ids` are the mixer ids the file's
    /// tracks were given, in its order. The engine is told the settings
    /// in `out` — nothing for a song that never used the playground, which
    /// opens as it always did.
    pub fn restore(
        &mut self,
        saved: Option<&SessionPlayground>,
        (session_dir, ids): (&Path, &[Option<usize>]),
        song_bpm: f64,
        out: &mut crate::engine_build::Commands,
    ) {
        let meter = std::sync::Arc::clone(&self.meter);
        *self = Self::from_session(saved, session_dir, ids, song_bpm);
        self.meter = meter;
        if saved.is_some() {
            self.settings(out);
        }
    }

    fn from_session(saved: Option<&SessionPlayground>, session_dir: &Path, ids: &[Option<usize>], song_bpm: f64) -> Self {
        let mut state = Self::default();
        let Some(saved) = saved else { return state };
        state.quantum = if saved.quantum.is_empty() { Quantum::default() } else { Quantum::from_label(&saved.quantum) };
        state.crossfader = phosphor_core::mixer::playground::crossfader_position(saved.crossfader);
        state.mix_bars = saved.mix_bars.map_or(super::decks::DEFAULT_MIX_BARS, super::decks::mix_bars_held);
        for slot in &saved.slots {
            let source = match &slot.file {
                Some(file) => SlotSource::File {
                    path: PathBuf::from(file),
                    bpm: crate::stretch::clamp_source_bpm(slot.bpm.unwrap_or(song_bpm)),
                    bars: slot.bars.unwrap_or(1).max(1),
                    pcm: None,
                },
                // A track the file does not have any more is no track: the
                // slot stays, missing.
                None => SlotSource::Track {
                    track: slot.track.and_then(|at| ids.get(at).copied().flatten()).unwrap_or(usize::MAX),
                    clip_start: slot.clip_tick.unwrap_or(0),
                },
            };
            let index = state.add(slot.name.clone(), source);
            let added = &mut state.slots[index];
            added.sync = if slot.sync.is_empty() { SyncMode::Beats } else { SyncMode::from_label(&slot.sync) };
            added.once = slot.once;
            added.downbeat = slot.downbeat.filter(|d| d.is_finite()).unwrap_or(0.0).max(0.0);
            added.at = slot.at.map(|[x, y]| super::canvas::Place::new(x, y).moved(0, 0));
            // Every slot kept, as a track's are: one this build cannot play
            // passes the loop through, and is saved again as it was.
            added.fx = crate::session::chain_from_session(&slot.fx).0;
            if let SlotSource::File { path, .. } = &added.source {
                let found = crate::sampler::sidecar::find_layer_file(session_dir, path);
                let id = added.id;
                state.loader.start(id, found, None);
            }
        }
        // The links once every circle has its id: a link names its circle
        // by its place in the file, which is its place here.
        for (index, slot) in saved.slots.iter().enumerate() {
            let Some(l) = slot.link else { continue };
            let Some(to) = state.slots.get(l.to).map(|s| s.id).filter(|_| l.to != index) else { continue };
            let mix = super::decks::mix_bars_held(l.mix);
            state.slots[index].link = Some(super::chain::Link::held(to, l.start, mix, l.plays));
        }
        state.settle_places();
        state
    }
}
