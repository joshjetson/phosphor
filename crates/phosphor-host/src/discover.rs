//! Where plugins live on this computer — the walk, not the loading.
//!
//! Every standard folder for each format, per operating system, plus
//! `CLAP_PATH`, which the CLAP standard says a host must honour. Only the
//! file system is touched here: nothing is opened or loaded, so this is
//! cheap enough to do on every launch, and what it finds is checked against
//! the scan cache by size and modification time before anything is loaded.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::Format;

/// One plugin file (or bundle) found on disk, and the fingerprint that says
/// whether it has changed since it was last scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub format: Format,
    pub path: PathBuf,
    /// Seconds since 1970 of the last change, of the file or of the bundle's
    /// binary.
    pub mtime: u64,
    pub size: u64,
}

/// How deep a vendor's folders are followed. Vendors nest (`u-he/Diva.clap`,
/// `Native Instruments/…`); nothing real goes deeper than a few levels, and
/// a bound keeps a symlink loop from walking forever.
const MAX_DEPTH: usize = 6;

/// The folders `format` is looked for in, in priority order: the user's own
/// first. `env` reads an environment variable, so tests can supply their own.
#[must_use]
pub fn search_paths(format: Format, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let home = env("HOME").map(PathBuf::from);
    let mut paths = Vec::new();
    if format == Format::Clap {
        if let Some(list) = env("CLAP_PATH") {
            paths.extend(std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()));
        }
    }
    let under_home = |rest: &str| home.as_ref().map(|h| h.join(rest));
    match (format, std::env::consts::OS) {
        (Format::Clap, "macos") => {
            paths.extend(under_home("Library/Audio/Plug-Ins/CLAP"));
            paths.push("/Library/Audio/Plug-Ins/CLAP".into());
        }
        (Format::Vst3, "macos") => {
            paths.extend(under_home("Library/Audio/Plug-Ins/VST3"));
            paths.push("/Library/Audio/Plug-Ins/VST3".into());
            paths.push("/Network/Library/Audio/Plug-Ins/VST3".into());
        }
        (Format::Clap, "windows") => {
            paths.extend(env("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs/Common/CLAP")));
            paths.extend(env("COMMONPROGRAMFILES").map(|d| PathBuf::from(d).join("CLAP")));
        }
        (Format::Vst3, "windows") => {
            paths.extend(env("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs/Common/VST3")));
            paths.extend(env("COMMONPROGRAMFILES").map(|d| PathBuf::from(d).join("VST3")));
        }
        (Format::Clap, _) => {
            paths.extend(under_home(".clap"));
            paths.push("/usr/lib/clap".into());
        }
        (Format::Vst3, _) => {
            paths.extend(under_home(".vst3"));
            for dir in ["/usr/lib64/vst3", "/usr/lib/vst3", "/usr/local/lib64/vst3", "/usr/local/lib/vst3"] {
                paths.push(dir.into());
            }
        }
    }
    paths
}

/// Every plugin of every format in the standard folders, each path once.
#[must_use]
pub fn find_all(env: &dyn Fn(&str) -> Option<String>) -> Vec<Candidate> {
    let mut found = Vec::new();
    for format in Format::ALL {
        for dir in search_paths(format, env) {
            walk(&dir, format, 0, &mut found);
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(c.path.clone()));
    found
}

/// The process's own environment, for [`find_all`] and [`search_paths`].
#[must_use]
pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn walk(dir: &Path, format: Format, depth: usize, found: &mut Vec<Candidate>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        let is_plugin = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
        if is_plugin {
            if let Some(candidate) = candidate(format, &path) {
                found.push(candidate);
            }
        } else if depth < MAX_DEPTH && path.is_dir() {
            walk(&path, format, depth + 1, found);
        }
    }
}

/// `path` as a candidate, fingerprinted. A bundle — a folder — is
/// fingerprinted by the newest file inside its `Contents`, because updating a
/// plugin rewrites its binary, not the folder around it.
#[must_use]
pub fn candidate(format: Format, path: &Path) -> Option<Candidate> {
    let meta = std::fs::metadata(path).ok()?;
    let (mtime, size) = if meta.is_dir() {
        newest_inside(&path.join("Contents"), 0).unwrap_or((seconds(&meta), 0))
    } else {
        (seconds(&meta), meta.len())
    };
    Some(Candidate { format, path: path.to_path_buf(), mtime, size })
}

/// The newest modification time under `dir` and the total size of what is
/// there.
fn newest_inside(dir: &Path, depth: usize) -> Option<(u64, u64)> {
    let mut newest = None::<u64>;
    let mut size = 0;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if depth < MAX_DEPTH {
                if let Some((m, s)) = newest_inside(&entry.path(), depth + 1) {
                    newest = Some(newest.map_or(m, |n| n.max(m)));
                    size += s;
                }
            }
        } else {
            let m = seconds(&meta);
            newest = Some(newest.map_or(m, |n| n.max(m)));
            size += meta.len();
        }
    }
    newest.map(|n| (n, size))
}

fn seconds(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-discover-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn clap_path_is_looked_in_first() {
        let env = |name: &str| match name {
            "CLAP_PATH" => Some(std::env::join_paths(["/one", "/two"]).unwrap().into_string().unwrap()),
            "HOME" => Some("/home/me".into()),
            // Where the standard folders are on Windows, which has no HOME
            // of the kind the others use.
            "LOCALAPPDATA" => Some("C:/Users/me/AppData/Local".into()),
            "COMMONPROGRAMFILES" => Some("C:/Program Files/Common Files".into()),
            _ => None,
        };
        let paths = search_paths(Format::Clap, &env);
        assert_eq!(&paths[..2], [PathBuf::from("/one"), PathBuf::from("/two")]);
        assert!(paths.len() > 2, "the standard folders follow");
        assert!(!search_paths(Format::Vst3, &env).contains(&PathBuf::from("/one")), "CLAP_PATH is CLAP's");
    }

    #[test]
    fn plugins_are_found_inside_vendor_folders_and_bundles_are_not_entered() {
        let dir = scratch("walk");
        std::fs::create_dir_all(dir.join("vendor/deeper")).unwrap();
        std::fs::write(dir.join("Top.clap"), b"x").unwrap();
        std::fs::write(dir.join("vendor/deeper/Nested.clap"), b"xyz").unwrap();
        std::fs::write(dir.join("vendor/readme.txt"), b"not a plugin").unwrap();
        // A bundle: a folder named .clap with the binary inside.
        std::fs::create_dir_all(dir.join("Bundle.clap/Contents/MacOS")).unwrap();
        std::fs::write(dir.join("Bundle.clap/Contents/MacOS/Bundle"), b"binary!").unwrap();
        std::fs::write(dir.join("Bundle.clap/Contents/MacOS/Inner.clap"), b"must not be found").unwrap();

        let env = |name: &str| (name == "CLAP_PATH").then(|| dir.to_string_lossy().into_owned());
        let found: Vec<_> = find_all(&env).into_iter().filter(|c| c.path.starts_with(&dir)).collect();
        let names: Vec<_> = found.iter().map(|c| c.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Bundle.clap", "Top.clap", "Nested.clap"]);
        assert_eq!(found[0].size, 7 + 17, "a bundle is sized by what is inside it");
        assert_eq!(found[1].size, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
