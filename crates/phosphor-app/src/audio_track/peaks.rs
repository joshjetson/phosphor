//! A recording's loudness at every zoom, for drawing it on the lanes.
//!
//! The lanes draw a clip's waveform every frame, at whatever zoom the
//! player has, over whatever part of the take the clip shows. Reading the
//! samples for that would be the whole take per frame — tens of millions of
//! them for a song-length recording. So each take is reduced once to a
//! pyramid: the loudest sample in every block of [`BLOCK`] frames, then in
//! every four of those, and so on up. Any span of the take is then the
//! loudest of a handful of entries from the level whose blocks are just
//! finer than the span — constant work per column, however long the take
//! and however far out the zoom.
//!
//! The pyramids are made on a worker thread of their own — a long take is
//! milliseconds of reading, which the screen's thread cannot spend — and
//! kept per take on the drawing thread, keyed by the buffer itself and let
//! go of when it is: a take deleted and its undo step gone takes its
//! pyramid with it.

use std::cell::RefCell;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use phosphor_plugin::sample::SamplePcm;

/// Frames under one entry of the finest level.
pub const BLOCK: u64 = 256;

/// How many entries of one level make one of the next.
const FAN: u64 = 4;

/// One take, reduced.
#[derive(Debug, Clone)]
pub struct Peaks {
    /// `levels[k][i]` is the loudest sample, either channel, in frames
    /// `i * BLOCK * FAN^k .. (i + 1) * BLOCK * FAN^k`.
    levels: Vec<Vec<f32>>,
    frames: u64,
    /// The loudest sample anywhere — what a drawing normalises by.
    pub peak: f32,
}

impl Peaks {
    /// Reduce `pcm`: one pass over its samples.
    #[must_use]
    pub fn of(pcm: &SamplePcm) -> Self {
        let channels = usize::from(pcm.channels.max(1));
        let frames = pcm.frames();
        let finest: Vec<f32> = pcm
            .data
            .chunks(BLOCK as usize * channels)
            .map(|block| block.iter().fold(0.0f32, |m, s| m.max(s.abs())))
            .collect();
        let peak = finest.iter().copied().fold(0.0f32, f32::max);
        let mut levels = vec![finest];
        while levels.last().is_some_and(|l| l.len() > 1) {
            let coarser = levels[levels.len() - 1]
                .chunks(FAN as usize)
                .map(|group| group.iter().copied().fold(0.0f32, f32::max))
                .collect();
            levels.push(coarser);
        }
        Self { levels, frames, peak }
    }

    /// The loudest sample in frames `from..to` — to the resolution of the
    /// level whose blocks are just finer than the span, so it may reach a
    /// block past either end. Nothing outside the take is loud.
    #[must_use]
    pub fn peak(&self, from: i64, to: i64) -> f32 {
        let from = from.max(0) as u64;
        let to = (to.max(0) as u64).min(self.frames);
        if to <= from {
            return 0.0;
        }
        let span = to - from;
        let mut level = 0usize;
        let mut size = BLOCK;
        while level + 1 < self.levels.len() && size * FAN * 2 <= span {
            level += 1;
            size *= FAN;
        }
        let entries = &self.levels[level];
        let first = (from / size) as usize;
        let last = (to.div_ceil(size) as usize).min(entries.len());
        entries[first.min(last)..last].iter().copied().fold(0.0f32, f32::max)
    }
}

/// Finished pyramids, each with the take it was made for.
type Finished = Vec<(Weak<SamplePcm>, Arc<Peaks>)>;

/// Pyramids finished by the worker, waiting for the drawing thread to take
/// them, and the worker's inbox — made the first time a take is asked for.
struct Worker {
    inbox: Mutex<Sender<Arc<SamplePcm>>>,
    done: Arc<Mutex<Finished>>,
}

fn worker() -> &'static Worker {
    static WORKER: OnceLock<Worker> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (inbox, requests) = std::sync::mpsc::channel::<Arc<SamplePcm>>();
        let done: Arc<Mutex<Finished>> = Arc::default();
        let finished = Arc::clone(&done);
        let _ = std::thread::Builder::new().name("phosphor-peaks".into()).spawn(move || {
            for pcm in requests {
                let peaks = Arc::new(Peaks::of(&pcm));
                if let Ok(mut finished) = finished.lock() {
                    finished.push((Arc::downgrade(&pcm), peaks));
                }
            }
        });
        Worker { inbox: Mutex::new(inbox), done }
    })
}

thread_local! {
    /// Every take drawn on this thread, while it lives.
    static CACHE: RefCell<Finished> = const { RefCell::new(Vec::new()) };
    /// Takes handed to the worker and not back yet.
    static ASKED: RefCell<Vec<Weak<SamplePcm>>> = const { RefCell::new(Vec::new()) };
}

/// Alive as well as at the same address: a freed take's address can be
/// handed to the next recording.
fn same(held: &Weak<SamplePcm>, pcm: &Arc<SamplePcm>) -> bool {
    held.strong_count() > 0 && held.as_ptr() == Arc::as_ptr(pcm)
}

/// The pyramid for `pcm`, or `None` while it is being made.
///
/// Never made here: a song-length take is tens of millions of samples, a
/// stall of milliseconds on the thread that draws the screen. The first ask
/// hands the take to a worker of its own; the drawing draws a placeholder
/// and asks again next frame. Takes that no longer exist are let go of
/// whenever a finished pyramid comes in.
#[must_use]
pub fn of(pcm: &Arc<SamplePcm>) -> Option<Arc<Peaks>> {
    let cached = |pcm: &Arc<SamplePcm>| {
        CACHE.with(|cache| cache.borrow().iter().find(|(held, _)| same(held, pcm)).map(|(_, p)| Arc::clone(p)))
    };
    if let Some(peaks) = cached(pcm) {
        return Some(peaks);
    }
    let arrived = take_arrived(&worker().done);
    if !arrived.is_empty() {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.retain(|(held, _)| held.strong_count() > 0);
            cache.extend(arrived.into_iter().filter(|(held, _)| held.strong_count() > 0));
        });
        ASKED.with(|asked| asked.borrow_mut().retain(|held| held.strong_count() > 0 && !is_cached(held)));
        if let Some(peaks) = cached(pcm) {
            return Some(peaks);
        }
    }
    let asked = ASKED.with(|asked| asked.borrow().iter().any(|held| same(held, pcm)));
    if !asked {
        if let Ok(inbox) = worker().inbox.lock() {
            let _ = inbox.send(Arc::clone(pcm));
        }
        ASKED.with(|asked| asked.borrow_mut().push(Arc::downgrade(pcm)));
    }
    None
}

/// The finished pyramids this thread asked for, out of `done`. Another
/// thread drawing takes of its own (a test beside this one) finds its own
/// still waiting there; one whose take has gone since is let go of, so
/// nothing waits for a thread that will never ask.
fn take_arrived(done: &Mutex<Finished>) -> Finished {
    let mine = |held: &Weak<SamplePcm>| ASKED.with(|asked| asked.borrow().iter().any(|a| Weak::ptr_eq(a, held)));
    done.lock()
        .map(|mut done| {
            let (mine, theirs): (Finished, Finished) = std::mem::take(&mut *done).into_iter().partition(|(held, _)| mine(held));
            *done = theirs.into_iter().filter(|(held, _)| held.strong_count() > 0).collect();
            mine
        })
        .unwrap_or_default()
}

/// Whether a take drawn on this thread is still waiting for its pyramid:
/// its placeholder turns into a waveform when the worker is done. Takes
/// that have gone since no longer count.
#[must_use]
pub fn pending() -> bool {
    ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        asked.retain(|held| held.strong_count() > 0);
        !asked.is_empty()
    })
}

/// Whether this thread's cache holds a pyramid for the take `held` names.
fn is_cached(held: &Weak<SamplePcm>) -> bool {
    CACHE.with(|cache| cache.borrow().iter().any(|(c, _)| Weak::ptr_eq(c, held)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(data: Vec<f32>, channels: u16) -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data, channels, sample_rate: 48_000.0 })
    }

    #[test]
    fn a_span_reads_its_loudest_sample_at_any_length() {
        let mut data = vec![0.01f32; 1_000_000];
        data[500_000] = -0.8;
        data[10] = 0.3;
        let peaks = Peaks::of(&pcm(data, 1));
        assert!((peaks.peak - 0.8).abs() < 1e-6);
        assert!((peaks.peak(499_000, 501_000) - 0.8).abs() < 1e-6, "a short span missed the peak");
        assert!((peaks.peak(0, 1_000_000) - 0.8).abs() < 1e-6, "the whole take missed it");
        assert!((peaks.peak(0, 100) - 0.3).abs() < 1e-6);
        // Far from both, the level of the rest — to the nearest block.
        assert!((peaks.peak(200_000, 300_000) - 0.01).abs() < 1e-6);
        assert_eq!(peaks.peak(2_000_000, 3_000_000), 0.0, "past the end is not silence");
        assert_eq!(peaks.peak(-500, -1), 0.0);
    }

    #[test]
    fn both_channels_count() {
        let peaks = Peaks::of(&pcm(vec![0.1, -0.6, 0.2, 0.0], 2));
        assert!((peaks.peak(0, 2) - 0.6).abs() < 1e-6);
    }

    /// The first ask is answered later, off this thread; once the worker
    /// is done the same pyramid comes back every time.
    #[test]
    fn a_take_is_reduced_once_off_the_drawing_thread() {
        let take = pcm(vec![0.5; 10_000], 1);
        let mut first = of(&take);
        // A guard against a worker that never answers, long enough for one
        // queued behind every other test's takes: never a timing.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while first.is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
            first = of(&take);
        }
        let first = first.expect("the worker never reduced the take");
        assert!(Arc::ptr_eq(&first, &of(&take).unwrap()), "the take was reduced twice");
        assert!((first.peak - 0.5).abs() < 1e-6);
    }

    /// A thread takes only the pyramids it asked for; another thread's
    /// still waits for it, and one whose take has gone is let go of rather
    /// than kept for ever.
    #[test]
    fn a_thread_takes_its_own_pyramids_and_a_gone_take_is_let_go() {
        let (mine, theirs, gone) = (pcm(vec![0.1], 1), pcm(vec![0.2], 1), pcm(vec![0.3], 1));
        ASKED.with(|asked| asked.borrow_mut().push(Arc::downgrade(&mine)));
        let finished = |p: &Arc<SamplePcm>| (Arc::downgrade(p), Arc::new(Peaks::of(p)));
        let done = Mutex::new(vec![finished(&mine), finished(&theirs), finished(&gone)]);
        drop(gone);
        let arrived = take_arrived(&done);
        assert_eq!(arrived.len(), 1);
        assert!(same(&arrived[0].0, &mine));
        let left = done.lock().unwrap();
        assert_eq!(left.len(), 1, "the gone take's pyramid was kept");
        assert!(same(&left[0].0, &theirs));
    }
}
