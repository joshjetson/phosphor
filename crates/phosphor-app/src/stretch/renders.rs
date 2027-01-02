//! Renders made beside the song and kept for the sounds that use them.
//!
//! The export's pattern (a thread and a cancel switch, polled once a
//! frame) with a queue in front of it, because tempo changes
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use phosphor_plugin::sample::SamplePcm;

use super::job::Made;
use super::{Job, RenderKey};

/// How long what is wanted must hold still before a render starts.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// How much audio the renders nothing uses may hold, newest kept first —
/// enough for undoing a few tempo changes on a kit of long loops, and a
/// bound on what a session that stretches all evening ever costs.
const UNUSED_BYTES: usize = 128 << 20;

struct Done {
    /// Held so the key's address cannot be reused while the key is here —
    /// weakly, which keeps the address without keeping the recording: a
    /// render is derived and never saved, so it must not count as a use
    /// of the source's file when a save sweeps the sidecar.
    _source: Weak<SamplePcm>,
    made: Made,
    stamp: u64,
}

struct Running {
    key: RenderKey,
    thread: JoinHandle<Option<Made>>,
    cancel: Arc<AtomicBool>,
    source: Arc<SamplePcm>,
}

/// Where a pass over the song finds renders and asks for missing ones —
/// the live table, or an export's own.
pub trait Table {
    /// The finished render under `key`.
    fn made(&self, key: &RenderKey) -> Option<Made>;
    /// Whether `key` was already asked for — being made, waiting, or
    /// failed — so the pass need not build its job again.
    fn asked(&self, key: &RenderKey) -> bool;
}

/// The table of finished renders, and the one being made.
#[derive(Default)]
pub struct Renders {
    done: HashMap<RenderKey, Done>,
    running: Option<Running>,
    queue: Vec<Job>,
    /// The keys last asked for, and when that list last grew.
    wanted: HashSet<RenderKey>,
    changed_at: Option<Instant>,
    /// Renders that panicked: never asked for again this session, so one
    /// bad recording is not re-rendered every frame.
    failed: HashSet<RenderKey>,
    /// A failure not yet said on the screen.
    unsaid: bool,
    stamp: u64,
}

impl Table for Renders {
    fn made(&self, key: &RenderKey) -> Option<Made> {
        self.done.get(key).map(|d| d.made.clone())
    }

    fn asked(&self, key: &RenderKey) -> bool {
        self.wanted.contains(key) || self.failed.contains(key)
    }
}

impl Renders {
    /// Whether a render is under way or waiting to start: loops are about
    /// to change what they play and show.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }

    /// Everything that should be rendered now, asked once a frame: `jobs`
    /// new this frame, and `keys` already asked for and still wanted.
    ///
    /// A list with something new on it restarts the wait; a render under
    /// way that is no longer on it is told to stop. When the list has
    /// held still for [`DEBOUNCE`] and nothing is running, the next job
    /// starts.
    pub fn want(&mut self, jobs: Vec<Job>, keys: &[RenderKey], now: Instant) {
        let wanted: HashSet<RenderKey> = jobs.iter().map(|j| j.key).chain(keys.iter().copied()).collect();
        // Only something new restarts the wait. A list that shrank is
        // renders landing one after another, and the rest should follow
        // straight on.
        if !wanted.is_subset(&self.wanted) {
            self.changed_at = Some(now);
        }
        if let Some(running) = &self.running {
            if !wanted.contains(&running.key) {
                running.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.wanted = wanted;
        let running = self.running.as_ref().map(|r| r.key);
        self.queue.retain(|j| self.wanted.contains(&j.key));
        for job in jobs {
            let known = Some(job.key) == running
                || self.done.contains_key(&job.key)
                || self.failed.contains(&job.key)
                || self.queue.iter().any(|q| q.key == job.key);
            if !known {
                self.queue.push(job);
            }
        }
        let settled = self.changed_at.is_none_or(|at| now.duration_since(at) >= DEBOUNCE);
        if settled && self.running.is_none() && !self.queue.is_empty() {
            let job = self.queue.remove(0);
            self.start(job);
        }
    }

    fn start(&mut self, job: Job) {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let (key, source) = (job.key, Arc::clone(&job.source));
        let thread = std::thread::Builder::new()
            .name("phosphor-stretch".into())
            .spawn(move || job.render(&mut |_| !stop.load(Ordering::Relaxed)));
        // A thread that cannot start leaves the sound playing as it was,
        // and the next frame asks again.
        if let Ok(thread) = thread {
            self.running = Some(Running { key, thread, cancel, source });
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
            Ok(Some(made)) => {
                self.stamp += 1;
                let done = Done { _source: Arc::downgrade(&running.source), made, stamp: self.stamp };
                self.done.insert(running.key, done);
                // A render landing is when another one stops being played:
                // the moment to let go of what nothing holds any more.
                self.forget_unused();
                true
            }
            // Cancelled: nothing to keep, and a key still wanted is
            // queued again by the next frame's ask.
            Ok(None) => false,
            // The render panicked. The sound goes on playing as it was,
            // and the key is not asked for again.
            Err(_) => {
                self.failed.insert(running.key);
                self.unsaid = true;
                false
            }
        }
    }

    /// Whether a render has failed since this was last asked — once, for
    /// the one message that says so.
    pub fn take_failure(&mut self) -> bool {
        std::mem::take(&mut self.unsaid)
    }

    /// Stop the render under way and everything queued.
    fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
        self.queue.clear();
    }

    /// Drop the renders only this table holds, newest kept, past
    /// [`UNUSED_BYTES`] of them.
    fn forget_unused(&mut self) {
        let mut unused: Vec<(u64, RenderKey, usize)> = self
            .done
            .iter()
            .filter(|(_, d)| Arc::strong_count(&d.made.pcm) == 1)
            .map(|(k, d)| (d.stamp, *k, d.made.pcm.data.len() * std::mem::size_of::<f32>()))
            .collect();
        unused.sort_unstable_by_key(|&(stamp, _, _)| std::cmp::Reverse(stamp));
        let mut held = 0usize;
        for (_, key, bytes) in unused {
            held += bytes;
            if held > UNUSED_BYTES {
                self.done.remove(&key);
            }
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

    /// Polled as the frame loop polls it. The two minutes guard against a
    /// render that never lands; a busy machine only makes it poll longer.
    fn wait_for(renders: &mut Renders) {
        let guard = Instant::now() + Duration::from_secs(120);
        while !renders.poll() {
            assert!(Instant::now() < guard, "the render never landed");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_finished_render_does_not_keep_its_recordings_file_in_use() {
        let source = loop_pcm();
        let path = std::env::temp_dir().join(format!("phosphor-render-held-{}/audio-1.wav", std::process::id()));
        crate::audio_track::files::note(&path, &source);
        let mut renders = Renders::default();
        let job = Job::for_tempo(&source, SyncMode::Repitch, 100.0, 110.0);
        let made = Made { pcm: loop_pcm(), warp: job.warp.clone() };
        renders.done.insert(job.key, Done { _source: Arc::downgrade(&source), made, stamp: 1 });
        // The job asked for it goes too, as a finished job does.
        drop((source, job));
        assert!(!crate::audio_track::files::in_use(&path), "a derived render kept a deleted recording's file");
    }

    #[test]
    fn a_wanted_render_waits_for_the_list_to_settle_then_lands() {
        let source = loop_pcm();
        let job = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 120.0);
        let key = job.key;
        let mut renders = Renders::default();
        let t0 = Instant::now();
        renders.want(vec![job.clone()], &[], t0);
        assert!(renders.running.is_none(), "started before the list settled");
        assert!(renders.asked(&key));
        renders.want(Vec::new(), &[key], t0 + DEBOUNCE);
        assert!(renders.running.is_some(), "a job asked for by its key alone was lost");
        wait_for(&mut renders);
        assert_eq!(renders.made(&key).unwrap().pcm.frames(), 40_000);
    }

    #[test]
    fn a_render_nobody_wants_any_more_is_stopped() {
        let source = loop_pcm();
        let first = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 121.0);
        let mut renders = Renders::default();
        let t0 = Instant::now();
        renders.want(vec![first.clone()], &[], t0);
        renders.want(vec![first], &[], t0 + DEBOUNCE);
        let second = Job::for_tempo(&source, SyncMode::Smooth, 100.0, 122.0);
        renders.want(vec![second], &[], t0 + DEBOUNCE * 2);
        assert!(renders.running.as_ref().unwrap().cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn only_renders_nothing_holds_are_forgotten_past_the_budget() {
        let source = loop_pcm();
        let mut renders = Renders::default();
        // Three renders of 48 MB each: the budget keeps the newest two
        // that nothing holds, and the held one whatever its age.
        let big = |v: f32| Arc::new(SamplePcm { data: vec![v; 12 << 20], channels: 1, sample_rate: 48_000.0 });
        let mut held = None;
        for to in 0..4u32 {
            let job = Job::for_tempo(&source, SyncMode::Repitch, 100.0, 110.0 + f64::from(to));
            renders.stamp += 1;
            let made = Made { pcm: big(to as f32), warp: job.warp.clone() };
            if to == 0 {
                held = Some(Arc::clone(&made.pcm));
            }
            renders.done.insert(job.key, Done { _source: Arc::downgrade(&source), made, stamp: renders.stamp });
        }
        renders.forget_unused();
        assert_eq!(renders.done.len(), 3);
        assert!(renders.made(&Job::for_tempo(&source, SyncMode::Repitch, 100.0, 110.0).key).is_some(), "a held render went");
        assert!(renders.made(&Job::for_tempo(&source, SyncMode::Repitch, 100.0, 111.0).key).is_none(), "the oldest stayed");
        drop(held);
    }
}
