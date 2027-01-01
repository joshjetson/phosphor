//! What the computer's accessibility settings ask of the window: on a Mac,
//! "Reduce motion" (System Settings, Accessibility, Display), which starts
//! the window's motion off — the playhead still moves. Elsewhere there is
//! no one place to ask, and nothing is reduced.

/// Whether the system asks for less motion on screen.
#[cfg(target_os = "macos")]
pub fn reduce_motion() -> bool {
    use objc2_app_kit::NSWorkspace;
    // SAFETY: a plain read of a shared object's setting, which AppKit
    // allows from any thread.
    unsafe { NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() }
}

#[cfg(not(target_os = "macos"))]
pub fn reduce_motion() -> bool {
    false
}

#[cfg(test)]
mod tests {
    /// The setting is asked for without a window or the main thread, as the
    /// window asks it before the app starts, and answers either way.
    #[test]
    fn the_setting_can_be_asked_off_the_main_thread() {
        let answer = std::thread::spawn(super::reduce_motion).join();
        assert!(answer.is_ok());
    }
}
