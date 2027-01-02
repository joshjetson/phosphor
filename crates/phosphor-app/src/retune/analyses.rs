//! What each take sounded like to the take editor, heard once.
//!
//! Hearing a take is a second or two of work for a long one, and three
//! roads want it: the editor drawing its notes, the render singing them
//! again, and an export rendering that. So a take is heard once, by
//! whichever asks first, and kept here beside the take for as long as the
//! take lives — by its buffer's identity, held weakly, so the table never
//! keeps a deleted take's audio alive and an address is never taken for a
//! new buffer that reused it. The hearing is a pure function of the take,
//! so whichever thread heard it, every road gets the same notes.
//!
//! A take heard for the editor is heard on a thread of its own
//! ([`Listening`]), its progress on the screen and Esc to stop it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;

use phosphor_dsp::retune::Analysis;
use phosphor_plugin::sample::SamplePcm;

/// Every take heard, by its buffer.
static HEARD: Mutex<Vec<(Weak<SamplePcm>, Arc<Analysis>)>> = Mutex::new(Vec::new());

/// What `pcm` was heard as, if it has been.
#[must_use]
pub fn known(pcm: &Arc<SamplePcm>) -> Option<Arc<Analysis>> {
    let heard = HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    heard.iter().find(|(take, _)| take.upgrade().is_some_and(|t| Arc::ptr_eq(&t, pcm))).map(|(_, a)| Arc::clone(a))
}

/// What `pcm` sounds like, heard now if it has not been. `keep_going` hears
/// the fraction done and answers `false` to stop, and the answer is then
/// `None`. Off the audio thread: the hearing allocates.
#[must_use]
pub fn hear(pcm: &Arc<SamplePcm>, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Arc<Analysis>> {
    if let Some(known) = known(pcm) {
        return Some(known);
    }
    let analysis = Arc::new(phosphor_dsp::retune::analyse(pcm, keep_going)?);
    let mut heard = HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Takes that have gone let go of what they were heard as.
    heard.retain(|(take, _)| take.strong_count() > 0);
    if !heard.iter().any(|(take, _)| take.upgrade().is_some_and(|t| Arc::ptr_eq(&t, pcm))) {
        heard.push((Arc::downgrade(pcm), Arc::clone(&analysis)));
    }
    Some(analysis)
}

/// A take being heard on its own thread.
pub struct Listening {
    /// The take, held while it is heard.
    pub take: Arc<SamplePcm>,
    thread: JoinHandle<Option<Arc<Analysis>>>,
    /// Thousandths done.
    done: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for Listening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listening").field("done", &self.fraction()).finish()
    }
}

impl Listening {
    /// Start hearing `take`.
    ///
    /// # Errors
    ///
    /// Words for the player when the thread cannot start.
    pub fn start(take: Arc<SamplePcm>) -> Result<Self, String> {
        let (done, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (pcm, seen, stopped) = (Arc::clone(&take), Arc::clone(&done), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("phosphor-retune".into())
            .spawn(move || {
                hear(&pcm, &mut |f| {
                    seen.store((f * 1_000.0) as u32, Ordering::Relaxed);
                    !stopped.load(Ordering::Relaxed)
                })
            })
            .map_err(|e| format!("the take could not be listened to: {e}"))?;
        Ok(Self { take, thread, done, stop })
    }

    /// How far it has got, 0 to 1.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / 1_000.0
    }

    /// Whether it has stopped, heard or not.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Ask it to stop.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Whether it was asked to stop.
    #[must_use]
    pub fn is_stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Wait for it: what the take was heard as, or `None` when it was
    /// stopped or could not be heard.
    #[must_use]
    pub fn join(self) -> Option<Arc<Analysis>> {
        self.thread.join().ok().flatten()
    }
}
