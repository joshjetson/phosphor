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
use phosphor_dsp::retune::Edit;
use phosphor_dsp::stretch::{beats, repitch, smooth, Warp};
use phosphor_plugin::sample::SamplePcm;

use super::SyncMode;
use crate::retune::TakeNotes;
use crate::sampler::chop::bands::mono_at;
use crate::sampler::chop::markers::{ms_to_frames, Marker, Markers};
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
    /// A take sung again with its notes moved, as notes with this
    /// [`crate::retune::TakeNotes::digest`] move them — no tempo at all: the
    /// take editor's render, which a stretch then follows like a take.
    Pitch { notes: u64 },
}

/// A render to make.
#[derive(Debug, Clone)]
pub struct Job {
    pub key: RenderKey,
    pub source: Arc<SamplePcm>,
    pub warp: Warp,
    /// For a take sung again, its notes as the renderer takes them.
    pub pitch: Option<Arc<Vec<Edit>>>,
}

/// Hundredths of a BPM, the tempo map's own unit, so a key and a map agree
/// on when two tempos are the same tempo.
#[must_use]
pub fn centi(bpm: f64) -> u32 {
    (bpm * 100.0).round().max(0.0) as u32
}

/// Where `beats` cuts: every hit there is, and the beat grid where there
/// are too few — so a `beats` render always follows the tempo.
///
/// Three listeners, kept a flam apart by the chop's own marker list:
///
/// - the chop's detector turned all the way up, through the whole band and
///   the top band — the top because a hat under a ringing kick only rises
///   there. A chop picks the hits worth a pad each; a stretch has to move
///   every one, or the one it missed rides with the slice before it at the
///   recording's spacing and lands off the new grid;
/// - [`sharp_hits`], for what the chop's detector passes over on purpose:
///   a click a few milliseconds long, gone before its weight is measured;
/// - when all that finds fewer than one hit every two beats, a cut on every
///   beat of the recording's own tempo `bpm`. A loop of held chords has no
///   hits to move, and without cuts it would play at its own speed whatever
///   the song does.
///
/// Every hit a chop finds is found here too, so a chop's slice still starts
/// on a hit this render moved exactly.
fn hits(pcm: &SamplePcm, bpm: f64) -> Vec<u64> {
    let mut found: Vec<Marker> = [Band::Full, Band::High]
        .into_iter()
        .flat_map(|band| OnsetCurve::analyse(pcm, 0, pcm.frames(), band).pick(pcm, BEATS_SENSITIVITY))
        .chain(sharp_hits(pcm))
        .collect();
    // In order, so where two listeners heard one hit the earlier cut stands.
    found.sort_by_key(|m| m.frame);
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let beat = rate * 60.0 / bpm.max(1.0);
    let beats = pcm.frames() as f64 / beat;
    if (found.len() as f64) * 2.0 < beats {
        // After the hits, so a beat a flam from a hit yields to it.
        found.extend((1..beats.ceil() as u64).map(|k| Marker::at(pcm, (k as f64 * beat).round() as u64, 0.0, false)));
    }
    let mut markers = Markers::new(0, pcm.frames(), pcm.sample_rate);
    markers.propose(found);
    markers.list().iter().map(|m| m.frame).collect()
}

/// How far ahead of a sharp attack its cut goes — the chop's own lead-in.
const SHARP_LEAD_MS: f32 = 1.5;

/// Attacks too short for the chop's detector: a millisecond-by-millisecond
/// peak that jumps to four times the loudest of the ten milliseconds before
/// it, and reaches a tenth of the recording's loudest. The cut sits a
/// moment ahead of the first sample that reaches a quarter of that peak.
/// O(frames).
fn sharp_hits(pcm: &SamplePcm) -> Vec<Marker> {
    let frames = pcm.frames();
    let hop = ms_to_frames(1.0, pcm.sample_rate).max(1);
    let peaks: Vec<f32> = (0..frames.div_ceil(hop))
        .map(|h| (h * hop..((h + 1) * hop).min(frames)).fold(0.0f32, |m, f| m.max(mono_at(pcm, f).abs())))
        .collect();
    let loudest = peaks.iter().fold(0.0f32, |m, &p| m.max(p));
    let lead = ms_to_frames(SHARP_LEAD_MS, pcm.sample_rate);
    (1..peaks.len())
        .filter(|&h| {
            let before = peaks[h.saturating_sub(10)..h].iter().fold(0.0f32, |m, &p| m.max(p));
            peaks[h] >= loudest * 0.1 && peaks[h] >= before * 4.0
        })
        .map(|h| {
            let from = h as u64 * hop;
            let attack = (from..(from + hop).min(frames)).find(|&f| mono_at(pcm, f).abs() >= peaks[h] * 0.25).unwrap_or(from);
            Marker::at(pcm, attack.saturating_sub(lead), 0.0, false)
        })
        .collect()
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

    /// The key of [`Job::for_pitch`]'s render, the same way.
    #[must_use]
    pub fn for_pitch(source: &Arc<SamplePcm>, notes: &TakeNotes) -> Self {
        Self { source: Arc::as_ptr(source) as usize, mode: SyncMode::Off, shape: Shape::Pitch { notes: notes.digest() } }
    }

    /// The tempo the recording was made at; none for a take sung again.
    fn made_at_bpm(&self) -> f64 {
        match self.shape {
            Shape::Tempo { from, .. } | Shape::Map { from, .. } => f64::from(from) / 100.0,
            Shape::Pitch { .. } => 0.0,
        }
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
            pitch: None,
        }
    }

    /// The take `source` sung again with `notes` moved: its own length,
    /// every frame where it was.
    #[must_use]
    pub fn for_pitch(source: &Arc<SamplePcm>, notes: &TakeNotes) -> Self {
        Self {
            key: RenderKey::for_pitch(source, notes),
            source: Arc::clone(source),
            warp: Warp::constant(source.frames(), 1.0),
            pitch: Some(Arc::new(notes.edits())),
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
            pitch: None,
        }
    }

    /// Make it. `keep_going` hears the fraction done and answers `false` to
    /// abandon the render, which then answers `None`.
    #[must_use]
    pub fn render(&self, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Made> {
        if let Some(edits) = &self.pitch {
            // Heard first — once, whoever asks — then sung again.
            let analysis = crate::retune::analyses::hear(&self.source, &mut |f| keep_going(f * 0.5))?;
            let sung = phosphor_dsp::retune::render(&self.source, &analysis, edits, &mut |f| keep_going(0.5 + f * 0.5))?;
            return Some(Made { pcm: Arc::new(sung), warp: self.warp.clone() });
        }
        let pcm = &*self.source;
        let (made, warp) = match self.key.mode {
            SyncMode::Off => (Some(pcm.clone()), self.warp.clone()),
            SyncMode::Beats => {
                // Inside a slice the sound plays at its own speed, so the
                // render's own line, not the stretch's, is what a trim
                // point between two hits is moved by.
                let hits = hits(pcm, self.key.made_at_bpm());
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
        let cuts = hits(&pcm, 90.0);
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

    /// Clicks five milliseconds long, one a beat at 100: every one is cut,
    /// just ahead of it.
    #[test]
    fn a_click_a_few_milliseconds_long_is_a_hit() {
        let beat = 28_800usize;
        let mut data = vec![0.0f32; beat * 16];
        for k in 0..16 {
            for i in 0..240 {
                data[k * beat + i] = (i as f32 * 0.5).sin() * 0.8;
            }
        }
        let pcm = SamplePcm { data, channels: 1, sample_rate: 48_000.0 };
        let cuts = hits(&pcm, 100.0);
        for k in 1..16u64 {
            let at = k * beat as u64;
            assert!(cuts.iter().any(|&c| c <= at && at - c <= 120), "no cut before click {k}: {cuts:?}");
        }
    }

    /// Held chords have no hits; the beat grid of the loop's own tempo
    /// cuts them instead, so they still follow the song.
    #[test]
    fn a_loop_with_no_hits_is_cut_on_its_beats() {
        let data: Vec<f32> = (0..96_000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        let pcm = SamplePcm { data, channels: 1, sample_rate: 48_000.0 };
        let cuts = hits(&pcm, 120.0);
        assert_eq!(cuts.len(), 4, "{cuts:?}");
        for (k, &c) in cuts.iter().skip(1).enumerate() {
            assert!(c.abs_diff((k as u64 + 1) * 24_000) <= 48, "{cuts:?}");
        }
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
