//! A guard on every crate's source: files are written through
//! [`crate::safe_file::write`], never with a plain `fs::write` or a file
//! created in place. A plain write truncates the old file before the new
//! bytes are down, and one crash there once cost a player every setting.
//!
//! Test code is left alone — it writes scratch files of its own — and so is
//! the short list below, each for its reason. Code kept to tests *and* a
//! feature (`cfg(any(test, feature = …))`) ships, so it is checked.

use std::path::{Path, PathBuf};

/// Files allowed to open files for writing themselves, and why.
const ALLOWED: &[&str] = &[
    // The helper itself.
    "crates/phosphor-core/src/safe_file.rs",
    // Audio written as it streams, under a `.part` name until committed.
    "crates/phosphor-app/src/audio_file/part.rs",
    // The debug log: appended to a line at a time, never the player's data.
    "crates/phosphor-tui/src/debug_log.rs",
    // The plugin the tests load: a crate only tests build, laying copies
    // of itself into scratch folders.
    "crates/phosphor-test-plugin/src/lib.rs",
    // This guard, which names what it looks for.
    "crates/phosphor-app/src/write_policy.rs",
];

/// What writes a file in place, as it reads with the spaces taken out
/// around `::` and before `(`. `fs::write` and `fs::copy` without the
/// bracket also catch an import of them, which a bare `write(` would use.
const WRITES: &[&str] = &[
    "fs::write",
    "fs::copy",
    "File::create(",
    "File::create_new(",
    "File::options(",
    "OpenOptions",
];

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

/// An attribute that keeps the next item to test builds only: `cfg(test)`
/// or `cfg(all(test, …))`, never `cfg(any(test, …))`.
fn is_test_cfg(line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test,")
}

/// The braces in `line` outside string and character literals, as opened
/// minus closed. `in_string` carries a string across lines.
fn brace_balance(line: &str, in_string: &mut bool) -> (i32, bool) {
    let chars: Vec<char> = line.chars().collect();
    let (mut balance, mut opened, mut i) = (0, false, 0);
    while i < chars.len() {
        let c = chars[i];
        if *in_string {
            match c {
                '\\' => i += 1,
                '"' => *in_string = false,
                _ => {}
            }
        } else {
            match c {
                '"' => *in_string = true,
                '/' if chars.get(i + 1) == Some(&'/') => break,
                // `'{'` and `'\''`: a character, not a brace or a lifetime.
                '\'' if chars.get(i + 2) == Some(&'\'') => i += 2,
                '\'' if chars.get(i + 1) == Some(&'\\') => {
                    while i + 1 < chars.len() && chars[i + 1] != '\'' {
                        i += 1;
                    }
                    i += 1;
                }
                '{' => {
                    balance += 1;
                    opened = true;
                }
                '}' => balance -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    (balance, opened)
}

/// Every line of `text` outside test-only items, numbered from 1, with
/// comment lines left out.
fn shipped_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        let trimmed = line.trim_start();
        if is_test_cfg(trimmed) {
            // Past any further attributes, then the item: one line ending
            // `;`, or everything to its closing brace.
            let (mut depth, mut opened, mut in_string) = (0, false, false);
            for (_, item) in lines.by_ref() {
                let item = item.trim_start();
                if !opened && item.starts_with("#[") {
                    continue;
                }
                let (balance, opens) = brace_balance(item, &mut in_string);
                depth += balance;
                opened |= opens;
                if (opened && depth <= 0) || (!opened && item.trim_end().ends_with(';')) {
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

/// The shipped code as one string, the spaces around `::` and before `(`
/// taken out, so a call split across lines reads as it would on one; and
/// for each character the line it came from.
fn joined(lines: &[(usize, &str)]) -> (String, Vec<usize>) {
    let (mut text, mut from) = (String::new(), Vec::new());
    let mut pending_space: Option<usize> = None;
    for &(number, line) in lines {
        for c in line.chars().chain(std::iter::once('\n')) {
            if c.is_whitespace() {
                pending_space.get_or_insert(number);
                continue;
            }
            if let Some(at) = pending_space.take() {
                let glued = text.ends_with(':') || c == ':' || c == '(';
                if !glued && !text.is_empty() {
                    text.push(' ');
                    from.push(at);
                }
            }
            text.push(c);
            from.push(number);
        }
    }
    (text, from)
}

/// The line of every place in `lines` that writes a file in place: one of
/// [`WRITES`], and not as the tail of a longer name (`WavFile::create`
/// writes through a `.part`).
fn writes_in_place(lines: &[(usize, &str)]) -> Vec<usize> {
    let (text, from) = joined(lines);
    let mut found: Vec<usize> = WRITES
        .iter()
        .flat_map(|pattern| text.match_indices(pattern).map(|(at, _)| at))
        .filter(|&at| !text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_'))
        .map(|at| from[text[..at].chars().count()])
        .collect();
    found.sort_unstable();
    found.dedup();
    found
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
        let lines = shipped_lines(&text);
        for number in writes_in_place(&lines) {
            found.push(format!("{relative}:{number}: {}", text.lines().nth(number - 1).unwrap_or_default().trim()));
        }
    }
    assert!(found.is_empty(), "write player files through safe_file::write:\n{}", found.join("\n"));
}

#[test]
fn the_guard_sees_a_plain_write_and_skips_tests() {
    let text = "\
fn save() {
    std::fs::write(p, b)?;
}
#[cfg(test)]
mod tests {
    fn t() { let s = \"}\"; let c = '}'; std::fs::write(p, b).unwrap(); }
    fn u() { std::fs::write(p, b).unwrap(); }
}
fn after() { File::create(p); }
use std::fs::write;
fn split() {
    std::fs
        ::write (p, b);
    let f = File::create_new(p);
    fs::copy(a, b);
}
#[cfg(any(test, feature = \"x\"))]
fn ships() { OpenOptions::new(); }
";
    assert_eq!(writes_in_place(&shipped_lines(text)), vec![2, 9, 10, 12, 14, 15, 18]);
    assert!(writes_in_place(&[(1, "let wav = WavFile::create(path, rate)?;")]).is_empty());
}
