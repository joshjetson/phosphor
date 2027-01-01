//! The Mac's half of [`super`]: `applicationShouldTerminate:` on the
//! application's delegate, which winit's delegate leaves to AppKit — whose
//! default is to quit at once. The method is added to the delegate's class
//! beside winit's own methods; winit implements no such method, and if a
//! later winit does, it is left alone (`class_addMethod` adds, never
//! replaces).

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{class, msg_send, msg_send_id, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::MainThreadMarker;

use super::mac_answer;

/// `NSTerminateCancel`: not now.
const TERMINATE_CANCEL: usize = 0;
/// `keyAEQuitReason`, `'why?'`.
const QUIT_REASON: u32 = u32::from_be_bytes(*b"why?");

pub fn install(_window: &winit::window::Window) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: asked on the main thread, of the application's own delegate
    // (winit's), as a plain object: only its class is wanted.
    let Some(delegate): Option<Retained<AnyObject>> = (unsafe { msg_send_id![&app, delegate] }) else { return };
    let class: &AnyClass = delegate.class();
    let imp: unsafe extern "C" fn(&AnyObject, Sel, *mut AnyObject) -> usize = should_terminate;
    // SAFETY: the function matches the method's type encoding — an
    // NSUInteger back, the receiver, the selector and one object — and
    // lives for the whole program.
    unsafe {
        objc2::ffi::class_addMethod(
            class as *const AnyClass as *mut _,
            sel!(applicationShouldTerminate:).as_ptr(),
            Some(std::mem::transmute::<unsafe extern "C" fn(&AnyObject, Sel, *mut AnyObject) -> usize, unsafe extern "C" fn()>(imp)),
            c"Q@:@".as_ptr(),
        );
    }
}

/// Always not now: the app quits in its own way, told through [`super`].
unsafe extern "C" fn should_terminate(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
    mac_answer(quit_reason()).note();
    TERMINATE_CANCEL
}

/// Why the system is asking: the current Apple event's quit reason, which
/// a logout, a restart or a shutdown carries and the Dock's Quit does not.
fn quit_reason() -> Option<u32> {
    // SAFETY: plain Foundation calls on the main thread, inside the
    // terminate request they describe; every result is checked for nil.
    unsafe {
        let manager: Retained<AnyObject> = msg_send_id![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: Option<Retained<AnyObject>> = msg_send_id![&manager, currentAppleEvent];
        let reason: Option<Retained<AnyObject>> = msg_send_id![&event?, attributeDescriptorForKeyword: QUIT_REASON];
        let code: u32 = msg_send![&reason?, enumCodeValue];
        Some(code)
    }
}
