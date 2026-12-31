//! Listening to a recording through a band: the curve a transient chop's
//! cuts are picked from — the level detector's for the four bands of
//! frequencies, the spectral flux for `pitch`.
//!
//! Reading a band walks every frame once. A recording of a few seconds is
//! read as the setting changes, between two key presses; a long one — a
//! whole song sampled from a browser — is read on a thread of its own by a
//! [`Listening`], with its progress said and Esc to stop it, so the screen
//! never stalls. Either way the reading is the one function, [`Curve::read`].

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

use phosphor_plugin::sample::SamplePcm;

use super::markers::Marker;
use super::onset::OnsetCurve;
use super::pitch::FluxCurve;
use super::Band;
use crate::render::Progress;

/// Past this much audio a band is read on a thread of its own.
pub const LONG_SECONDS: f32 = 30.0;

/// One band of one region, read.
#[derive(Debug, Clone)]
pub enum Curve {
    Level(OnsetCurve),
    Flux(FluxCurve),
}

impl Curve {
    /// Read `start..end` of `pcm` through `band`, telling `keep_going` how
    /// many frames are read as it goes; `None` when it answers false.
    pub fn read(pcm: &SamplePcm, (start, end): (u64, u64), band: Band, keep_going: &mut dyn FnMut(u64) -> bool) -> Option<Self> {
        match band {
            Band::Pitch => FluxCurve::analyse(pcm, start, end, keep_going).map(Curve::Flux),
            band => OnsetCurve::analyse_watched(pcm, start, end, band, keep_going).map(Curve::Level),
        }
    }

    /// The cuts at `sensitivity`.
    pub fn pick(&self, pcm: &SamplePcm, sensitivity: f32) -> Vec<Marker> {
        match self {
            Self::Level(curve) => curve.pick(pcm, sensitivity),
            Self::Flux(curve) => curve.pick(pcm, sensitivity),
        }
    }
}

/// Whether `start..end` of `pcm` is long enough to be read on a thread.
#[must_use]
pub fn is_long(pcm: &SamplePcm, (start, end): (u64, u64)) -> bool {
    end.saturating_sub(start) as f32 > LONG_SECONDS * pcm.sample_rate.max(1.0)
}

/// A band being read on a thread of its own.
pub struct Listening {
    pub band: Band,
    thread: JoinHandle<Option<Curve>>,
    progress: Arc<Progress>,
    frames: u64,
}

impl std::fmt::Debug for Listening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listening").field("band", &self.band).finish_non_exhaustive()
    }
}

impl Listening {
    /// Start reading `region` of `pcm` through `band`.
    ///
    /// # Errors
    ///
    /// Words for a player when the thread cannot be started.
    pub fn start(pcm: Arc<SamplePcm>, region: (u64, u64), band: Band) -> Result<Self, String> {
        let progress = Arc::new(Progress::default());
        let watched = Arc::clone(&progress);
        let thread = std::thread::Builder::new()
            .name("phosphor-chop-listen".into())
            .spawn(move || {
                Curve::read(&pcm, region, band, &mut |done| {
                    watched.frames.store(done, Ordering::Relaxed);
                    !watched.cancel.load(Ordering::Relaxed)
                })
            })
            .map_err(|e| format!("the listening could not start: {e}"))?;
        Ok(Self { band, thread, progress, frames: region.1.saturating_sub(region.0).max(1) })
    }

    /// How far through it is, 0..=1.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        (self.progress.frames.load(Ordering::Relaxed) as f32 / self.frames as f32).clamp(0.0, 1.0)
    }

    /// Esc: stop it within a second of audio.
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// What it heard — waiting for it if it is still going — or `None`
    /// when it was stopped.
    #[must_use]
    pub fn outcome(self) -> Option<Curve> {
        self.thread.join().ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::chop::testkit::{boom_bap, SR};

    /// The thread hears what the screen would: the same cuts as a reading
    /// done in place.
    #[test]
    fn a_band_read_on_a_thread_is_the_band_read_in_place() {
        let pcm = Arc::new(boom_bap(SR).0);
        let region = (0, pcm.frames());
        for band in [Band::Full, Band::Low, Band::Pitch] {
            let here = Curve::read(&pcm, region, band, &mut |_| true).unwrap().pick(&pcm, 0.5);
            let job = Listening::start(Arc::clone(&pcm), region, band).unwrap();
            let there = job.outcome().unwrap().pick(&pcm, 0.5);
            assert_eq!(here, there, "{band:?}");
        }
    }

    /// Stopped, it hears nothing — and stops.
    #[test]
    fn a_stopped_listening_hears_nothing() {
        let pcm = Arc::new(SamplePcm { data: vec![0.1; 48_000 * 40], channels: 1, sample_rate: 48_000.0 });
        assert!(is_long(&pcm, (0, pcm.frames())));
        assert!(!is_long(&pcm, (0, 48_000)));
        let job = Listening::start(Arc::clone(&pcm), (0, pcm.frames()), Band::Pitch).unwrap();
        job.cancel();
        assert!(job.outcome().is_none());
    }
}
