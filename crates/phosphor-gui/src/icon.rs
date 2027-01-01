//! Phosphor's icon, wherever the system shows one for a running program.
//!
//! `cargo install` leaves a bare program, with no app bundle or installed
//! desktop entry to carry an icon, so the window hands its own over as it
//! opens: on a Mac to the Dock (which the About panel and the app switcher
//! then use too), on Windows from the icon built into the .exe by the
//! root `build.rs`, and on Linux as the window's icon under X11 and the app
//! id a Wayland desktop matches to the shipped `phosphor.desktop`.
//!
//! Every picture here is rendered from `assets/icon/phosphor-icon.svg` at
//! its own size (at 16 and 32 pixels without the scanlines and with the
//! glow halved, so the letter keeps its edges): a new icon is that file and
//! its sizes regenerated, with no code to change.

use winit::window::WindowAttributes;

/// The Dock's picture: 512 pixels square, enough for a magnified Dock on a
/// Retina screen. AppKit reads the PNG itself, so nothing here decodes it.
/// Like the Mac's `.icns`, it is the art rounded on Apple's icon grid (a
/// clear margin round the body) so it sits level with the Dock's other
/// icons; Windows and Linux take the square art as it is.
#[cfg(any(target_os = "macos", test))]
const DOCK_PNG: &[u8] = include_bytes!("../icon/phosphor-512.png");

/// The X11 window icon, as raw RGBA so no image decoder is built for it.
/// 64 pixels is what title bars and task bars draw at; a desktop that wants
/// it bigger takes the installed `phosphor.desktop` icon instead.
#[cfg(any(not(any(target_os = "macos", windows)), test))]
const WINDOW_RGBA: &[u8] = include_bytes!("../icon/phosphor-64.rgba");
#[cfg(any(not(any(target_os = "macos", windows)), test))]
const WINDOW_SIDE: u32 = 64;

/// The icon's number among the .exe's resources: `build.rs` gives it 1,
/// the number Windows takes as a program's own icon.
#[cfg(windows)]
const RESOURCE: u16 = 1;

/// The name a Linux desktop knows the window by — the Wayland app id and
/// the X11 class — matching `assets/linux/phosphor.desktop`.
#[cfg(not(any(target_os = "macos", windows)))]
const APP_ID: &str = "phosphor";

/// The window's attributes with its icon and, on Linux, its app id. A Mac
/// has no window icons; its picture goes to the Dock ([`show_in_dock`]).
pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    #[cfg(windows)]
    {
        use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
        use winit::window::Icon;
        // At the system's icon size, for the title bar and for the taskbar
        // and Alt+Tab. A build whose resource step was skipped keeps the
        // system's default icon.
        let icon = Icon::from_resource(RESOURCE, None).ok();
        attributes.with_window_icon(icon.clone()).with_taskbar_icon(icon)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        use winit::platform::x11::WindowAttributesExtX11;
        // One field for both: X11's class and Wayland's app id.
        attributes.with_window_icon(window_icon()).with_name(APP_ID, APP_ID)
    }
    #[cfg(target_os = "macos")]
    {
        attributes
    }
}

#[cfg(any(not(any(target_os = "macos", windows)), test))]
fn window_icon() -> Option<winit::window::Icon> {
    winit::window::Icon::from_rgba(WINDOW_RGBA.to_vec(), WINDOW_SIDE, WINDOW_SIDE).ok()
}

/// Put the icon in the Dock for as long as the window runs. On the main
/// thread, once the application has started (the window's `resumed`).
#[cfg(target_os = "macos")]
pub fn show_in_dock() {
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(DOCK_PNG);
    let Some(image) = NSImage::initWithData(mtm.alloc(), &data) else { return };
    // SAFETY: on the main thread, with an image AppKit itself made.
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG's width and height, from its header.
    fn png_size(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
        assert_eq!(&png[12..16], b"IHDR");
        let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (word(16), word(20))
    }

    #[test]
    fn the_dock_picture_is_a_512_square_png() {
        assert_eq!(png_size(DOCK_PNG), (512, 512));
    }

    /// The raw window icon is whole, and winit takes it.
    #[test]
    fn the_window_icon_is_a_whole_square() {
        assert_eq!(WINDOW_RGBA.len(), (WINDOW_SIDE * WINDOW_SIDE * 4) as usize);
        assert!(window_icon().is_some());
        assert!(WINDOW_RGBA.chunks(4).any(|p| p[3] == 255), "something is drawn in it");
    }

    /// The .exe's icon holds every size Windows asks for, each square.
    #[test]
    fn the_windows_icon_has_every_size() {
        let ico = include_bytes!("../../../assets/icon/phosphor.ico");
        let half = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
        assert_eq!((half(0), half(2)), (0, 1), "an icon file");
        let sides: Vec<u32> = (0..half(4) as usize)
            .map(|i| {
                let entry = &ico[6 + 16 * i..];
                assert_eq!(entry[0], entry[1], "square");
                // 0 stands for 256.
                if entry[0] == 0 { 256 } else { u32::from(entry[0]) }
            })
            .collect();
        assert_eq!(sides, [16, 24, 32, 48, 64, 128, 256]);
    }

    /// The Mac's icon file, for an app in the Dock, is whole.
    #[test]
    fn the_mac_icon_file_is_whole() {
        let icns = include_bytes!("../../../assets/icon/phosphor.icns");
        assert_eq!(&icns[..4], b"icns");
        assert_eq!(u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize, icns.len());
    }

    /// The Linux picture a `.desktop` file names is a 256 square.
    #[test]
    fn the_linux_picture_is_a_256_square_png() {
        assert_eq!(png_size(include_bytes!("../../../assets/icon/phosphor-256.png")), (256, 256));
    }
}
