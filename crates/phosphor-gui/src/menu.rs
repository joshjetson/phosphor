//! The Mac's menu bar: the application menu and a Window menu, and no more.
//!
//! winit's own menu quits with `terminate:`, which ends the process there
//! and then — past the app's question about unsaved changes, and past
//! everything a run keeps on its way out. Here Quit (Cmd+Q) and Close
//! (Cmd+W) send `performClose:` to the window instead, which arrives as the
//! window's close button does: down the app's own quit.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{ns_string, MainThreadMarker, NSString};

/// Put the menu bar up. On the main thread, after the application has
/// started (the window's `resumed`).
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let bar = NSMenu::new(mtm);

    let app_menu = NSMenu::new(mtm);
    let command = NSEventModifierFlags::NSEventModifierFlagCommand;
    let option = NSEventModifierFlags::NSEventModifierFlagOption;
    let control = NSEventModifierFlags::NSEventModifierFlagControl;
    app_menu.addItem(&item(mtm, ns_string!("About Phosphor"), sel!(orderFrontStandardAboutPanel:), "", None));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item(mtm, ns_string!("Hide Phosphor"), sel!(hide:), "h", None));
    app_menu.addItem(&item(mtm, ns_string!("Hide Others"), sel!(hideOtherApplications:), "h", Some(command | option)));
    app_menu.addItem(&item(mtm, ns_string!("Show All"), sel!(unhideAllApplications:), "", None));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item(mtm, ns_string!("Quit Phosphor"), sel!(performClose:), "q", None));
    submenu(mtm, &bar, ns_string!("Phosphor"), &app_menu);

    let window_menu = NSMenu::new(mtm);
    unsafe { window_menu.setTitle(ns_string!("Window")) };
    window_menu.addItem(&item(mtm, ns_string!("Minimize"), sel!(performMiniaturize:), "m", None));
    window_menu.addItem(&item(mtm, ns_string!("Zoom"), sel!(performZoom:), "", None));
    window_menu.addItem(&item(mtm, ns_string!("Enter Full Screen"), sel!(toggleFullScreen:), "f", Some(command | control)));
    window_menu.addItem(&NSMenuItem::separatorItem(mtm));
    window_menu.addItem(&item(mtm, ns_string!("Close"), sel!(performClose:), "w", None));
    submenu(mtm, &bar, ns_string!("Window"), &window_menu);

    app.setMainMenu(Some(&bar));
    unsafe { app.setWindowsMenu(Some(&window_menu)) };
}

fn submenu(mtm: MainThreadMarker, bar: &NSMenu, title: &NSString, menu: &NSMenu) {
    let holder = NSMenuItem::new(mtm);
    unsafe { holder.setTitle(title) };
    holder.setSubmenu(Some(menu));
    bar.addItem(&holder);
}

/// A menu item sent to whoever answers `action` first — the window, or the
/// application behind it.
fn item(mtm: MainThreadMarker, title: &NSString, action: Sel, key: &str, mask: Option<NSEventModifierFlags>) -> Retained<NSMenuItem> {
    let key = NSString::from_str(key);
    let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), title, Some(action), &key) };
    if let Some(mask) = mask {
        item.setKeyEquivalentModifierMask(mask);
    }
    item
}
