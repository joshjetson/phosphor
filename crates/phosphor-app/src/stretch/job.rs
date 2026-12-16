//! One render: which recording, which way, along which warp — and the pure
//! function that makes it.
//!
//! A job is all a render needs, owned, so it can be carried to a worker
//! thread and made there; and [`Job::render`] is a function of the job
//! alone, so the same job made on the export's thread and on the live
//! worker gives the same samples. That is what lets an export of a song
//! with stretched loops equal what played.

use std::sync::Arc;

use phosphor_core::tempo_map::TempoMap;
use phosphor_dsp::stretch::{beats, repitch, smooth, Warp};
use phosphor_plugin::sample::SamplePcm;

use super::SyncMode;
use crate::sampler::chop::markers::Markers;
use crate::sampler::chop::onset::OnsetCurve;
use crate::sampler::chop::Band;

/// How finely `beats` cuts: every hit the chop's detector can hear.
const BEATS_SENSITIVITY: f32 = 1.0;

/// What a render is of, compared without touching the audio: the buffer by
/// identity, the way, and the shape of the warp.
///
/// Identity rather than contents, the rule every buffer in the app is
/// compared by (see [`crate::sampler::LayerState`]'s `PartialEq`). A key
/// can only stand for a live buffer, because whoever holds the key's render
/// in [`super::Renders`] holds the source too, so the address cannot be
/// reused while the key means anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderKey {
    source: usize,
    mode: SyncMode,
    shape: Shape,
}

/// The warp a render follows, as numbers that compare exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Shape {
    /// One ratio through the whole buffer: a loop made at `from` played at
    /// `to`, both in hundredths of a BPM. A pad's render, and a clip's in a
    /// song of one tempo.
    Tempo { from: u32, to: u32 },
    /// A recording made at `from`, heard from frame `skip` at tick `start`
    /// of a song whose tempos have this [`super::clip::digest`]: an audio
    /// clip following a map that changes.
    Map { from: u32, start: i64, skip: i64, map: u64 },
}

/// A render to make.
#[derive(Debug, Clone)]
pub struct Job {
    pub key: RenderKey,
    pub source: Arc<SamplePcm>,
    pub warp: Warp,
}

/// Hundredths of a BPM, the tempo map's own unit, so a key and a map agree
/// on when two tempos are the same tempo.
#[must_use]
pub fn centi(bpm: f64) -> u32 {
    (bpm * 100.0).round().max(0.0) as u32
}

/// Where `beats` cuts: every hit the chop's detector can hear, through
/// the whole band and through the top of it.
///
/// The chop's detector, turned all the way up. A chop picks the hits worth
/// a pad each; a stretch has to move every hit, or the one it missed rides
/// with the slice before it at the recording's spacing and lands off the
/// new grid. The top band is listened to as well because that is where a
/// hat under a ringing kick is a hit at all: across the whole band the
/// kick's tail hides its rise. Two cuts closer than a flam are one. Every
/// hit a chop finds is found here too, so a chop's slice still starts on
/// a hit this render moved exactly.
fn hits(pcm: &SamplePcm) -> Vec<u64> {
    let mut found: Vec<_> = [Band::Full, Band::High]
        .into_iter()
        .flat_map(|band| OnsetCurve::analyse(pcm, 0, pcm.frames(), band).pick(pcm, BEATS_SENSITIVITY))
        .collect();
    // In order, so where two bands heard one hit the earlier cut stands —
    // the chop's own marker list keeps them a flam apart.
    found.sort_by_key(|m| m.frame);
    let mut markers = Markers::new(0, pcm.frames(), pcm.sample_rate);
    markers.propose(found);
    markers.list().iter().map(|m| m.frame).collect()
}

impl RenderKey {
    /// The key of [`Job::for_tempo`]'s render, without making the job: what
    /// the once-a-frame pass compares, so a loop already on its render
    /// costs a few integer compares and nothing else.
    #[must_use]
    pub fn for_tempo(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, to: f64) -> Self {
        Self { source: Arc::as_ptr(source) as usize, mode, shape: Shape::Tempo { from: centi(from), to: centi(to) } }
    }

    /// The key of [`Job::for_clip`]'s render, the same way.
    #[must_use]
    pub fn for_clip(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, start: i64, skip: i64, map: u64) -> Self {
        Self { source: Arc::as_ptr(source) as usize, mode, shape: Shape::Map { from: centi(from), start, skip, map } }
    }

    /// Whether this is a render of `source`.
    #[must_use]
    pub fn is_of(&self, source: &Arc<SamplePcm>) -> bool {
        self.source == Arc::as_ptr(source) as usize
    }
}

/// Output frames per source frame of a loop made at `from` played at `to`,
/// in the hundredths both are keyed by.
#[must_use]
pub fn ratio(from: f64, to: f64) -> f64 {
    f64::from(centi(from)) / f64::from(centi(to).max(1))
}

impl Job {
    /// The whole of `source`, made at `from` bpm, played `mode` at `to`.
    #[must_use]
    pub fn for_tempo(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, to: f64) -> Self {
        Self {
            key: RenderKey::for_tempo(source, mode, from, to),
            source: Arc::clone(source),
            warp: Warp::constant(source.frames(), ratio(from, to)),
        }
    }

    /// The whole of `source`, made at `from` bpm and heard from frame
    /// `skip` at tick `start`, played `mode` along `map`.
    #[must_use]
    pub fn for_clip(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, start: i64, skip: i64, map: &TempoMap) -> Self {
        Self {
            key: RenderKey::for_clip(source, mode, from, start, skip, super::clip::digest(map)),
            source: Arc::clone(source),
            warp: super::clip::warp(map, start, skip, from, source.frames(), source.sample_rate),
        }
    }

    /// Make it. `keep_going` hears the fraction done and answers `false` to
    /// abandon the render, which then answers `None`.
    #[must_use]
    pub fn render(&self, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Made> {
        let pcm = &*self.source;
        let (made, warp) = match self.key.mode {
            SyncMode::Off => (Some(pcm.clone()), self.warp.clone()),
            SyncMode::Beats => {
                // Inside a slice the sound plays at its own speed, so the
                // render's own line, not the stretch's, is what a trim
                // point between two hits is moved by.
                let hits = hits(pcm);
                (beats::render(pcm, &hits, &self.warp, keep_going), beats::slice_warp(pcm.frames(), &hits, &self.warp))
            }
            SyncMode::Smooth => (smooth::render(pcm, &self.warp, keep_going), self.warp.clone()),
            SyncMode::Repitch => (repitch::render(pcm, &self.warp, keep_going), self.warp.clone()),
        };
        Some(Made { pcm: Arc::new(made?), warp })
    }
}

/// A finished render, and where every frame of the recording is in it.
#[derive(Debug, Clone)]
pub struct Made {
    pub pcm: Arc<SamplePcm>,
    pub warp: Warp,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(frames: usize) -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data: vec![0.0; frames], channels: 1, sample_rate: 48_000.0 })
    }

    #[test]
    fn every_hit_of_a_break_is_cut_even_a_hat_under_a_kick() {
        use crate::sampler::chop::testkit::{loop_at, PATTERN, SR};
        let pcm = loop_at(90.0, 2, SR);
        let step = f64::from(SR) * 60.0 / 90.0 / 4.0;
        let cuts = hits(&pcm);
        for bar in 0..2usize {
            for &(index, _) in PATTERN {
                let at = ((bar * 16 + index) as f64 * step).round() as u64;
                // A cut sits a little ahead of its hit, never after it.
                assert!(
                    cuts.iter().any(|&c| c <= at + 48 && at.saturating_sub(c) <= 480),
                    "no cut at step {index} of bar {bar} ({at}): {cuts:?}"
                );
            }
        }
        assert_eq!(cuts.len(), PATTERN.len() * 2, "a hit was cut twice: {cuts:?}");
    }

    #[test]
    fn a_key_is_the_buffer_the_way_and_the_tempos() {
        let a = pcm(48_000);
        let b = pcm(48_000);
        let job = Job::for_tempo(&a, SyncMode::Beats, 100.0, 120.0);
        assert_eq!(job.key, Job::for_tempo(&a, SyncMode::Beats, 100.0, 120.004).key, "a hundredth is the unit");
        assert_ne!(job.key, Job::for_tempo(&b, SyncMode::Beats, 100.0, 120.0).key, "another buffer, same key");
        assert_ne!(job.key, Job::for_tempo(&a, SyncMode::Smooth, 100.0, 120.0).key);
        assert_ne!(job.key, Job::for_tempo(&a, SyncMode::Beats, 100.0, 121.0).key);
        assert_eq!(job.warp.output_frames(), 40_000);
        assert!((ratio(100.0, 120.0) - 100.0 / 120.0).abs() < 1e-9);
    }
}
