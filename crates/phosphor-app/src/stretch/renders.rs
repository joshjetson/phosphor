//! Renders made beside the song and kept for the sounds that use them.
//!
//! The export's pattern (a thread, a progress counter, a cancel switch,
//! polled once a frame) with a queue in front of it, because tempo changes
//! come in runs: holding `+` asks for forty renders, and only the last one
//! is wanted. So a change to what is wanted waits a moment
//! ([`DEBOUNCE`]) before anything starts, a render nobody wants any more
//! is told to stop, and one runs at a time — the audio thread's cores are
//! the song's, and a Raspberry Pi has four.
//!
//! # Who holds what
//!
//! A finished render is kept here with the buffer it was made from, under
//! its [`RenderKey`]. The sounds that play it hold it too, in their own
//! state and in undo history, and so does the engine once it has been
//! handed over. A render is let go only when nothing but this table holds
//! it (`Arc::strong_count == 1`) and it is not among the few most recent —
//! kept so that an undo of a tempo change finds its render waiting. Every
//! free therefore happens here, on the UI thread: the engine's drops are
//! refcount decrements, the rule every buffer in the app lives by.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use phosphor_plugin::sample::SamplePcm;

use super::{Job, RenderKey};

/// How long what is wanted must hold still before a render starts.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// Renders nothing uses that are kept anyway, newest first.
const KEEP_UNUSED: usize = 8;

struct Done {
    /// Held so the key's address cannot be reused while the key is here.
    _source: Arc<SamplePcm>,
    pcm: Arc<SamplePcm>,
    stamp: u64,
}

struct Running {
    key: RenderKey,
    thread: JoinHandle<Option<SamplePcm>>,
    cancel: Arc<AtomicBool>,
    /// Thousandths done.
    progress: Arc<AtomicU32>,
    source: Arc<SamplePcm>,
}

/// The table of finished renders, and the one being made.
#[derive(Default)]
pub struct Renders {
    done: HashMap<RenderKey, Done>,
    running: Option<Running>,
    queue: Vec<Job>,
    /// The keys last asked for, and when that list last changed.
    wanted: HashSet<RenderKey>,
    changed_at: Option<Instant>,
    stamp: u64,
}

impl Renders {
    /// A finished render, if there is one.
    #[must_use]
    pub fn get(&self, key: &RenderKey) -> Option<&Arc<SamplePcm>> {
        self.done.get(key).map(|d| &d.pcm)
    }

    /// Everything that should be rendered now, asked once a frame.
    ///
    /// A list with something new on it restarts the wait; a render under
    /// way that is no longer on it is told to stop. When the list has
    /// held still for [`DEBOUNCE`] and nothing is running, the next job
    /// starts.
    pub fn want(&mut self, jobs: Vec<Job>, now: Instant) {
        let keys: HashSet<RenderKey> = jobs.iter().map(|j| j.key).collect();
        // Only something new restarts the wait. A list that shrank is
        // renders landing one after another, and the rest should follow
        // straight on.
        if !keys.is_subset(&self.wanted) {
            self.changed_at = Some(now);
        }
        if let Some(running) = &self.running {
            if !keys.contains(&running.key) {
                running.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.wanted = keys;
        let running = self.running.as_ref().map(|r| r.key);
        self.queue = jobs.into_iter().filter(|j| Some(j.key) != running && !self.done.contains_key(&j.key)).collect();
        let settled = self.changed_at.is_none_or(|at| now.duration_since(at) >= DEBOUNCE);
        if settled && self.running.is_none() && !self.queue.is_empty() {
            let job = self.queue.remove(0);
            self.start(job);
        }
    }

    fn start(&mut self, job: Job) {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        let (stop, done) = (Arc::clone(&cancel), Arc::clone(&progress));
        let (key, source) = (job.key, Arc::clone(&job.source));
        let thread = std::thread::Builder::new().name("phosphor-stretch".into()).spawn(move || {
            job.render(&mut |fraction| {
                done.store((fraction * 1000.0) as u32, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            })
        });
        // A thread that cannot start leaves the sound playing as it was,
        // and the next frame asks again.
        if let Ok(thread) = thread {
            self.running = Some(Running { key, thread, cancel, progress, source });
        }
    }

    /// Once a frame: collect a render that has finished. Answers whether
    /// one landed, which is the moment the sounds waiting for it can swap.
    pub fn poll(&mut self) -> bool {
        if !self.running.as_ref().is_some_and(|r| r.thread.is_finished()) {
            return false;
        }
        let Some(running) = self.running.take() else { return false };
        match running.thread.join() {
            Ok(Some(pcm)) => {
                self.stamp += 1;
                let done = Done { _source: running.source, pcm: Arc::new(pcm), stamp: self.stamp };
                self.done.insert(running.key, done);
                // A render landing is when another one stops being played:
                // the moment to let go of what nothing holds any more.
                self.forget_unused();
                true
            }
            // Cancelled, or the render panicked: nothing to keep, and a key
            // still wanted is queued again by the next frame's ask.
            _ => false,
        }
    }

    /// How far the render under way has got, 0..=1, or `None` when nothing
    /// is being made and nothing is waiting.
    #[must_use]
    pub fn progress(&self) -> Option<f32> {
        match &self.running {
            Some(r) => Some(r.progress.load(Ordering::Relaxed) as f32 / 1000.0),
            None => (!self.queue.is_empty()).then_some(0.0),
        }
    }

    /// Stop the render under way and everything queued.
    fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
        self.queue.clear();
    }

    /// Drop the renders only this table holds, past the newest few.
    fn forget_unused(&mut self) {
        let mut unused: Vec<(u64, RenderKey)> = self
            .done
            .iter()
            .filter(|(_, d)| Arc::strong_count(&d.pcm) == 1)
            .map(|(k, d)| (d.stamp, *k))
            .collect();
        if unused.len() <= KEEP_UNUSED {
            return;
        }
        unused.sort_unstable_by_key(|&(stamp, _)| std::cmp::Reverse(stamp));
        for (_, key) in unused.into_iter().skip(KEEP_UNUSED) {
            self.done.remove(&key);
        }
    }
}

impl Drop for Renders {
    /// Quitting: a render still going is told to stop rather than left to
    /// finish into nothing.
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stretch::SyncMode;

    fn loop_pcm() -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data: vec![0.25; 48_000], channels: 1, sample_rate: 48_000.0 })
    }

    fn wait_for(renders: &mut Renders) {
        for _ in 0..2_000 {
            if renders.poll() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the render never landed");
    }

    #[test]
    fn a_wanted_render_waits_for_the_list_to_settle_then_lands() {
        let source = loop_pcm();
        let job = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 120.0);
        let key = job.key;
        let mut renders = Renders::default();
        let t0 = Instant::now();
        renders.want(vec![job.clone()], t0);
        assert!(renders.running.is_none(), "started before the list settled");
        renders.want(vec![job], t0 + DEBOUNCE);
        assert!(renders.running.is_some());
        wait_for(&mut renders);
        assert_eq!(renders.get(&key).unwrap().frames(), 40_000);
    }

    #[test]
    fn a_render_nobody_wants_any_more_is_stopped() {
        let source = loop_pcm();
        let first = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 121.0);
        let mut renders = Renders::default();
        let t0 = Instant::now();
        renders.want(vec![first.clone()], t0);
        renders.want(vec![first], t0 + DEBOUNCE);
        let second = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 122.0);
        renders.want(vec![second], t0 + DEBOUNCE * 2);
        assert!(renders.running.as_ref().unwrap().cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn only_renders_nothing_holds_are_forgotten() {
        let source = loop_pcm();
        let mut renders = Renders::default();
        let mut held = Vec::new();
        for to in 0..12u32 {
            let job = Job::for_tempo(&source, SyncMode::Repitch, 100.0, 110.0 + f64::from(to));
            renders.stamp += 1;
            let pcm = Arc::new(job.render(&mut |_| true).unwrap());
            if to == 0 {
                held.push(Arc::clone(&pcm));
            }
            renders.done.insert(job.key, Done { _source: Arc::clone(&source), pcm, stamp: renders.stamp });
        }
        renders.forget_unused();
        // The held one, and the eight newest of the eleven nobody holds.
        assert_eq!(renders.done.len(), 1 + KEEP_UNUSED);
        assert!(renders.get(&Job::for_tempo(&source, SyncMode::Repitch, 100.0, 110.0).key).is_some());
    }
}
