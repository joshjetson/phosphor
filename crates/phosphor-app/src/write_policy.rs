//! A guard on every crate's source: files are written through
//! [`crate::safe_file::write`], never with a plain `fs::write` or a file
//! created in place. A plain write truncates the old file before the new
//! bytes are down, and one crash there once cost a player every setting.
//!
//! Test code is left alone — it writes scratch files of its own — and so is
//! the short list below, each for its reason.

use std::path::{Path, PathBuf};

/// Files allowed to open files for writing themselves, and why.
const ALLOWED: &[&str] = &[
    // The helper itself.
    "crates/phosphor-core/src/safe_file.rs",
    // Audio written as it streams, under a `.part` name until committed.
    "crates/phosphor-app/src/audio_file/part.rs",
    // The debug log: appended to a line at a time, never the player's data.
    "crates/phosphor-tui/src/debug_log.rs",
    // This guard, which names what it looks for.
    "crates/phosphor-app/src/write_policy.rs",
];

/// What opens a file for writing in place.
const WRITES: &[&str] = &["fs::write(", "File::create(", "File::options(", "OpenOptions"];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// A file that is test code by its name: `tests.rs`, `test_*.rs`, `*_tests.rs`.
fn is_test_file(path: &Path) -> bool {
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
    name == "tests" || name.starts_with("test_") || name.ends_with("_tests")
}

/// An attribute that keeps the next item to test builds.
fn is_test_cfg(line: &str) -> bool {
    line.starts_with("#[cfg(") && line.contains("test") && !line.contains("not(test")
}

/// Every line of `text` outside test-only items and comments, numbered
/// from 1.
fn shipped_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        let trimmed = line.trim_start();
        if is_test_cfg(trimmed) {
            // Past any further attributes, then the item: one line ending
            // `;`, or everything to its closing brace.
            let mut depth = 0i32;
            let mut opened = false;
            for (_, item) in lines.by_ref() {
                let item = item.trim_start();
                if !opened && item.starts_with("#[") {
                    continue;
                }
                depth += item.matches('{').count() as i32 - item.matches('}').count() as i32;
                opened |= item.contains('{');
                if (opened && depth <= 0) || (!opened && item.ends_with(';')) {
                    break;
                }
            }
            continue;
        }
        if !trimmed.starts_with("//") {
            out.push((i + 1, line));
        }
    }
    out
}

/// Whether `line` writes a file in place: one of [`WRITES`], and not as the
/// tail of a longer name (`WavFile::create` writes through a `.part`).
fn writes_in_place(line: &str) -> bool {
    WRITES.iter().any(|pattern| {
        line.match_indices(pattern).any(|(at, _)| {
            !line[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    })
}

#[test]
fn player_files_are_written_through_safe_file() {
    let root = workspace();
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        rust_files(&krate.path().join("src"), &mut files);
    }
    assert!(files.len() > 100, "the source was not found from {}", root.display());

    let mut found = Vec::new();
    for path in files.iter().filter(|p| !is_test_file(p)) {
        let relative = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        if ALLOWED.contains(&relative.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for (number, line) in shipped_lines(&text) {
            if writes_in_place(line) {
                found.push(format!("{relative}:{number}: {}", line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "write player files through safe_file::write:\n{}", found.join("\n"));
}

#[test]
fn the_guard_sees_a_plain_write_and_skips_tests() {
    let text = "fn save() {\n    std::fs::write(p, b)?;\n}\n#[cfg(test)]\nmod tests {\n    fn t() { std::fs::write(p, b).unwrap(); }\n}\nfn after() { File::create(p); }\n";
    let hits: Vec<usize> = shipped_lines(text).into_iter().filter(|(_, l)| writes_in_place(l)).map(|(n, _)| n).collect();
    assert_eq!(hits, vec![2, 8]);
    assert!(!writes_in_place("let wav = WavFile::create(path, rate)?;"));
}
