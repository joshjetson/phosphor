//! A VST3 bundle's binary, opened: its entry called, its factory in hand.
//!
//! A bundle is a folder — `Foo.vst3/Contents/<platform>/Foo` — whose binary
//! must be told it has been loaded before its factory is touched (macOS's
//! `bundleEntry`, Linux's `ModuleEntry`, Windows' `InitDll`) and told again
//! before it is unloaded. Phosphor opens each bundle once and keeps it open
//! for the life of the process: unloading a plugin's code is a well-known
//! way to crash a host, and nothing is gained by it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use vst3::ComPtr;
use vst3::Steinberg::{
    IPluginFactory, IPluginFactory2, IPluginFactory2Trait, IPluginFactory3, IPluginFactory3Trait, IPluginFactoryTrait, PClassInfo,
    PClassInfo2, PClassInfoW, PFactoryInfo, TUID,
};

/// An opened bundle.
pub(crate) struct Module {
    pub factory: ComPtr<IPluginFactory>,
    /// Kept for the life of the process, with the bundle reference macOS's
    /// entry was handed.
    _library: libloading::Library,
    #[cfg(target_os = "macos")]
    _bundle: mac::Bundle,
}

// SAFETY: a VST3 factory is safe to call from any thread (the standard
// requires it to be), and the library handle is only held.
unsafe impl Send for Module {}
// SAFETY: as above.
unsafe impl Sync for Module {}

static OPEN: Mutex<Option<HashMap<PathBuf, Arc<Module>>>> = Mutex::new(None);

/// The bundle at `path`, opened once and shared.
///
/// # Errors
///
/// A sentence for the player: no binary for this computer in the bundle, a
/// binary that will not load, or one that is not a VST3.
pub(crate) fn open(path: &Path) -> Result<Arc<Module>, String> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let open = open.get_or_insert_with(HashMap::new);
    if let Some(module) = open.get(path) {
        return Ok(Arc::clone(module));
    }
    let module = Arc::new(load(path)?);
    open.insert(path.to_path_buf(), Arc::clone(&module));
    Ok(module)
}

/// Where the binary for this computer is inside `bundle`. A single file is
/// its own binary (old Windows plugins, and the tests' fixture).
fn binary(bundle: &Path) -> Option<PathBuf> {
    if bundle.is_file() {
        return Some(bundle.to_path_buf());
    }
    let stem = bundle.file_stem()?.to_string_lossy().into_owned();
    let contents = bundle.join("Contents");
    let candidates = match std::env::consts::OS {
        "macos" => vec![contents.join("MacOS").join(&stem)],
        "windows" => vec![contents.join(format!("{}-win", std::env::consts::ARCH)).join(format!("{stem}.vst3"))],
        _ => vec![contents.join(format!("{}-linux", std::env::consts::ARCH)).join(format!("{stem}.so"))],
    };
    candidates.into_iter().find(|p| p.is_file()).or_else(|| {
        // A bundle whose binary is named differently from the bundle: the one
        // file in the platform's folder.
        let folder = match std::env::consts::OS {
            "macos" => contents.join("MacOS"),
            "windows" => contents.join(format!("{}-win", std::env::consts::ARCH)),
            _ => contents.join(format!("{}-linux", std::env::consts::ARCH)),
        };
        std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file())
    })
}

type GetFactory = unsafe extern "system" fn() -> *mut IPluginFactory;

fn load(path: &Path) -> Result<Module, String> {
    if !path.exists() {
        return Err("would not load (the file is not there)".into());
    }
    let binary = binary(path).ok_or("has no binary for this computer in it")?;
    // SAFETY: loading a plugin runs its code; see `crate::clap::load`.
    let library = unsafe { libloading::Library::new(&binary) }.map_err(|_| "is not a valid VST3 file".to_string())?;

    #[cfg(target_os = "macos")]
    let bundle = {
        let bundle = mac::Bundle::of(path);
        // SAFETY: the standard's entry point, with the bundle it lives in
        // (or none, for a bare binary, which the standard's own code allows).
        let entry = unsafe { library.get::<unsafe extern "C" fn(*const std::ffi::c_void) -> bool>(b"bundleEntry\0") };
        if let Ok(entry) = entry {
            if !unsafe { entry(bundle.as_ptr()) } {
                return Err("would not start (its entry point failed)".into());
            }
        }
        bundle
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use libloading::os::unix::Library as Unix;
        // SAFETY: the handle is taken out only to be handed to the entry,
        // which the standard says receives the library's own handle.
        let entry = unsafe { library.get::<unsafe extern "C" fn(*mut std::ffi::c_void) -> bool>(b"ModuleEntry\0") };
        if let Ok(entry) = entry {
            let handle = unsafe { Unix::open(Some(&binary), libc_rtld()) }.map(Unix::into_raw).unwrap_or(std::ptr::null_mut());
            if !unsafe { entry(handle) } {
                return Err("would not start (its entry point failed)".into());
            }
        }
    }
    #[cfg(windows)]
    {
        // SAFETY: the standard's entry point.
        if let Ok(entry) = unsafe { library.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") } {
            if !unsafe { entry() } {
                return Err("would not start (its entry point failed)".into());
            }
        }
    }

    // SAFETY: the standard's factory function, which hands over a reference.
    let get = unsafe { library.get::<GetFactory>(b"GetPluginFactory\0") }.map_err(|_| "is not a VST3 plugin".to_string())?;
    let factory = unsafe { ComPtr::from_raw(get()) }.ok_or("has no plugins in it")?;
    Ok(Module {
        factory,
        _library: library,
        #[cfg(target_os = "macos")]
        _bundle: bundle,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn libc_rtld() -> std::os::raw::c_int {
    // RTLD_LAZY: the library is already open; this only takes another
    // reference to it, to have its handle.
    1
}

/// One class in a factory, as the scan and the loader need it.
pub(crate) struct ClassInfo {
    pub cid: TUID,
    pub category: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub sub_categories: String,
}

/// Every class the factory offers, with the richer description where the
/// factory gives one.
pub(crate) fn classes(module: &Module) -> Vec<ClassInfo> {
    let factory = &module.factory;
    let mut info = unsafe { std::mem::zeroed::<PFactoryInfo>() };
    // SAFETY: plain calls into the factory with buffers of the right size.
    let vendor = if unsafe { factory.getFactoryInfo(&mut info) } == vst3::Steinberg::kResultOk {
        text(&info.vendor)
    } else {
        String::new()
    };
    let factory2 = factory.cast::<IPluginFactory2>();
    // The Unicode description first: a plugin with a name outside ASCII may
    // register it only there (the SDK's DEF_CLASS_W), and then the two older
    // calls have nothing to say about it at all.
    let factory3 = factory.cast::<IPluginFactory3>();
    let count = unsafe { factory.countClasses() };
    (0..count)
        .filter_map(|index| {
            // A class's own vendor, or the factory's when it names none.
            let described = |cid, category, name, class_vendor: String, version, sub_categories| ClassInfo {
                cid,
                category,
                name,
                vendor: if class_vendor.is_empty() { vendor.clone() } else { class_vendor },
                version,
                sub_categories,
            };
            if let Some(f3) = &factory3 {
                let mut info = unsafe { std::mem::zeroed::<PClassInfoW>() };
                if unsafe { f3.getClassInfoUnicode(index, &mut info) } == vst3::Steinberg::kResultOk {
                    use super::com::read_wide;
                    return Some(described(info.cid, text(&info.category), read_wide(&info.name), read_wide(&info.vendor), read_wide(&info.version), text(&info.subCategories)));
                }
            }
            if let Some(f2) = &factory2 {
                let mut info = unsafe { std::mem::zeroed::<PClassInfo2>() };
                if unsafe { f2.getClassInfo2(index, &mut info) } == vst3::Steinberg::kResultOk {
                    return Some(described(info.cid, text(&info.category), text(&info.name), text(&info.vendor), text(&info.version), text(&info.subCategories)));
                }
            }
            let mut info = unsafe { std::mem::zeroed::<PClassInfo>() };
            (unsafe { factory.getClassInfo(index, &mut info) } == vst3::Steinberg::kResultOk).then(|| ClassInfo {
                cid: info.cid,
                category: text(&info.category),
                name: text(&info.name),
                vendor: vendor.clone(),
                version: String::new(),
                sub_categories: String::new(),
            })
        })
        .collect()
}

/// A fixed-size C string field as text.
pub(crate) fn text(field: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = field.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A class id written the way bundles and the standard's own tools write
/// it: 32 hex digits, the four 32-bit words of the id in order.
#[must_use]
pub(crate) fn hex_of(tuid: &TUID) -> String {
    words_of(tuid).iter().map(|w| format!("{w:08X}")).collect()
}

/// [`hex_of`] read back.
#[must_use]
pub(crate) fn tuid_of(hex: &str) -> Option<TUID> {
    if hex.len() != 32 {
        return None;
    }
    let word = |i: usize| u32::from_str_radix(hex.get(i * 8..i * 8 + 8)?, 16).ok();
    Some(vst3::uid(word(0)?, word(1)?, word(2)?, word(3)?))
}

/// The four words a TUID was made from — the inverse of `vst3::uid`, whose
/// byte order differs on Windows.
fn words_of(tuid: &TUID) -> [u32; 4] {
    let b: Vec<u32> = tuid.iter().map(|&c| u32::from(c as u8)).collect();
    if cfg!(target_os = "windows") {
        [
            b[0] | b[1] << 8 | b[2] << 16 | b[3] << 24,
            b[6] | b[7] << 8 | b[4] << 16 | b[5] << 24,
            b[8] << 24 | b[9] << 16 | b[10] << 8 | b[11],
            b[12] << 24 | b[13] << 16 | b[14] << 8 | b[15],
        ]
    } else {
        [
            b[0] << 24 | b[1] << 16 | b[2] << 8 | b[3],
            b[4] << 24 | b[5] << 16 | b[6] << 8 | b[7],
            b[8] << 24 | b[9] << 16 | b[10] << 8 | b[11],
            b[12] << 24 | b[13] << 16 | b[14] << 8 | b[15],
        ]
    }
}

#[cfg(target_os = "macos")]
mod mac {
    //! The one piece of Core Foundation a VST3 needs: a reference to the
    //! bundle it was loaded from.

    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(allocator: *const c_void, path: *const u8, len: isize, is_dir: u8) -> *const c_void;
        fn CFBundleCreate(allocator: *const c_void, url: *const c_void) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    /// A `CFBundleRef`, released when dropped. Null for a bare binary.
    pub(super) struct Bundle(*const c_void);

    impl Bundle {
        pub(super) fn of(path: &Path) -> Self {
            if !path.is_dir() {
                return Self(std::ptr::null());
            }
            let bytes = path.as_os_str().as_bytes();
            // SAFETY: Core Foundation's own constructors, given a valid path;
            // a null result is handled by the plugin, as the standard allows.
            unsafe {
                let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 1);
                if url.is_null() {
                    return Self(std::ptr::null());
                }
                let bundle = CFBundleCreate(std::ptr::null(), url);
                CFRelease(url);
                Self(bundle)
            }
        }

        pub(super) fn as_ptr(&self) -> *const c_void {
            self.0
        }
    }

    impl Drop for Bundle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: created by `CFBundleCreate` above, released once.
                unsafe { CFRelease(self.0) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_id_round_trips_through_its_text() {
        let hex = "ABCDEF0123456789FEDCBA9876543210";
        let tuid = tuid_of(hex).unwrap();
        assert_eq!(hex_of(&tuid), hex);
        assert_eq!(tuid_of("short"), None);
    }
}
