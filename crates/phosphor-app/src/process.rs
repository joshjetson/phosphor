//! Whether another copy of Phosphor is still running, by its process
//! number: what tells a run that crashed from one that is still going —
//! for its waiting recordings (`crate::audio_track::scratch`) and for the
//! note it leaves while a song is open (`crate::versions::running`).

/// Whether a process numbered `pid` is running. Where that cannot be asked
/// the answer is yes, and whatever it left is left alone.
#[must_use]
pub fn running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else { return true };
        // Signal 0 checks without sending: refused for want of permission
        // still means someone is running under that number.
        // SAFETY: `kill` with signal 0 reads nothing of ours and changes
        // nothing; it only answers.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        alive || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        /// `ERROR_ACCESS_DENIED`: someone runs under that number, and it
        /// is not ours to look at.
        const DENIED: i32 = 5;
        // SAFETY: `OpenProcess` only answers with a handle or null; the
        // handle is read by `GetExitCodeProcess` into a local and closed
        // before it goes out of scope.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return std::io::Error::last_os_error().raw_os_error() == Some(DENIED);
            }
            let mut code = 0u32;
            let answered = GetExitCodeProcess(handle, &mut code) != 0;
            CloseHandle(handle);
            !answered || code == STILL_ACTIVE as u32
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

/// When this run began, as the front end first asked: what tells a file a
/// run before this one left half written from one this run is writing.
#[must_use]
pub fn started() -> std::time::SystemTime {
    static STARTED: std::sync::OnceLock<std::time::SystemTime> = std::sync::OnceLock::new();
    *STARTED.get_or_init(std::time::SystemTime::now)
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_run_is_running_and_no_run_has_the_largest_number() {
        assert!(super::running(std::process::id()));
        if cfg!(any(unix, windows)) {
            assert!(!super::running(i32::MAX as u32 - 1), "a number no process has was running");
        }
    }
}
