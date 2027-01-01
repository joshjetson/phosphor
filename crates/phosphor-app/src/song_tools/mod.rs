//! Things a player can do to a song without opening the interface: the
//! command line's `--loudness`, `--diff`, `--versions` and `--info` (the
//! stems are the export's — [`crate::export::headless::stems`]).
//!
//! Each reads the song the way opening it does
//! ([`crate::export::headless::open`]) and never writes to it: what these
//! make is words on the terminal, or JSON for a script. The binary only
//! parses the arguments and prints; everything said is worked out here, so
//! the tests read the same lines a player does.

pub mod diff;
pub mod info;
pub mod loudness;
pub mod versions;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod stems_tests;
#[cfg(test)]
mod info_tests;

/// What `--json` prints.
pub use serde_json::Value as Json;

/// JSON as `--json` prints it: indented, for a person reading it too.
#[must_use]
pub fn pretty(value: &Json) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// How the terminal is written to: whether it takes colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Paint {
    pub colour: bool,
}

impl Paint {
    /// Colour on a terminal — `tty` — unless the environment (`var`) says
    /// otherwise: `NO_COLOR` set, or a `TERM` of `dumb`, which takes no
    /// escape codes at all.
    #[must_use]
    pub fn for_terminal(tty: bool, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Self {
        let dumb = var("TERM").is_some_and(|term| term == "dumb");
        Self { colour: tty && var("NO_COLOR").is_none() && !dumb }
    }

    /// `text` in red, where colour is taken: what is missing.
    #[must_use]
    pub fn red(self, text: &str) -> String {
        if self.colour { format!("\x1b[31m{text}\x1b[0m") } else { text.to_string() }
    }
}

/// What kind of strip a row is, in the word the tools print and their
/// JSON carries: `track`, `group`, `return` or `master`.
#[must_use]
pub fn strip_kind(track: &crate::state::TrackState) -> &'static str {
    if track.is_master() {
        "master"
    } else if track.return_slot().is_some() {
        "return"
    } else if track.is_group() {
        "group"
    } else {
        "track"
    }
}

/// The strip at `row` as the tools name it: a track or a group by its
/// name, a return by its letter and its name as its row wears them
/// (`return A rvb`), and the master.
#[must_use]
pub fn strip_name(nav: &crate::state::NavState, row: usize) -> String {
    let track = &nav.tracks[row];
    match track.return_slot() {
        _ if track.is_master() => "master".into(),
        Some(slot) => format!("return {} {}", nav.return_letter(slot).unwrap_or('?'), nav.return_name(slot).unwrap_or_default()),
        None => track.name.clone(),
    }
}

/// The sound on a track's instrument by name: the player's preset it was
/// loaded from or saved as, else the factory patch (or drum kit) its
/// selectors point at. `None` where neither names one.
#[must_use]
pub fn patch(track: &crate::state::TrackState) -> Option<String> {
    use crate::state::add_browser::catalog;
    let kind = track.instrument_type?;
    track.preset.clone().or_else(|| {
        let at = crate::factory::place(kind, &track.synth_params)?;
        // A kit by the name the browser gives it: `LinnDrum`, not `linn`.
        if kind == crate::state::InstrumentType::DrumRack {
            return Some(catalog::kit_name(at).to_string());
        }
        crate::factory::name(kind, at).map(catalog::tidy)
    })
}

/// `3:07`, `1:02:45`: a length in seconds as a player reads it.
#[must_use]
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A level in dB with one decimal and a real minus sign, or `-inf` for
/// silence.
#[must_use]
pub fn db(value: Option<f64>) -> String {
    value.map_or_else(|| "\u{2212}inf".to_string(), crate::export::signed)
}

/// `1 clip`, `3 clips`.
#[must_use]
pub fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_levels_read_as_a_player_reads_them() {
        assert_eq!(clock(187.4), "3:07");
        assert_eq!(clock(3765.0), "1:02:45");
        assert_eq!(db(Some(-14.04)), "\u{2212}14.0");
        assert_eq!(db(None), "\u{2212}inf");
        assert_eq!(count(1, "clip"), "1 clip");
        assert_eq!(Paint { colour: false }.red("x"), "x");
        assert_eq!(Paint { colour: true }.red("x"), "\x1b[31mx\x1b[0m");
    }

    /// Colour on a terminal, but not under `NO_COLOR`, nor on a dumb one,
    /// nor into a pipe.
    #[test]
    fn colour_is_only_where_the_terminal_takes_it() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| std::ffi::OsString::from(v))
        };
        assert!(Paint::for_terminal(true, env(&[("TERM", "xterm-256color")])).colour);
        assert!(!Paint::for_terminal(true, env(&[("TERM", "dumb")])).colour);
        assert!(!Paint::for_terminal(true, env(&[("NO_COLOR", "1")])).colour);
        assert!(!Paint::for_terminal(false, env(&[])).colour);
    }
}
