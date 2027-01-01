//! The terminal, kept for the screen alone.
//!
//! A plugin is someone else's C or C++ code, and much of it prints: a line
//! to standard output when it is activated, a warning to standard error
//! when it is unhappy. In a window-based host that goes nowhere anyone
//! sees; here standard output *is* the screen, and every line a plugin
//! printed was drawn over it, staying until the next full redraw.
//!
//! So for the run of the screen, Phosphor keeps the terminal on a
//! descriptor of its own and draws through that ([`screen`]), and points
//! descriptors 1 and 2 — the ones a plugin's `printf` and `fprintf(stderr)`
//! write to — at the debug log when there is one, else at the null device.
//! On the way out (or in a panic, before the panic's message is printed)
//! they are put back, so the shell is left as it was found.
//!
//! This module owns those descriptors, and is the one place that changes
//! them: a hangup silences the kept terminal through [`screen_gone`].
//!
//! Unix only. Elsewhere [`screen`] is standard output and nothing is
//! redirected: a plugin that prints on Windows still shows through.

use std::io::{self, Write};

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::atomic::AtomicI32;

/// The terminal's own descriptor while the screen runs, or -1 when nothing
/// has been redirected (a test, or before [`take`]).
#[cfg(unix)]
static SCREEN: AtomicI32 = AtomicI32::new(-1);
/// Standard error as it was, to put back on the way out.
#[cfg(unix)]
static ERROR: AtomicI32 = AtomicI32::new(-1);

/// While held, descriptors 1 and 2 go to `sink` and the screen draws
/// through the kept terminal; dropped, both are put back.
pub(crate) struct Taken(());

impl Drop for Taken {
    fn drop(&mut self) {
        restore();
    }
}

/// Keep the terminal for the screen and send what anything else prints to
/// the debug log (or nowhere). Called once, before any plugin can load.
pub(crate) fn take() -> Taken {
    #[cfg(unix)]
    {
        // SAFETY: `dup` of the log's own open descriptor.
        let sink = crate::debug_log::raw_fd().map_or_else(null, |fd| unsafe { libc::dup(fd) });
        if sink >= 0 {
            let screen = keep_and_redirect(libc::STDOUT_FILENO, sink);
            let error = keep_and_redirect(libc::STDERR_FILENO, sink);
            ERROR.store(error, Ordering::SeqCst);
            SCREEN.store(screen, Ordering::SeqCst);
            // SAFETY: `sink` was opened above and is closed once, here; the
            // two descriptors it was copied onto stay open.
            unsafe { libc::close(sink) };
        }
    }
    Taken(())
}

/// Put descriptors 1 and 2 back as they were. Safe to call more than once,
/// and from a panic.
pub(crate) fn restore() {
    #[cfg(unix)]
    {
        // What a plugin's C library still holds in its own buffer goes to
        // the sink it was printed for, not to the terminal it comes back to.
        // SAFETY: `fflush(NULL)` flushes every open C stream.
        unsafe { libc::fflush(std::ptr::null_mut()) };
        for (kept, fd) in [(&SCREEN, libc::STDOUT_FILENO), (&ERROR, libc::STDERR_FILENO)] {
            let old = kept.swap(-1, Ordering::SeqCst);
            if old >= 0 {
                // The copy is left open, not closed: a panic on another
                // thread can land here while the screen's thread is
                // writing to it, and a closed number could be handed to
                // the next file opened — a recording — and written into.
                // SAFETY: `old` is the copy `take` kept.
                unsafe { libc::dup2(old, fd) };
            }
        }
    }
}

/// Hand the terminal back as it was found: descriptors restored, raw mode
/// off, the alternate screen left and the cursor shown. For every way out
/// that is not the end of the screen's own run: a panic, and a hangup
/// that gives up waiting.
pub(crate) fn leave() {
    // A window's run never took the terminal it was started from: only
    // the descriptors are put back.
    if in_window() {
        return restore();
    }
    report_key_releases(false);
    capture_mouse(false);
    mark_pastes(false);
    restore();
    let _ = crossterm::terminal::disable_raw_mode();
    let _ = crossterm::execute!(io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::cursor::Show);
}

/// Whether this run draws in a window rather than the terminal (see
/// [`crate::window`]). Then nothing here writes to the terminal at all:
/// the requests below are only noted, for the window to follow.
static WINDOW: AtomicBool = AtomicBool::new(false);

/// This run is a window's. Before anything else in the run.
pub(crate) fn into_window() {
    WINDOW.store(true, Ordering::SeqCst);
    // A window always hears keys come back up.
    RELEASES_SUPPORTED.store(true, Ordering::SeqCst);
}

pub(crate) fn in_window() -> bool {
    WINDOW.load(Ordering::Relaxed)
}

/// Whether the mouse has been asked for, for a window to follow.
pub(crate) fn mouse_on() -> bool {
    MOUSE_ON.load(Ordering::Relaxed)
}

/// Whether key-ups have been asked for, for a window to follow.
pub(crate) fn releases_on() -> bool {
    RELEASES_ON.load(Ordering::Relaxed)
}

/// Whether the terminal can report keys coming back up, which is what lets
/// the computer keyboard hold chords — asked once, by [`ask_key_releases`].
static RELEASES_SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Ask the terminal whether it reports key-ups (the kitty keyboard
/// protocol); Windows always does. Asked at launch, before the screen is
/// taken: a terminal that does not know the question answers at once by
/// answering the one asked beside it.
pub(crate) fn ask_key_releases() {
    let supported = cfg!(windows) || crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false);
    RELEASES_SUPPORTED.store(supported, Ordering::SeqCst);
}

/// Whether the terminal has been asked to report key-ups, so the way out —
/// the end of the run, a panic — knows to take the request back.
static RELEASES_ON: AtomicBool = AtomicBool::new(false);

/// Ask the terminal to report keys coming back up (and Esc on its own, and
/// the window losing focus), or stop: only while the computer keyboard
/// plays, since everything else reads keys the plain way. Answers whether
/// the terminal reports them at all. Windows reports them unasked, and a
/// test has no terminal.
pub(crate) fn report_key_releases(on: bool) -> bool {
    use crossterm::event::{
        DisableFocusChange, EnableFocusChange, KeyboardEnhancementFlags as Flags,
        PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
    };
    if in_window() {
        RELEASES_ON.store(on, Ordering::SeqCst);
        return true;
    }
    let supported = RELEASES_SUPPORTED.load(Ordering::SeqCst);
    if cfg!(windows) || cfg!(test) || !supported || RELEASES_ON.swap(on, Ordering::SeqCst) == on {
        return supported;
    }
    let _ = if on {
        let flags = Flags::REPORT_EVENT_TYPES | Flags::DISAMBIGUATE_ESCAPE_CODES;
        crossterm::execute!(Out, PushKeyboardEnhancementFlags(flags), EnableFocusChange)
    } else {
        crossterm::execute!(Out, PopKeyboardEnhancementFlags, DisableFocusChange)
    };
    supported
}

/// Whether the terminal has been asked to report the mouse, so the way out
/// knows to take the request back.
static MOUSE_ON: AtomicBool = AtomicBool::new(false);

/// Ask the terminal to report the mouse — clicks, the wheel and the
/// pointer's moves — or stop. While it does, its own text selection needs
/// a modifier held (Shift in most terminals). A test has no terminal.
pub(crate) fn capture_mouse(on: bool) {
    use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
    if in_window() {
        MOUSE_ON.store(on, Ordering::SeqCst);
        return;
    }
    if cfg!(test) || MOUSE_ON.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let _ = if on { crossterm::execute!(Out, EnableMouseCapture) } else { crossterm::execute!(Out, DisableMouseCapture) };
    crate::debug_log::log("MOUSE", if on { "reporting asked for (1000 1002 1003 1015 1006)" } else { "reporting stopped" });
}

/// Whether the terminal has been asked to mark pastes, so the way out
/// knows to take the request back.
static PASTE_ON: AtomicBool = AtomicBool::new(false);

/// Ask the terminal to hand a paste over whole rather than as typed keys,
/// or stop — which is how a file dropped on the window arrives: as a paste
/// of its path. One that is not a file is typed after all (see
/// `App::take_paste`). A terminal that cannot mark pastes types them, as
/// it always did. A test has no terminal.
pub(crate) fn mark_pastes(on: bool) {
    use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
    // A window hands every paste over whole.
    if cfg!(test) || in_window() || PASTE_ON.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let _ = if on { crossterm::execute!(Out, EnableBracketedPaste) } else { crossterm::execute!(Out, DisableBracketedPaste) };
}

/// The terminal has gone (a hangup): what the screen still draws on the
/// way out goes to the null device, where a write cannot fail.
#[cfg(unix)]
pub(crate) fn screen_gone() {
    let null = null();
    if null < 0 {
        return;
    }
    // SAFETY: plain descriptor calls on descriptors this process owns.
    unsafe {
        let screen = SCREEN.load(Ordering::SeqCst);
        if screen >= 0 {
            libc::dup2(null, screen);
        }
        let error = ERROR.load(Ordering::SeqCst);
        if error >= 0 {
            libc::dup2(null, error);
        }
        // Not taken (or already put back): standard output and error are
        // the terminal themselves.
        if screen < 0 {
            libc::dup2(null, libc::STDOUT_FILENO);
            libc::dup2(null, libc::STDERR_FILENO);
        }
        libc::close(null);
    }
}

#[cfg(unix)]
fn null() -> i32 {
    // SAFETY: a NUL-terminated literal path.
    unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY) }
}

/// Copy `fd` to a new descriptor, kept, then point `fd` at `sink`. The copy
/// is what `fd` was; -1 if it could not be made, and then `fd` is left alone.
#[cfg(unix)]
fn keep_and_redirect(fd: i32, sink: i32) -> i32 {
    // SAFETY: plain descriptor calls; `F_DUPFD_CLOEXEC` keeps the copy out
    // of the scanning children, which have their own standard output.
    unsafe {
        let kept = libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3);
        if kept >= 0 {
            libc::dup2(sink, fd);
        }
        kept
    }
}

/// Where the screen draws: the kept terminal.
pub(crate) struct Out;

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        #[cfg(unix)]
        {
            let fd = SCREEN.load(Ordering::Relaxed);
            if fd >= 0 {
                loop {
                    // SAFETY: writing an initialised buffer to an open
                    // descriptor.
                    let n = unsafe { libc::write(fd, buf.as_ptr().cast(), buf.len()) };
                    if n >= 0 {
                        return Ok(n as usize);
                    }
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
        }
        io::stdout().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        // Written straight through when the terminal is kept; only standard
        // output, when it is the screen, has a buffer of its own.
        #[cfg(unix)]
        if SCREEN.load(Ordering::Relaxed) >= 0 {
            return Ok(());
        }
        io::stdout().flush()
    }
}

/// What the screen's terminal is drawn through: a frame is gathered and
/// written at once, the way standard output's own buffer did.
pub(crate) type Screen = io::BufWriter<Out>;

pub(crate) fn screen() -> Screen {
    io::BufWriter::with_capacity(64 * 1024, Out)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::fd::IntoRawFd;

    /// What is written to a redirected descriptor lands in the sink; what is
    /// written to the kept copy lands where the descriptor used to go. A
    /// file stands in for the terminal, so the test's own output is left
    /// alone.
    #[test]
    fn a_print_after_the_redirect_reaches_the_sink_and_not_the_screen() {
        let dir = std::env::temp_dir().join(format!("phosphor-console-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = |name: &str| std::fs::File::create(dir.join(name)).unwrap().into_raw_fd();
        let terminal = open("terminal");
        let sink = open("sink");

        let kept = keep_and_redirect(terminal, sink);
        assert!(kept >= 0);
        // SAFETY: both descriptors were opened above.
        unsafe {
            libc::write(terminal, b"plugin chatter\n".as_ptr().cast(), 15);
            libc::write(kept, b"the screen\n".as_ptr().cast(), 11);
            libc::close(kept);
            libc::close(terminal);
            libc::close(sink);
        }
        let read = |name: &str| {
            let mut text = String::new();
            std::fs::File::open(dir.join(name)).unwrap().read_to_string(&mut text).unwrap();
            text
        };
        assert_eq!(read("terminal"), "the screen\n");
        assert_eq!(read("sink"), "plugin chatter\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
