//! Spreading the audio thread's work over the machine's other cores.
//!
//! [`Workers`] is a small pool of threads that wait for the audio thread to
//! hand them a batch of independent jobs — one per track, say — and run them
//! alongside it. [`Workers::for_each`] returns only when every job in the
//! batch has finished, so whatever the jobs wrote is ready for the audio
//! thread to read the moment it returns.
//!
//! It is built for the callback, so nothing on its path allocates or takes a
//! lock:
//!
//! * The audio thread works too. It claims jobs from the same counter the
//!   workers do, so a worker that is slow to wake costs only the share of
//!   the batch it would have done, never a missed deadline by itself.
//! * A job is claimed with one compare-and-swap on a word that names the
//!   batch as well as the job, so a worker that wakes late can never take a
//!   job from a batch that has already finished and run it against the next
//!   batch's data.
//! * Every worker is called in only when a block has work enough to share.
//!   After a light block, a batch starts on the audio thread and the
//!   workers it can use, woken as scouts: each goes back to sleep the
//!   moment it finds no job, rather than spin. Whichever thread finishes a
//!   job calls the block shared — the workers then spin between its
//!   batches — as soon as it looks set to take an eighth of its length. A heavy block has
//!   every worker called at the start of each block that follows, until a
//!   run of light blocks lets them go. A stopped song, an empty one, or a
//!   few quiet tracks cost what one thread costs and a wake-up or two.
//!   Called in, a worker spins only briefly for the next batch of the same
//!   block, and goes back to sleep when the block is over
//!   ([`Workers::rest`]) rather than burn a core waiting for the next one.
//! * Whether a batch is shared, and how far, never changes what it makes:
//!   every job writes only what is its own, so the same jobs come out the
//!   same on one thread or on eight.
//! * A job that panics is caught where it ran and raised again on the audio
//!   thread once the whole batch has finished, which is where it would have
//!   been raised before there were workers, and never while another job
//!   could still be reading the batch.
//!
//! With no workers — a single-core machine, or `PHOSPHOR_AUDIO_THREADS=1` —
//! `for_each` runs the jobs in order on the caller, which is exactly what
//! the code did before this module existed.

use std::any::Any;
use std::cell::Cell;
use std::marker::PhantomData;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};

/// The most threads the audio work is spread over, the audio thread
/// included. Past this a block's tracks are too few to share out.
const MAX_THREADS: usize = 8;

/// What share of a block's length a worker spins for the next batch before
/// it sleeps: a sixteenth, meant to bridge the mixer's short serial
/// stretches between the batches of one block, and far short of the gap to
/// the next block. A worker that slept is woken by the next batch that
/// wants it, a system call's worth later.
const SPIN_SHARE: u64 = 16;

/// What share of a block's length its jobs may take between them before
/// every worker is called in to share them: an eighth. Below it the audio
/// thread and the scouts make the block with most of its time to spare, and
/// doing so is cheaper than the waking — an unpark is a system call, and
/// woken workers spin while the block lasts. Measured on
/// an M1 Max: an empty song takes about one percent of a block, a stopped
/// five-synth song ringing out its reverb five to ten; the engine tests'
/// busy song takes a fifth or more, and is shared as it was before this
/// rule.
const HELP_SHARE: u64 = 8;

/// How many light blocks running it takes, after a heavy one, before blocks
/// stop being shared from their first job. A song that is heavy only every
/// other block — a beat that lands on alternate blocks — stays shared.
const EAGER_HOLD: u8 = 8;

/// The block length assumed until the first [`Workers::rest`] says what it
/// is: 128 frames at 48 kHz.
const FIRST_BLOCK: Duration = block_length(128, 48_000);

/// How long `frames` frames last at `rate`.
const fn block_length(frames: usize, rate: u32) -> Duration {
    let rate = if rate == 0 { 1 } else { rate as u64 };
    Duration::from_nanos(frames as u64 * 1_000_000_000 / rate)
}

/// How many times the caller checks for a batch to finish before it starts
/// yielding its core. Under real-time scheduling a thread of equal priority
/// is never pre-empted, so a worker that landed on the caller's own core
/// could otherwise wait behind the caller's spinning forever.
const WAIT_SPINS: u32 = 2_000;

/// How many threads to spread the audio over: every core, up to
/// [`MAX_THREADS`], or what `PHOSPHOR_AUDIO_THREADS` says. One means none
/// but the audio thread.
#[must_use]
pub fn audio_threads() -> usize {
    let asked = std::env::var("PHOSPHOR_AUDIO_THREADS").ok().and_then(|v| v.parse::<usize>().ok());
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    asked.unwrap_or(cores).clamp(1, MAX_THREADS)
}

// ── The ticket ──
//
// One word: the batch number in the high 32 bits, the batch's job count in
// the next 16, and the next unclaimed job in the low 16.

const COUNT_LIMIT: usize = u16::MAX as usize;

fn pack(round: u32, count: usize, next: usize) -> u64 {
    (u64::from(round) << 32) | ((count as u64) << 16) | next as u64
}

fn unpack(ticket: u64) -> (u32, usize, usize) {
    ((ticket >> 32) as u32, ((ticket >> 16) & 0xFFFF) as usize, (ticket & 0xFFFF) as usize)
}

/// A batch's job, as a thin pointer the workers can load atomically.
struct Job {
    data: *const (),
    call: unsafe fn(*const (), usize),
}

impl Job {
    fn new<F: Fn(usize) + Sync>(f: &F) -> Self {
        unsafe fn call<F: Fn(usize) + Sync>(data: *const (), index: usize) {
            (*data.cast::<F>())(index);
        }
        Self { data: (f as *const F).cast(), call: call::<F> }
    }
}

struct Shared {
    ticket: AtomicU64,
    job: AtomicPtr<Job>,
    done: AtomicUsize,
    /// Nanoseconds the batch's finished jobs took between them, whichever
    /// thread ran them, and the longest of them: see [`Shared::typical`].
    busy: AtomicU64,
    longest: AtomicU64,
    /// Nanoseconds the block's earlier batches came to, and the line the
    /// block may reach before every worker is called: set as each batch is
    /// published, so whichever thread finishes a job can make the call.
    before: AtomicU64,
    line: AtomicU64,
    /// This batch has called every worker it can use.
    called: AtomicBool,
    /// The workers, for waking them from whichever thread makes the call.
    threads: OnceLock<Box<[Thread]>>,
    /// The block is over: a worker with nothing to do sleeps at once
    /// instead of spinning. Cleared when the workers are woken.
    resting: AtomicBool,
    /// Nanoseconds a worker spins for the next batch: [`SPIN_SHARE`] of
    /// the last block's length.
    spin_for: AtomicU64,
    stop: AtomicBool,
    /// Set when a job panicked, so the audio thread only touches the lock
    /// below on the way to re-raising it.
    panicked: AtomicBool,
    panic: Mutex<Option<Box<dyn Any + Send>>>,
    #[cfg(test)]
    allocations: AtomicU64,
}

impl Shared {
    /// What one of the batch's finished jobs typically takes, in
    /// nanoseconds: their mean leaving out the longest, so that one job
    /// pre-empted mid-way, or one heavy track, does not stand for the rest.
    /// `None` until two have finished — counting `finishing`, jobs whose
    /// time is in but which are not yet counted done.
    fn typical(&self, finishing: usize) -> Option<u64> {
        let finished = (self.done.load(Ordering::Acquire) + finishing) as u64;
        (finished >= 2).then(|| {
            let rest = self.busy.load(Ordering::Relaxed).saturating_sub(self.longest.load(Ordering::Relaxed));
            rest / (finished - 1)
        })
    }

    /// What the batch looks set to cost on one thread: its typical job
    /// times its `count` jobs.
    fn projected(&self, count: usize, finishing: usize) -> Option<u64> {
        self.typical(finishing).map(|job| job.saturating_mul(count as u64))
    }

    /// Wake every worker the batch of `count` jobs can use, once.
    fn call_all(&self, count: usize) {
        if self.called.swap(true, Ordering::AcqRel) {
            return;
        }
        self.resting.store(false, Ordering::Release);
        for thread in self.threads.get().into_iter().flatten().take(count - 1) {
            thread.unpark();
        }
    }

    /// Claim and run jobs from batch `round` until none are left. After
    /// each, whichever thread ran it calls every worker in if the block now
    /// looks set to pass the line — so a long job the audio thread took
    /// first does not stop the call being made while it runs.
    fn work(&self, round: u32) {
        loop {
            let ticket = self.ticket.load(Ordering::Acquire);
            let (r, count, next) = unpack(ticket);
            if r != round || next >= count {
                return;
            }
            let claimed = pack(r, count, next + 1);
            if self
                .ticket
                .compare_exchange_weak(ticket, claimed, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                continue;
            }
            // The batch cannot finish while this job is unfinished, so the
            // job it was published with is still alive.
            let job = unsafe { &*self.job.load(Ordering::Acquire) };
            // A clock read either side, which is no system call where the
            // engine runs: the commpage on macOS, the vDSO on Linux, the
            // performance counter on Windows.
            let started = Instant::now();
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| unsafe { (job.call)(job.data, next) })) {
                if let Ok(mut slot) = self.panic.lock() {
                    slot.get_or_insert(payload);
                }
                self.panicked.store(true, Ordering::Release);
            }
            let took = nanos(started.elapsed());
            self.busy.fetch_add(took, Ordering::Relaxed);
            self.longest.fetch_max(took, Ordering::Relaxed);
            // Judged before this job counts as done: until then the batch
            // cannot finish, so every figure read here is still this batch's
            // and not the next one's.
            if next + 1 < count && !self.called.load(Ordering::Relaxed) {
                let block = self.projected(count, 1).map(|batch| batch.saturating_add(self.before.load(Ordering::Relaxed)));
                if block.is_some_and(|block| block >= self.line.load(Ordering::Relaxed)) {
                    self.call_all(count);
                }
            }
            self.done.fetch_add(1, Ordering::Release);
        }
    }
}

/// A pool of threads the audio work is shared with. See the module notes.
pub struct Workers {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    round: Cell<u32>,
    /// Nanoseconds a block's jobs may come to before every worker is
    /// called in: [`HELP_SHARE`] of the last block's length.
    help_after: Cell<u64>,
    /// [`Workers::set_help_after`]'s fixed line, in place of the share.
    pinned: Option<u64>,
    /// Nanoseconds this block's finished batches came to, each counted as
    /// its typical job times its jobs.
    block_busy: Cell<u64>,
    /// This block shares every batch from its first job. See
    /// [`Workers::rest`].
    eager: Cell<bool>,
    /// Light blocks still to go before the help is let go: [`EAGER_HOLD`]
    /// after a heavy block, down one for each light one.
    hold: Cell<u8>,
}

impl Workers {
    /// A pool spreading work over `threads` threads in all: the caller and
    /// `threads - 1` workers, started here. Never call this on the audio
    /// thread — starting threads is exactly what it must not do.
    ///
    /// With `realtime`, the audio's block size and sample rate, each worker
    /// asks to be scheduled as real-time audio when it starts. See
    /// [`crate::realtime`].
    #[must_use]
    pub fn new(threads: usize, realtime: Option<(u32, u32)>) -> Self {
        let shared = Arc::new(Shared {
            ticket: AtomicU64::new(0),
            job: AtomicPtr::new(std::ptr::null_mut()),
            done: AtomicUsize::new(0),
            busy: AtomicU64::new(0),
            longest: AtomicU64::new(0),
            before: AtomicU64::new(0),
            line: AtomicU64::new(0),
            called: AtomicBool::new(false),
            threads: OnceLock::new(),
            // Nothing to do until the first batch that needs them.
            resting: AtomicBool::new(true),
            spin_for: AtomicU64::new(nanos(FIRST_BLOCK) / SPIN_SHARE),
            stop: AtomicBool::new(false),
            panicked: AtomicBool::new(false),
            panic: Mutex::new(None),
            #[cfg(test)]
            allocations: AtomicU64::new(0),
        });
        let threads: Vec<JoinHandle<()>> = (1..threads.max(1))
            .filter_map(|n| {
                let shared = Arc::clone(&shared);
                std::thread::Builder::new()
                    .name(format!("phosphor-audio-{n}"))
                    .spawn(move || {
                        if let Some((frames, rate)) = realtime {
                            crate::realtime::promote_current_thread(frames, rate);
                        }
                        worker(&shared);
                    })
                    .ok()
            })
            .collect();
        let _ = shared.threads.set(threads.iter().map(|t| t.thread().clone()).collect());
        Self {
            shared,
            threads,
            round: Cell::new(0),
            help_after: Cell::new(nanos(FIRST_BLOCK) / HELP_SHARE),
            pinned: None,
            block_busy: Cell::new(0),
            eager: Cell::new(false),
            hold: Cell::new(0),
        }
    }

    /// Let a block's jobs come to `after` before every worker is called in,
    /// whatever the block's length, in place of the usual eighth of it. The
    /// tests that prove sharing never changes the sound hold it at zero
    /// (every batch shared from its first job) and at [`Duration::MAX`]
    /// (nothing ever shared, not even with the scouts: every job on the
    /// caller, as with no workers).
    pub fn set_help_after(&mut self, after: Duration) {
        self.pinned = Some(nanos(after));
        self.help_after.set(nanos(after));
    }

    /// The block just made, `frames` frames at `rate`, is over. The workers
    /// sleep until the next batch that needs them, and whether recent
    /// blocks needed them decides whether the next one asks from its first
    /// job. Cheap enough to call after every block.
    pub fn rest(&self, frames: usize, rate: u32) {
        let block = block_length(frames, rate);
        let line = self.pinned.unwrap_or(nanos(block) / HELP_SHARE);
        self.help_after.set(line);
        let busy = self.block_busy.replace(0);
        // Shared from its first job, a block must look clearly heavy to
        // count as heavy: small jobs spread over cores take longer between
        // them than on one (a stopped five-synth song's took about half as
        // long again), so a light song that was shared would otherwise look
        // heavy for as long as it stayed shared.
        let bar = if self.eager.get() { line.saturating_mul(2) } else { line };
        let hold = if busy >= bar { EAGER_HOLD } else { self.hold.get().saturating_sub(1) };
        self.hold.set(hold);
        self.eager.set(hold > 0);
        self.shared.spin_for.store(nanos(block) / SPIN_SHARE, Ordering::Relaxed);
        self.shared.resting.store(true, Ordering::Release);
    }

    /// How many threads the work is spread over, the caller included.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.threads.len() + 1
    }

    /// Run `job(0)` to `job(count - 1)`, spread over the pool, and return
    /// when every one has finished. The jobs run in no particular order and
    /// at the same time as each other, so each must touch only what is its
    /// own (see [`EachMut`]).
    pub fn for_each<F: Fn(usize) + Sync>(&self, count: usize, job: &F) {
        // A pool held at never sharing runs its jobs on the caller, as one
        // with no workers does: published, a batch could still be picked up
        // by a worker woken for an earlier one and only now getting a core.
        if self.threads.is_empty() || count < 2 || self.help_after.get() == u64::MAX {
            (0..count).for_each(job);
            return;
        }
        assert!(count <= COUNT_LIMIT, "a batch of {count} jobs");
        let shared = &*self.shared;
        let published = Job::new(job);
        let round = self.round.get().wrapping_add(1);
        self.round.set(round);
        let before = self.block_busy.get();
        let line = self.help_after.get();
        shared.done.store(0, Ordering::Relaxed);
        shared.busy.store(0, Ordering::Relaxed);
        shared.longest.store(0, Ordering::Relaxed);
        shared.before.store(before, Ordering::Relaxed);
        shared.line.store(line, Ordering::Relaxed);
        shared.called.store(false, Ordering::Relaxed);
        shared.job.store((&published as *const Job).cast_mut(), Ordering::Release);
        shared.ticket.store(pack(round, count, 0), Ordering::Release);
        if self.eager.get() || before >= line {
            shared.call_all(count);
        } else {
            // A light block so far: every worker the batch can use wakes as
            // a scout. Each takes a job if one is left, so heavy first jobs
            // — a song whose top strips are big synths — all start at once,
            // and any of them can call the block shared once the jobs say
            // it is heavy. They wake with the block still at rest, so each
            // sleeps again the moment it finds no job instead of spinning:
            // a light batch costs a wake-up per worker, not a spin.
            for scout in self.threads.iter().take(count - 1) {
                scout.thread().unpark();
            }
        }
        shared.work(round);
        let mut spins = 0u32;
        while shared.done.load(Ordering::Acquire) < count {
            if spins < WAIT_SPINS {
                spins += 1;
                std::hint::spin_loop();
            } else {
                std::thread::yield_now();
            }
        }
        shared.job.store(std::ptr::null_mut(), Ordering::Release);
        // The block's cost so far counts this batch as its typical job times
        // its jobs, so one pre-empted job cannot make a light block heavy.
        self.block_busy.set(before.saturating_add(shared.projected(count, 0).unwrap_or(0)));
        if shared.panicked.swap(false, Ordering::Acquire) {
            if let Some(payload) = shared.panic.lock().ok().and_then(|mut slot| slot.take()) {
                resume_unwind(payload);
            }
        }
    }

    /// Allocations made on the workers' own threads, for the tests that hold
    /// the audio path to never calling the allocator.
    #[cfg(test)]
    pub(crate) fn worker_allocations(&self) -> u64 {
        self.shared.allocations.load(Ordering::Relaxed)
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        for thread in &self.threads {
            thread.thread().unpark();
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn worker(shared: &Shared) {
    #[cfg(test)]
    crate::alloc_count::count_into(&shared.allocations);
    // This thread exists only to make audio, so it flushes subnormals for its
    // whole life, matching the audio thread inside its blocks: a job must
    // come out the same whichever thread runs it. See `crate::denormal`.
    let _no_denormals = crate::denormal::NoDenormals::new();
    let mut seen = 0u32;
    loop {
        // Spin for the next batch of this block for a while, then sleep:
        // the time a clock read, every so many spins, says.
        let waiting = Instant::now();
        let window = Duration::from_nanos(shared.spin_for.load(Ordering::Relaxed));
        let mut spins = 0u32;
        let mut spun_out = false;
        loop {
            if shared.stop.load(Ordering::Acquire) {
                return;
            }
            let (round, _, _) = unpack(shared.ticket.load(Ordering::Acquire));
            if round != seen {
                seen = round;
                break;
            }
            spins = spins.wrapping_add(1);
            if !spun_out && spins.is_multiple_of(64) {
                spun_out = waiting.elapsed() >= window;
            }
            if !spun_out && !shared.resting.load(Ordering::Acquire) {
                std::hint::spin_loop();
            } else {
                std::thread::park();
            }
        }
        shared.work(seen);
    }
}

fn nanos(span: Duration) -> u64 {
    u64::try_from(span.as_nanos()).unwrap_or(u64::MAX)
}

/// A slice lent out to a batch one element per job: job `i` gets element
/// `i`, mutably, and nothing else.
pub struct EachMut<'a, T> {
    ptr: *mut T,
    len: usize,
    _borrow: PhantomData<&'a mut [T]>,
}

// SAFETY: each element goes to one job (see `get`), and `T: Send` means it
// may be used from whichever thread runs that job.
unsafe impl<T: Send> Sync for EachMut<'_, T> {}

impl<'a, T> EachMut<'a, T> {
    pub fn new(slice: &'a mut [T]) -> Self {
        Self { ptr: slice.as_mut_ptr(), len: slice.len(), _borrow: PhantomData }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Element `index`.
    ///
    /// # Safety
    ///
    /// No two live borrows of the same index: in a [`Workers::for_each`]
    /// batch, call it only with the job's own index.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self, index: usize) -> &mut T {
        assert!(index < self.len);
        &mut *self.ptr.add(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// Run a batch of `count` jobs in which every job runs `each`, and then
    /// each of the first `held` holds its thread until `until` jobs in all
    /// have started. Jobs are claimed in order, so the held ones are the
    /// first out, and a job that starts while they are held started on
    /// another thread: the batch proves by construction that the work
    /// reached that many threads at once, rather than sleeping and hoping.
    /// Answers whether every held job saw its company come; the ten
    /// seconds a held job gives up after guard against a hang — a pool
    /// that never shares fails on them — and are never a timing.
    fn meet(workers: &Workers, count: usize, (held, until): (usize, u32), each: impl Fn(usize) + Sync) -> bool {
        let started = AtomicU32::new(0);
        let alone = AtomicBool::new(false);
        workers.for_each(count, &|i| {
            started.fetch_add(1, Ordering::SeqCst);
            each(i);
            if i < held {
                let guard = Instant::now() + Duration::from_secs(10);
                // Yielding, so the threads it waits on get a core even on
                // a machine with one.
                while started.load(Ordering::SeqCst) < until {
                    if Instant::now() > guard {
                        alone.store(true, Ordering::SeqCst);
                        break;
                    }
                    std::thread::yield_now();
                }
            }
        });
        !alone.load(Ordering::SeqCst)
    }

    /// Every thread of the pool at work at once, so each has started and
    /// none can turn up late for a later batch by starting only then; then
    /// light blocks, as a stopped song makes, to settle the pool at rest.
    fn settle(workers: &Workers) {
        let all = workers.threads();
        assert!(meet(workers, all, (all, all as u32), |_| {}), "a worker never started");
        for _ in 0..20 {
            workers.for_each(16, &|_| {});
            workers.rest(128, 48_000);
        }
    }

    #[test]
    fn every_job_runs_exactly_once() {
        let workers = Workers::new(4, None);
        for count in [0usize, 1, 2, 3, 7, 64, 1000] {
            let hits: Vec<AtomicU32> = (0..count).map(|_| AtomicU32::new(0)).collect();
            workers.for_each(count, &|i| {
                hits[i].fetch_add(1, Ordering::Relaxed);
            });
            assert!(hits.iter().all(|h| h.load(Ordering::Relaxed) == 1), "batch of {count}");
        }
    }

    /// Thousands of batches back to back, the way blocks arrive: none
    /// overlaps the next, and every job's write is visible on return.
    #[test]
    fn batches_follow_each_other_cleanly() {
        let workers = Workers::new(4, None);
        let mut cells = vec![0u64; 16];
        for round in 1..=5_000u64 {
            let each = EachMut::new(&mut cells);
            workers.for_each(each.len(), &|i| {
                // SAFETY: the job's own index.
                let cell = unsafe { each.get(i) };
                *cell += round;
            });
            let expected: u64 = (1..=round).sum();
            assert!(cells.iter().all(|&c| c == expected), "round {round}");
        }
    }

    #[test]
    fn the_work_really_is_shared() {
        let workers = Workers::new(4, None);
        if workers.threads() < 2 {
            return; // a machine that could not start a worker
        }
        let seen = Mutex::new(std::collections::HashSet::new());
        for _ in 0..20 {
            let met = meet(&workers, 32, (1, 2), |_| {
                seen.lock().unwrap().insert(std::thread::current().id());
            });
            assert!(met, "no other thread took a job while the first was held");
        }
        assert!(seen.lock().unwrap().len() > 1, "every job ran on one thread");
    }

    /// The worker threads flush subnormals to zero, as the caller does
    /// inside its guard: a job must compute the same thing whichever thread
    /// claims it, or the mix would depend on which one was awake.
    #[test]
    fn every_thread_flushes_subnormals_like_the_caller() {
        use crate::denormal::NoDenormals;
        use std::hint::black_box;
        if !NoDenormals::available() {
            return;
        }
        let workers = Workers::new(4, None);
        if workers.threads() < 2 {
            return; // a machine that could not start a worker
        }
        let _caller = NoDenormals::new();
        let seen = Mutex::new(std::collections::HashSet::new());
        let kept = AtomicU32::new(0);
        for _ in 0..20 {
            let met = meet(&workers, 32, (1, 2), |_| {
                if black_box(f32::MIN_POSITIVE) * black_box(0.5) != 0.0 {
                    kept.fetch_add(1, Ordering::Relaxed);
                }
                seen.lock().unwrap().insert(std::thread::current().id());
            });
            assert!(met, "no other thread took a job while the first was held");
        }
        assert!(seen.lock().unwrap().len() > 1, "every job ran on one thread");
        assert_eq!(kept.load(Ordering::Relaxed), 0, "a job ran with subnormals switched on");
    }

    /// Blocks of little work — a stopped song, an empty one — never call
    /// the block shared, so the scouts sleep again instead of spinning, and
    /// the pool is left at rest. Judged on the typical job, not the
    /// slowest, so a job pre-empted on a busy machine does not count; the
    /// allowance is for the rare batch where two are.
    #[test]
    fn cheap_blocks_leave_the_pool_at_rest() {
        let workers = Workers::new(4, None);
        let mut called = 0;
        for _ in 0..2_000 {
            for _ in 0..3 {
                workers.for_each(8, &|_| {});
                called += u32::from(workers.shared.called.load(Ordering::Acquire));
            }
            workers.rest(128, 48_000);
        }
        assert!(called < 60, "{called} cheap batches of 6000 called the block shared");
        assert!(!workers.eager.get(), "cheap blocks left the pool sharing from the start");
    }

    /// Heavy first jobs after a light run all start together: none waits
    /// for another to end. Each of the first three holds its thread until
    /// all three have started, which only three threads at once can do.
    #[test]
    fn heavy_first_jobs_all_start_at_once() {
        let workers = Workers::new(8, None);
        if workers.threads() < 4 {
            return; // a machine that could not start the workers
        }
        settle(&workers);
        assert!(meet(&workers, 16, (3, 3), |_| {}), "a heavy first job waited for another to end");
    }

    /// A long first job never runs alone, even straight after a run of
    /// light blocks: held until another job starts, it is let go by one.
    #[test]
    fn a_long_first_job_is_overlapped() {
        let workers = Workers::new(8, None);
        if workers.threads() < 2 {
            return; // a machine that could not start a worker
        }
        settle(&workers);
        assert!(meet(&workers, 16, (1, 2), |_| {}), "no job started while the first one ran");
    }

    /// A song heavy only every other block stays shared from the first job
    /// of each heavy block, and its long first jobs are overlapped. The
    /// heavy blocks' other jobs sleep: a sleep never ends early, so those
    /// blocks are heavy however busy the machine.
    #[test]
    fn alternating_light_and_heavy_blocks_stay_shared() {
        let workers = Workers::new(4, None);
        if workers.threads() < 2 {
            return; // a machine that could not start a worker
        }
        for pair in 0..10 {
            if pair > 0 {
                assert!(workers.eager.get(), "pair {pair}: a light block let the help go");
            }
            let met = meet(&workers, 8, (1, 2), |i| {
                if i > 0 {
                    std::thread::sleep(Duration::from_micros(300));
                }
            });
            workers.rest(128, 48_000);
            assert!(met, "pair {pair}: the long first job ran alone");
            workers.for_each(8, &|_| {});
            workers.rest(128, 48_000);
        }
    }

    /// A heavy block gets help from the first job of the next, light blocks
    /// let it go only after a run of them — and a pool told never to ask
    /// keeps every job on the caller however long they take. The line is
    /// held at 50 ms, so the heavy block's sleeps (which never end early)
    /// always cross it and no empty job, however the machine stalls it,
    /// looks heavy.
    #[test]
    fn help_follows_what_the_last_block_needed() {
        let slow = |_: usize| std::thread::sleep(Duration::from_millis(7));
        let mut workers = Workers::new(4, None);
        if workers.threads() < 2 {
            return; // a machine that could not start a worker
        }
        workers.set_help_after(Duration::from_millis(50));
        workers.for_each(8, &slow);
        workers.rest(128, 48_000);
        assert!(workers.eager.get(), "a heavy block did not ask for help next time");
        for _ in 1..EAGER_HOLD {
            workers.for_each(2, &|_| {});
            workers.rest(128, 48_000);
            assert!(workers.eager.get(), "a light block or two let the help go");
        }
        workers.for_each(2, &|_| {});
        workers.rest(128, 48_000);
        assert!(!workers.eager.get(), "a run of light blocks kept the workers awake");

        workers.set_help_after(Duration::MAX);
        let here = std::thread::current().id();
        let elsewhere = AtomicU32::new(0);
        for _ in 0..4 {
            workers.for_each(8, &|i| {
                slow(i);
                if std::thread::current().id() != here {
                    elsewhere.fetch_add(1, Ordering::Relaxed);
                }
            });
            workers.rest(128, 48_000);
        }
        assert_eq!(elsewhere.load(Ordering::Relaxed), 0, "a pool told never to ask for help shared a job");
    }

    #[test]
    fn one_thread_runs_in_order_on_the_caller() {
        let workers = Workers::new(1, None);
        assert_eq!(workers.threads(), 1);
        let order = Mutex::new(Vec::new());
        workers.for_each(5, &|i| order.lock().unwrap().push((i, std::thread::current().id())));
        let here = std::thread::current().id();
        assert_eq!(*order.lock().unwrap(), (0..5).map(|i| (i, here)).collect::<Vec<_>>());
    }

    /// A job that panics on a worker panics the caller, once the batch is
    /// done — and the pool still works afterwards.
    #[test]
    fn a_panic_reaches_the_caller_and_the_pool_survives() {
        let workers = Workers::new(4, None);
        let finished = AtomicU32::new(0);
        let result = catch_unwind(AssertUnwindSafe(|| {
            workers.for_each(16, &|i| {
                if i == 9 {
                    panic!("job nine");
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
                finished.fetch_add(1, Ordering::Relaxed);
            });
        }));
        assert!(result.is_err(), "the panic was swallowed");
        assert_eq!(finished.load(Ordering::Relaxed), 15, "the batch was abandoned mid-way");
        let ran = AtomicU32::new(0);
        workers.for_each(8, &|_| {
            ran.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(ran.load(Ordering::Relaxed), 8);
    }

    #[test]
    fn dropping_the_pool_stops_its_threads() {
        for _ in 0..20 {
            let workers = Workers::new(4, None);
            workers.for_each(8, &|_| {});
            drop(workers);
        }
    }

    #[test]
    fn handing_out_a_batch_does_not_allocate() {
        let workers = Workers::new(4, None);
        let mut cells = vec![0u32; 12];
        // Warm up: the first batch may wake threads for the first time.
        let each = EachMut::new(&mut cells);
        workers.for_each(each.len(), &|i| unsafe { *each.get(i) += 1 });
        let before = workers.worker_allocations();
        let here = crate::alloc_count::allocations_during(|| {
            for _ in 0..100 {
                let each = EachMut::new(&mut cells);
                workers.for_each(each.len(), &|i| unsafe { *each.get(i) += 1 });
            }
        });
        assert_eq!(here, 0, "the caller allocated");
        assert_eq!(workers.worker_allocations() - before, 0, "a worker allocated");
    }
}
