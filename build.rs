//! Builds Phosphor's icon into `phosphor.exe`, for a Windows build with the
//! window (`--features gui`): Explorer, the taskbar and Alt+Tab take a
//! program's icon from the .exe itself, and the window takes it from there
//! too (`phosphor-gui`'s `icon`). Every other build does nothing here, and
//! the terminal version is the same program it was.

fn main() {
    // Without this, any file in the package changing would rerun the script.
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    windows_icon();
}

#[cfg(windows)]
fn windows_icon() {
    let gui = std::env::var_os("CARGO_FEATURE_GUI").is_some();
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if !(gui && windows) {
        return;
    }
    const ICON: &str = "assets/icon/phosphor.ico";
    println!("cargo:rerun-if-changed={ICON}");
    // `set_icon` numbers it 1, the number Windows takes as the program's own
    // icon and the one the window loads.
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    // Task Manager and the taskbar name a program by these, which would
    // otherwise be the package's name, "phosphor-studio".
    resource.set("FileDescription", "Phosphor").set("ProductName", "Phosphor");
    // An icon is not worth a failed build: without the resource compiler
    // the program builds with the system's default icon, and says so.
    if let Err(e) = resource.compile_for("phosphor") {
        println!("cargo:warning=phosphor.exe is built without its icon: {e}");
    }
}
