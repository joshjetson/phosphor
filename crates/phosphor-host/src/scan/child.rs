//! The scanning child: `phosphor --scan-plugin <path> --format clap`.
//!
//! It loads one plugin file, prints one line per plugin in it, and exits.
//! Every line it means is marked, because plugins print things too — a
//! licence banner, a debug line — and those must not be read as answers.
//! It never touches a session, an audio device or the terminal.

use std::io::Write;
use std::path::Path;

use super::{Found, Reason};
use crate::Format;

/// What starts every line the parent should read.
pub const MARK: &str = "phosphor-scan ";

/// What starts the line saying why the file could not be read.
pub const REFUSED: &str = "phosphor-scan-refused ";

/// The last line of a scan that finished: a file can hold no plugins at
/// all, and silence must not read as an empty answer.
pub const DONE: &str = "phosphor-scan-done";

/// Scan `path` as `format`, print the answer to stdout, and return the
/// process's exit code: 0 with the plugins listed, 2 when the file would not
/// load (and why, on its own line), 64 for a request that makes no sense.
#[must_use]
pub fn run(format: &str, path: &Path) -> i32 {
    let Some(format) = Format::from_key(format) else {
        eprintln!("--format takes clap or vst3");
        return 64;
    };
    let mut out = std::io::stdout().lock();
    match super::scan_here(format, path) {
        Ok(found) => {
            for plugin in found {
                if let Ok(json) = serde_json::to_string(&plugin) {
                    let _ = writeln!(out, "{MARK}{json}");
                }
            }
            let _ = writeln!(out, "{DONE}");
            let _ = out.flush();
            0
        }
        Err(reason) => {
            let _ = writeln!(out, "{REFUSED}{reason}");
            let _ = out.flush();
            2
        }
    }
}

/// What a child said: its plugins, or the reason it gave. `None` when it
/// said nothing that can be read.
#[must_use]
pub fn read(stdout: &str) -> Option<Result<Vec<Found>, Reason>> {
    let mut found = Vec::new();
    for line in stdout.lines() {
        if let Some(reason) = line.strip_prefix(REFUSED) {
            return Some(Err(reason.trim().to_string()));
        }
        if let Some(json) = line.strip_prefix(MARK) {
            found.push(serde_json::from_str(json).ok()?);
        }
        if line == DONE {
            return Some(Ok(found));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugins_own_chatter_is_not_read_as_an_answer() {
        let plugin = Found {
            format: Format::Clap,
            id: "a.b".into(),
            name: "B".into(),
            vendor: String::new(),
            version: String::new(),
            path: "/x.clap".into(),
            instrument: true,
        };
        let out = format!("Licensed to: nobody\n{MARK}{}\nbye\n{DONE}\n", serde_json::to_string(&plugin).unwrap());
        assert_eq!(read(&out), Some(Ok(vec![plugin])));
        assert_eq!(read(&format!("{DONE}\n")), Some(Ok(vec![])), "a file with no plugins in it");
        assert_eq!(read("just chatter\n"), None);
        assert_eq!(read(&format!("{MARK}{{not json")), None);
        assert_eq!(read(&format!("{REFUSED}would not load\n")), Some(Err("would not load".into())));
    }
}
