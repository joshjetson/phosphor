//! Keeping every synced sound on the right render for the song's tempo.
//!
//! A sound's `sync` and its own `bpm` say what it should be playing; its
//! [`Follow`] is what it *is* playing. The pass here closes the gap: once a
//! frame for the live song, and once — synchronously — for every offline
//! render. A repitch needs no render, so it follows at once. A stretch
//! takes its render from [`super::Renders`] when one is ready and asks for
//! one when not; until it lands the sound **plays as it did before**, so a
//! tempo change never makes a loop jump in pitch or go silent, and the
//! swap happens at its next note.
//!
//! Pads follow the song's opening tempo. A pad can be struck anywhere, so
//! a song whose tempo changes would need a render per tempo; one tempo,
//! the song's own, keeps what plays and what an export renders the same.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use phosphor_core::tempo_map::TempoMap;
use phosphor_plugin::sample::SamplePcm;

use super::{Job, RenderKey, Renders, SyncMode};
use crate::sampler::{LayerState, SamplerState};
use crate::state::TrackState;

/// What a synced sound is playing in place of its recording.
///
/// Derived, never saved and never compared: it is rebuilt from `sync`,
/// `bpm` and the tempo whenever they change, and two layers that differ
/// only in it are the same layer to undo.
#[derive(Debug, Clone)]
pub struct Follow {
    /// The render's key; `None` for a repitch, which plays the recording.
    pub key: Option<RenderKey>,
    pub pcm: Arc<SamplePcm>,
    /// Output frames per recording frame: where a trim point lands in
    /// `pcm`. One for a repitch.
    pub stretch: f64,
    /// The voice's speed: the song's tempo over the loop's for a repitch,
    /// one for a render.
    pub speed: f32,
}

/// What a sound should be playing at `song_bpm`.
enum Want {
    /// Its own recording, as it is.
    Plain,
    Repitch(f32),
    /// The render under this key, made from `bpm`.
    Render(RenderKey, f64),
}

fn want(layer: &LayerState, source: &Arc<SamplePcm>, song_bpm: f64) -> Want {
    let Some(bpm) = layer.bpm else { return Want::Plain };
    if layer.sync == SyncMode::Off || super::job::centi(bpm) == super::job::centi(song_bpm) {
        return Want::Plain;
    }
    match layer.sync {
        SyncMode::Off => Want::Plain,
        SyncMode::Repitch => Want::Repitch((song_bpm / bpm) as f32),
        mode => Want::Render(RenderKey::for_tempo(source, mode, bpm, song_bpm), bpm),
    }
}

/// Bring one layer's follow up to date, finding renders through `lookup`
/// and adding any it lacks to `jobs`. Answers whether what the layer plays
/// changed.
fn follow_layer(
    layer: &mut LayerState,
    song_bpm: f64,
    lookup: &dyn Fn(&RenderKey) -> Option<Arc<SamplePcm>>,
    jobs: &mut Vec<Job>,
) -> bool {
    let Some(source) = layer.pcm.clone() else {
        return layer.follow.take().is_some();
    };
    let next = match want(layer, &source, song_bpm) {
        Want::Plain => None,
        Want::Repitch(speed) => Some(Follow { key: None, pcm: source, stretch: 1.0, speed }),
        Want::Render(key, bpm) => {
            if layer.follow.as_ref().is_some_and(|f| f.key == Some(key)) {
                return false;
            }
            match lookup(&key) {
                Some(pcm) => Some(Follow { key: Some(key), pcm, stretch: key.stretch(), speed: 1.0 }),
                None => {
                    if !jobs.iter().any(|j| j.key == key) {
                        jobs.push(Job::for_tempo(&source, layer.sync, bpm, song_bpm));
                    }
                    // Pending: plays as before.
                    return false;
                }
            }
        }
    };
    let same = match (&layer.follow, &next) {
        (None, None) => true,
        (Some(a), Some(b)) => a.key == b.key && Arc::ptr_eq(&a.pcm, &b.pcm) && a.speed == b.speed,
        _ => false,
    };
    layer.follow = next;
    !same
}

/// Whether a layer is waiting for a render: synced, and not yet playing
/// the one the tempo wants.
#[must_use]
pub fn is_pending(layer: &LayerState, song_bpm: f64) -> bool {
    let Some(source) = layer.pcm.as_ref() else { return false };
    match want(layer, source, song_bpm) {
        Want::Render(key, _) => layer.follow.as_ref().is_none_or(|f| f.key != Some(key)),
        _ => false,
    }
}

/// The live pass over one sampler. Answers whether anything it plays
/// changed — the pads then go to the engine again.
pub fn follow_sampler(state: &mut SamplerState, song_bpm: f64, renders: &Renders, jobs: &mut Vec<Job>) -> bool {
    let lookup = |key: &RenderKey| renders.get(key).cloned();
    let mut changed = false;
    for layer in state.all_layers_mut() {
        changed |= follow_layer(layer, song_bpm, &lookup, jobs);
    }
    changed
}

/// Every synced sound in `tracks` brought up to date *now*, rendering what
/// is missing on this thread — an export's, before its first block. Every
/// buffer shared by several sounds (a chop's slices) is rendered once.
/// Answers `false` when `cancel` was set part-way.
pub fn bring_current(tracks: &mut [TrackState], tempo: &TempoMap, cancel: &AtomicBool) -> bool {
    let song_bpm = tempo.base_bpm();
    let mut made: HashMap<RenderKey, Arc<SamplePcm>> = HashMap::new();
    // Twice: the first pass asks for what is missing, the second plays it.
    for _ in 0..2 {
        let mut jobs = Vec::new();
        for sampler in tracks.iter_mut().filter_map(|t| t.sampler.as_deref_mut()) {
            let lookup = |key: &RenderKey| made.get(key).cloned();
            for layer in sampler.all_layers_mut() {
                follow_layer(layer, song_bpm, &lookup, &mut jobs);
            }
        }
        for job in jobs {
            let Some(pcm) = job.render(&mut |_| !cancel.load(Ordering::Relaxed)) else {
                return false;
            };
            made.insert(job.key, Arc::new(pcm));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn loop_layer() -> LayerState {
        let pcm = Arc::new(SamplePcm { data: vec![0.25; 96_000], channels: 1, sample_rate: 48_000.0 });
        let mut layer = LayerState::from_wav(PathBuf::from("loop 100bpm.wav"), pcm);
        layer.sync = SyncMode::Beats;
        layer.bpm = Some(100.0);
        layer
    }

    fn no_renders(_: &RenderKey) -> Option<Arc<SamplePcm>> {
        None
    }

    #[test]
    fn a_pending_render_plays_as_before_and_is_asked_for_once() {
        let mut layer = loop_layer();
        let mut jobs = Vec::new();
        assert!(!follow_layer(&mut layer, 120.0, &no_renders, &mut jobs));
        assert!(layer.follow.is_none(), "a pending render changed what plays");
        assert!(is_pending(&layer, 120.0));
        assert!(!follow_layer(&mut layer.clone(), 120.0, &no_renders, &mut jobs));
        assert_eq!(jobs.len(), 1, "one buffer at one tempo was asked for twice");
        let engine = layer.engine_layer().unwrap();
        assert!(Arc::ptr_eq(&engine.pcm, layer.pcm.as_ref().unwrap()));
    }

    #[test]
    fn a_landed_render_is_played_with_its_trim_mapped() {
        let mut layer = loop_layer();
        layer.start_frame = 24_000;
        layer.end_frame = 72_000;
        let mut jobs = Vec::new();
        follow_layer(&mut layer, 120.0, &no_renders, &mut jobs);
        let render = Arc::new(jobs[0].render(&mut |_| true).unwrap());
        let ready = |_: &RenderKey| Some(Arc::clone(&render));
        assert!(follow_layer(&mut layer, 120.0, &ready, &mut Vec::new()));
        assert!(!is_pending(&layer, 120.0));
        let engine = layer.engine_layer().unwrap();
        assert!(Arc::ptr_eq(&engine.pcm, &render));
        assert_eq!((engine.start_frame, engine.end_frame), (20_000, 60_000));
        assert_eq!(engine.speed, 1.0);
        // The same tempo again changes nothing.
        assert!(!follow_layer(&mut layer, 120.0, &ready, &mut Vec::new()));
    }

    #[test]
    fn repitch_follows_at_once_and_off_lets_go() {
        let mut layer = loop_layer();
        layer.sync = SyncMode::Repitch;
        assert!(follow_layer(&mut layer, 125.0, &no_renders, &mut Vec::new()));
        let engine = layer.engine_layer().unwrap();
        assert_eq!(engine.speed, 1.25);
        assert_eq!(engine.end_frame, 96_000, "a repitch moved the trim");
        layer.sync = SyncMode::Off;
        assert_eq!(layer.engine_layer().unwrap().speed, 1.0, "off still played the old follow");
        assert!(follow_layer(&mut layer, 125.0, &no_renders, &mut Vec::new()));
        assert!(layer.follow.is_none());
    }

    #[test]
    fn at_its_own_tempo_a_loop_plays_its_recording() {
        let mut layer = loop_layer();
        let mut jobs = Vec::new();
        follow_layer(&mut layer, 100.0, &no_renders, &mut jobs);
        assert!(jobs.is_empty() && layer.follow.is_none());
    }

    /// The slices of one chopped break share one render.
    #[test]
    fn an_offline_pass_renders_a_shared_buffer_once() {
        let mut state = SamplerState::new();
        let layer = loop_layer();
        for (pad, (start, end)) in [(0usize, (0u64, 48_000u64)), (1, (48_000, 96_000))] {
            state.pads[pad].layers.push(LayerState { start_frame: start, end_frame: end, ..layer.clone() });
        }
        let mut track = TrackState::new("s", 0, false, phosphor_core::project::TrackKind::Instrument, Vec::new());
        track.sampler = Some(Box::new(state));
        let tracks = std::slice::from_mut(&mut track);
        assert!(bring_current(tracks, &TempoMap::constant(12_000), &AtomicBool::new(false)));
        let sampler = tracks[0].sampler.as_deref().unwrap();
        let (a, b) = (&sampler.pads[0].layers[0], &sampler.pads[1].layers[0]);
        let (fa, fb) = (a.follow.as_ref().unwrap(), b.follow.as_ref().unwrap());
        assert!(Arc::ptr_eq(&fa.pcm, &fb.pcm), "two renders of one break");
        assert_eq!(b.engine_layer().unwrap().start_frame, 40_000);
    }
}
