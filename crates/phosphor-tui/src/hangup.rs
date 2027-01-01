//! A closed terminal or a `kill`: the song's changes are kept as a saved
//! version, then the run ends the way a quit ends it.
//!
//! The signal is only noted here, on a thread of its own; the screen's
//! thread sees the note at the top of its next frame, keeps the version
//! and leaves. Two things stand in its way, and both are dealt with here:
//!
//! * A terminal that has gone away reads as ended forever, and the input
//!   reader (crossterm's) spins on that inside its poll without returning.
//!   So on a hangup the terminal's input is swapped for an empty pipe that
//!   never ends: the poll times out as it always does, and the frame loop
//!   gets its turn. Its output goes to nowhere for the same reason: the
//!   screen's last words on the way out are written to a terminal that is
//!   not there, and a failed write to the error stream is a panic.
//! * Anything else that keeps the screen's thread from leaving — a plugin
//!   that will not finish loading — must not keep the process alive. Past a
//!   grace period, or at a second signal, the process ends outright, as it
//!   did before any of this existed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// How long the screen's thread has to keep the song and leave.
#[cfg(unix)]
const GRACE: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Clone, Default)]
pub(crate) struct Hangup {
    raised: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl Hangup {
    /// Whether a hangup or a terminate has arrived.
    pub(crate) fn raised(&self) -> bool {
        self.raised.load(Ordering::Relaxed)
    }

    /// The same end without a signal: the system ending the session under
    /// a window (see `window::Host::session_ending`).
    pub(crate) fn raise(&self) {
        self.raised.store(true, Ordering::Relaxed);
    }

    /// The run has ended: nothing left for the watcher to wait for.
    pub(crate) fn finished(&self) {
        self.finished.store(true, Ordering::Relaxed);
    }

    /// Start listening for a hangup and a terminate. The real launch only:
    /// a test never installs a signal handler.
    pub(crate) fn watch(&self) {
        #[cfg(unix)]
        {
            use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
            // A window's run also hears Ctrl+C in the terminal it was
            // started from, which the terminal's own run reads as a key.
            let signals = if crate::console::in_window() { &[SIGHUP, SIGTERM, SIGINT][..] } else { &[SIGHUP, SIGTERM] };
            let Ok(mut signals) = signal_hook::iterator::Signals::new(signals) else { return };
            let this = self.clone();
            let _ = std::thread::Builder::new().name("hangup".into()).spawn(move || {
                for signal in signals.forever() {
                    if this.raised.swap(true, Ordering::Relaxed) {
                        crate::console::leave();
                        std::process::exit(1);
                    }
                    if signal == SIGHUP {
                        unstick_terminal();
                    }
                    // The grace period runs on a thread of its own, so this
                    // loop is free to hear a second signal meanwhile.
                    let waiting = this.clone();
                    let _ = std::thread::Builder::new().name("hangup-grace".into()).spawn(move || {
                        let deadline = std::time::Instant::now() + GRACE;
                        while !waiting.finished.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                        if !waiting.finished.load(Ordering::Relaxed) {
                            crate::console::leave();
                            std::process::exit(1);
                        }
                    });
                }
            });
        }
    }
}

/// Put an empty pipe, never closed and never blocking, where the terminal's
/// input was, so a read of it answers "nothing yet" instead of "ended" —
/// and the null device where its output was ([`crate::console`], which owns
/// the output's descriptors), so writing to it is not an error.
#[cfg(unix)]
fn unstick_terminal() {
    let mut ends = [0; 2];
    // SAFETY: `pipe` writes two descriptors into the array it is handed;
    // `open`, `fcntl` and `dup2` act on descriptors this process owns, and
    // the path handed to `open` is a NUL-terminated literal. The pipe's
    // writing end is left open on purpose — a pipe with no writer reads as
    // ended.
    unsafe {
        if libc::pipe(ends.as_mut_ptr()) == 0 {
            libc::fcntl(ends[0], libc::F_SETFL, libc::O_NONBLOCK);
            libc::dup2(ends[0], libc::STDIN_FILENO);
            libc::close(ends[0]);
        }
    }
    crate::console::screen_gone();
}
