//! What this computer's keyboard types, asked of the system.
//!
//! The computer keyboard (Ctrl+K) is laid out by where the keys are, and a
//! terminal only says what they typed: the key left of the home row arrives
//! as `a` on QWERTY and `q` on AZERTY. Learning a layout answers that with
//! twenty-two taps. macOS and Windows can answer it without any, so they
//! are asked each time the mode comes on, which follows a change of input
//! source too.
//!
//! Linux cannot be asked from a terminal (under Wayland nothing outside the
//! compositor knows), and over SSH the keyboard is on another computer than
//! this one. There the layout is QWERTY until one is learned.

/// Each key asked about: what it types on QWERTY, its macOS key code and
/// its PC scan code, both of which name its place and not its letter. In
/// the order [`phosphor_app::computer_keys::ComputerKeys::follow`] takes:
/// the layout's twenty-two, then the key that starts a learn.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
const KEYS: [(char, u16, u16); 23] = [
    ('a', 0, 0x1E),
    ('w', 13, 0x11),
    ('s', 1, 0x1F),
    ('e', 14, 0x12),
    ('d', 2, 0x20),
    ('f', 3, 0x21),
    ('t', 17, 0x14),
    ('g', 5, 0x22),
    ('y', 16, 0x15),
    ('h', 4, 0x23),
    ('u', 32, 0x16),
    ('j', 38, 0x24),
    ('k', 40, 0x25),
    ('o', 31, 0x18),
    ('l', 37, 0x26),
    ('p', 35, 0x19),
    (';', 41, 0x27),
    ('\'', 39, 0x28),
    ('z', 6, 0x2C),
    ('x', 7, 0x2D),
    ('c', 8, 0x2E),
    ('v', 9, 0x2F),
    ('r', 15, 0x13),
];

/// What each of the keys types now, `None` for one that types nothing by
/// itself (a dead key). `None` altogether where nobody can say.
pub(crate) fn ask() -> Option<Vec<Option<char>>> {
    // The tests' layout is QWERTY whatever the machine they run on types.
    if cfg!(test) || over_ssh() {
        return None;
    }
    let typed = system()?;
    let shown: String = typed.iter().map(|c| c.unwrap_or(' ')).collect();
    crate::debug_log::system(&format!("computer keyboard: the system types {shown:?}"));
    Some(typed)
}

fn over_ssh() -> bool {
    ["SSH_CONNECTION", "SSH_TTY"].iter().any(|name| std::env::var_os(name).is_some())
}

/// The one character a key typed, from the system's UTF-16.
#[cfg(any(target_os = "macos", windows))]
fn one_char(units: &[u16]) -> Option<char> {
    let mut chars = char::decode_utf16(units.iter().copied());
    let c = chars.next()?.ok()?;
    (chars.next().is_none() && !c.is_control()).then_some(c)
}

#[cfg(target_os = "macos")]
fn system() -> Option<Vec<Option<char>>> {
    use std::ffi::c_void;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        static kTISPropertyUnicodeKeyLayoutData: *const c_void;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
        fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
        fn LMGetKbdType() -> u8;
        fn UCKeyTranslate(
            layout: *const c_void,
            key_code: u16,
            action: u16,
            modifiers: u32,
            keyboard_type: u32,
            options: u32,
            dead_keys: *mut u32,
            max_length: usize,
            length: *mut usize,
            out: *mut u16,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
        fn CFRelease(object: *const c_void);
    }
    /// `kUCKeyActionDown`.
    const KEY_DOWN: u16 = 0;

    // The system ends a program that asks for its input source from any
    // thread but the main one.
    // SAFETY: no arguments and no state.
    if unsafe { libc::pthread_main_np() } == 0 {
        return None;
    }
    // SAFETY: the layout's data belongs to the source and is only read
    // before the source is released, once, at the end; the out buffer and
    // both counts outlive each call that writes them.
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let layout = if data.is_null() { std::ptr::null() } else { CFDataGetBytePtr(data) };
        let typed = (!layout.is_null()).then(|| {
            let keyboard = u32::from(LMGetKbdType());
            let types = |&(_, code, _): &(char, u16, u16)| {
                let (mut dead, mut length, mut out) = (0u32, 0usize, [0u16; 4]);
                let status = UCKeyTranslate(
                    layout.cast(), code, KEY_DOWN, 0, keyboard, 0, &mut dead, out.len(), &mut length, out.as_mut_ptr(),
                );
                // A dead key types nothing yet and leaves its state behind.
                if status != 0 || dead != 0 {
                    return None;
                }
                one_char(out.get(..length)?)
            };
            KEYS.iter().map(types).collect()
        });
        CFRelease(source.cast_const());
        typed
    }
}

/// Asked of the window in front — the terminal the player just pressed
/// Ctrl+K in — since a console program's own thread keeps the layout it
/// started with.
#[cfg(windows)]
fn system() -> Option<Vec<Option<char>>> {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> *mut c_void;
        fn MapVirtualKeyExW(code: u32, kind: u32, layout: *mut c_void) -> u32;
        fn ToUnicodeEx(
            key: u32,
            scan_code: u32,
            state: *const u8,
            out: *mut u16,
            out_length: i32,
            flags: u32,
            layout: *mut c_void,
        ) -> i32;
    }
    /// `MAPVK_VSC_TO_VK_EX`: a scan code to this layout's virtual key.
    const SCAN_TO_KEY: u32 = 3;
    /// Leave the keyboard's state alone, or a dead key asked about here
    /// would land on the player's next keystroke (Windows 10 1607 and on).
    const LEAVE_STATE: u32 = 0x4;

    // SAFETY: plain calls, with buffers that outlive them; a null window
    // is not asked for its thread.
    unsafe {
        let window = GetForegroundWindow();
        let thread = if window.is_null() { 0 } else { GetWindowThreadProcessId(window, std::ptr::null_mut()) };
        let layout = GetKeyboardLayout(thread);
        if layout.is_null() {
            return None;
        }
        let state = [0u8; 256];
        let types = |&(_, _, scan): &(char, u16, u16)| {
            let scan = u32::from(scan);
            let key = MapVirtualKeyExW(scan, SCAN_TO_KEY, layout);
            if key == 0 {
                return None;
            }
            let mut out = [0u16; 4];
            let length =
                ToUnicodeEx(key, scan, state.as_ptr(), out.as_mut_ptr(), out.len() as i32, LEAVE_STATE, layout);
            // Below zero for a dead key.
            one_char(out.get(..usize::try_from(length).ok()?)?)
        };
        Some(KEYS.iter().map(types).collect())
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system() -> Option<Vec<Option<char>>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::computer_keys::QWERTY;

    /// The table is in the layout's own order, or every key would play
    /// another's note.
    #[test]
    fn the_keys_asked_about_are_the_layout_s_in_order() {
        let asked: String = KEYS.iter().map(|k| k.0).collect();
        assert_eq!(asked, format!("{QWERTY}r"));
        for (i, a) in KEYS.iter().enumerate() {
            assert!(KEYS[..i].iter().all(|b| a.1 != b.1 && a.2 != b.2), "{} shares a code", a.0);
        }
    }
}
