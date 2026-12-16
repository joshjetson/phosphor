//! One render: which recording, which way, along which warp — and the pure
//! function that makes it.
//!
//! A job is all a render needs, owned, so it can be carried to a worker
//! thread and made there; and [`Job::render`] is a function of the job
//! alone, so the same job made on the export's thread and on the live
//! worker gives the same samples. That is what lets an export of a song
//! with stretched loops equal what played.

use std::sync::Arc;

use phosphor_dsp::stretch::{beats, repitch, smooth, Warp};
use phosphor_plugin::sample::SamplePcm;

use super::SyncMode;
use crate::sampler::chop::onset::{OnsetCurve, DEFAULT_SENSITIVITY};
use crate::sampler::chop::Band;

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
pub enum Shape {
    /// One ratio through the whole buffer: a loop made at `from` played at
    /// `to`, both in hundredths of a BPM. A sampler pad's render.
    Tempo { from: u32, to: u32 },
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

impl RenderKey {
    /// The key of [`Job::for_tempo`]'s render, without making the job: what
    /// the once-a-frame pass compares, so a loop already on its render
    /// costs a few integer compares and nothing else.
    #[must_use]
    pub fn for_tempo(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, to: f64) -> Self {
        Self { source: Arc::as_ptr(source) as usize, mode, shape: Shape::Tempo { from: centi(from), to: centi(to) } }
    }

    /// Output frames per source frame of a tempo render: where a trim point
    /// lands in it.
    #[must_use]
    pub fn stretch(&self) -> f64 {
        match self.shape {
            Shape::Tempo { from, to } => f64::from(from) / f64::from(to.max(1)),
        }
    }
}

impl Job {
    /// The whole of `source`, made at `from` bpm, played `mode` at `to`.
    #[must_use]
    pub fn for_tempo(source: &Arc<SamplePcm>, mode: SyncMode, from: f64, to: f64) -> Self {
        let key = RenderKey::for_tempo(source, mode, from, to);
        Self { key, source: Arc::clone(source), warp: Warp::constant(source.frames(), key.stretch()) }
    }

    /// Make it. `keep_going` hears the fraction done and answers `false` to
    /// abandon the render, which then answers `None`.
    #[must_use]
    pub fn render(&self, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<SamplePcm> {
        let pcm = &*self.source;
        match self.key.mode {
            SyncMode::Off => Some(pcm.clone()),
            SyncMode::Beats => {
                // Cut where the chop would cut a break at its first
                // setting: the same detector, so a slice landed by a chop
                // starts on a hit this render moved exactly.
                let onsets: Vec<u64> = OnsetCurve::analyse(pcm, 0, pcm.frames(), Band::Full)
                    .pick(pcm, DEFAULT_SENSITIVITY)
                    .iter()
                    .map(|m| m.frame)
                    .collect();
                beats::render(pcm, &onsets, &self.warp, keep_going)
            }
            SyncMode::Smooth => smooth::render(pcm, &self.warp, keep_going),
            SyncMode::Repitch => repitch::render(pcm, &self.warp, keep_going),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(frames: usize) -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data: vec![0.0; frames], channels: 1, sample_rate: 48_000.0 })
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
        assert!((job.key.stretch() - 100.0 / 120.0).abs() < 1e-9);
    }
}
