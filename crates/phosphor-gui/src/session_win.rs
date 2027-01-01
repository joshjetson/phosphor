//! Windows' half of [`super`]: the window's end-of-session messages, which
//! winit does not pass on. Windows asks each window whether the session
//! may end (`WM_QUERYENDSESSION`) and ends the process soon after it says
//! yes, so the answer is no, with the reason shown on the shutdown screen,
//! while the app keeps the song and leaves; Windows goes on once it has.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Shutdown::ShutdownBlockReasonCreate;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::Answer;

/// This subclass's id among any others on the window.
const SUBCLASS: usize = 0x7068_6f73;

pub fn install(window: &winit::window::Window) {
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else { return };
    let hwnd = win32.hwnd.get() as HWND;
    // SAFETY: the window is this process's and outlives the run; the
    // procedure passes every other message on.
    unsafe { SetWindowSubclass(hwnd, Some(on_message), SUBCLASS, 0) };
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => {
            Answer::KeepAndLeave.note();
            let reason: Vec<u16> = "Keeping your song as a saved version\0".encode_utf16().collect();
            ShutdownBlockReasonCreate(hwnd, reason.as_ptr());
            // Not yet: the app keeps the song and closes, then Windows
            // carries on.
            0
        }
        WM_ENDSESSION if wparam != 0 => {
            // Forced on regardless: nothing more can be kept in time.
            Answer::KeepAndLeave.note();
            0
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}
