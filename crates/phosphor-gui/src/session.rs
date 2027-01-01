//! The system asking Phosphor to go: the Dock's Quit, a logout, a restart
//! or a shutdown. None of these is a close of the window, and left alone
//! each ends the process there and then — past the question about unsaved
//! changes and past the saved version every other way out keeps.
//!
//! So they are caught (on a Mac through the application's delegate, on
//! Windows through the window's end-of-session messages) and always
//! declined at the moment, and the app is told instead:
//!
//! - A quit a person asked for (the Dock's Quit) is the app's own quit: the
//!   y/n question when the song has changed, in the window.
//! - The session ending (logout, restart, shutdown) cannot wait on a
//!   question nobody may be there to answer: the app keeps the changes as
//!   a saved version and leaves, exactly as when its terminal hangs up.
//!   Declining means the system's first attempt stops and says Phosphor
//!   held it up; by then Phosphor has kept the song and gone, and the next
//!   attempt goes straight through. A lost song is worse than a second
//!   click.
//!
//! On Linux the system ends a session by closing the window (the app's
//! quit) and then by SIGTERM, which already goes down the hangup path.

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "macos")]
#[path = "session_mac.rs"]
mod platform;
#[cfg(windows)]
#[path = "session_win.rs"]
mod platform;

/// A person asked the application to quit, from outside the window.
static QUIT_ASKED: AtomicBool = AtomicBool::new(false);
/// The session is ending and will not wait.
static ENDING: AtomicBool = AtomicBool::new(false);

/// What to do with a request to quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The app's own quit: it asks when the song has changed.
    AskFirst,
    /// Keep the changes as a version and leave, asking nothing.
    KeepAndLeave,
}

impl Answer {
    /// Note the answer for the window to hand on to the app.
    pub fn note(self) {
        match self {
            Answer::AskFirst => QUIT_ASKED.store(true, Ordering::SeqCst),
            Answer::KeepAndLeave => ENDING.store(true, Ordering::SeqCst),
        }
    }
}

/// Start listening, once the window exists. Nothing to do on Linux.
pub fn install(window: &winit::window::Window) {
    #[cfg(any(target_os = "macos", windows))]
    platform::install(window);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = window;
}

/// Whether a quit was asked for since last asked.
pub fn take_quit() -> bool {
    QUIT_ASKED.swap(false, Ordering::SeqCst)
}

/// Whether the session is ending. It stays so.
pub fn ending() -> bool {
    ENDING.load(Ordering::SeqCst)
}

/// A Mac's quit request by the reason its Apple event gives (`kAEQuitReason`,
/// a four-character code), or none for a plain quit such as the Dock's.
pub fn mac_answer(reason: Option<u32>) -> Answer {
    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    // Log out, restart and shut down, with and without their dialogs.
    const ENDING_REASONS: [u32; 7] =
        [code(b"logo"), code(b"rlgo"), code(b"rrst"), code(b"rsdn"), code(b"rest"), code(b"shut"), code(b"pwrd")];
    match reason {
        Some(r) if ENDING_REASONS.contains(&r) => Answer::KeepAndLeave,
        _ => Answer::AskFirst,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(s: &[u8; 4]) -> Option<u32> {
        Some(u32::from_be_bytes(*s))
    }

    /// The Dock's Quit asks, as `q` does; a logout, a restart or a
    /// shutdown keeps the song and leaves.
    #[test]
    fn a_quit_asks_and_the_end_of_a_session_keeps_and_leaves() {
        assert_eq!(mac_answer(None), Answer::AskFirst);
        assert_eq!(mac_answer(code(b"quit")), Answer::AskFirst);
        for reason in [b"logo", b"rlgo", b"rrst", b"rsdn", b"rest", b"shut", b"pwrd"] {
            assert_eq!(mac_answer(code(reason)), Answer::KeepAndLeave, "{}", String::from_utf8_lossy(reason));
        }
    }

    /// What is noted reaches the window once for a quit, and for good when
    /// the session ends.
    #[test]
    fn answers_are_handed_on() {
        assert!(!take_quit());
        Answer::AskFirst.note();
        assert!(take_quit());
        assert!(!take_quit(), "taken once");
        Answer::KeepAndLeave.note();
        assert!(ending() && ending());
        ENDING.store(false, Ordering::SeqCst);
    }
}
