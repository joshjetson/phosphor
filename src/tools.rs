//! The command line's song tools — `--export`, `--stems`, `--loudness`,
//! `--diff`, `--versions`, `--info` — as the terminal runs them: the
//! arguments handed to `phosphor_app`, what it says printed, and an exit
//! code a script can read. 0 is done, 1 is a song or a file that would
//! not do (with a sentence saying why), 2 is arguments that make no sense
//! (clap's own number for them), 130 is Ctrl+C. No sound device is
//! opened by any of them, so each runs over SSH and on a Raspberry Pi.

use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;

use phosphor_app::export::headless::{self, Stopped};
use phosphor_app::render::Progress;
use phosphor_app::song_tools::{self, Paint};

use crate::Cli;

/// A done command's exit code.
const OK: i32 = 0;
/// A song or a file that would not do.
const FAILED: i32 = 1;
/// Arguments that make no sense together.
const USAGE: i32 = 2;
/// Ctrl+C: the shell's own number for an interrupt.
const INTERRUPTED: i32 = 130;

/// The render's progress, a line on stderr replaced in place, when stderr
/// is a terminal: `\r` and clear-to-end, so the empty line a render ends
/// with clears it and the summary starts clean.
fn show(line: &str) {
    let mut err = std::io::stderr();
    let _ = write!(err, "\r{line}\x1b[K");
    let _ = err.flush();
}

fn shown() -> Option<&'static (dyn Fn(&str) + Sync)> {
    if std::io::stderr().is_terminal() { Some(&show) } else { None }
}

/// A progress a render can be stopped through. The first Ctrl+C asks the
/// render to stop, which takes its `.part` with it; a second one, while
/// the flag is already up — a load that will not finish, say — ends the
/// process outright. The order is what makes it so: the conditional exit
/// is checked before the flag is set.
fn stoppable() -> Arc<Progress> {
    let progress = Arc::new(Progress::default());
    #[cfg(unix)]
    {
        use signal_hook::{consts::SIGINT, flag};
        let _ = flag::register_conditional_shutdown(SIGINT, INTERRUPTED, progress.cancel.clone());
        let _ = flag::register(SIGINT, progress.cancel.clone());
    }
    progress
}

/// How a render ended, as an exit code, with the sentence for a refusal.
fn ended(outcome: Result<(), Stopped>, what: &str) -> i32 {
    match outcome {
        Ok(()) => OK,
        Err(Stopped::Cancelled) => {
            eprintln!("{what} cancelled \u{00b7} nothing written");
            INTERRUPTED
        }
        Err(Stopped::Refused(message)) => {
            eprintln!("{message}");
            FAILED
        }
    }
}

/// `--export`.
pub fn export(session: &Path, out: &Path, brace: bool, rate: Option<u32>) -> i32 {
    let progress = stoppable();
    let request = headless::Request { session, out, brace, rate };
    ended(headless::export(&request, &progress, |line| println!("{line}"), shown()), "export")
}

/// Colour on stdout, where it is taken (see [`Paint::for_terminal`]).
fn paint() -> Paint {
    Paint::for_terminal(std::io::stdout().is_terminal(), |key| std::env::var_os(key))
}

fn print(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

fn print_json(value: &song_tools::Json) {
    println!("{}", song_tools::pretty(value));
}

/// A song read for a tool that renders nothing: what will be missing is
/// `--info`'s to say, not a warning here.
fn open(session: &Path) -> Result<headless::Opened, i32> {
    headless::open(session, false, |_| {}).map_err(|stopped| ended(Err(stopped), "reading"))
}

/// Whichever song tool `cli` asks for, run, with its exit code; `None`
/// when it asks for none.
pub fn run(cli: &Cli) -> Option<i32> {
    // A switch for a tool with no tool to go with it would otherwise open
    // the interface, which is not what was asked for.
    let reads = cli.loudness.is_some() || cli.diff.is_some() || cli.versions.is_some() || cli.info.is_some();
    let stray = [
        (cli.json && !reads, "--json goes with --loudness, --diff, --versions or --info"),
        (cli.format.is_some() && cli.stems.is_none() && cli.scan_plugin.is_none(), "--format goes with --stems"),
        (matches!(cli.version, Some(Some(_))) && cli.diff.is_none(), "--version N goes with --diff SONG"),
    ];
    if let Some((_, message)) = stray.iter().find(|(stray, _)| *stray) {
        eprintln!("{message} \u{00b7} see phosphor --help");
        return Some(USAGE);
    }
    if let Some(session) = &cli.stems {
        let format = match cli.format.as_deref().map(headless::stems_format).transpose() {
            Ok(format) => format,
            Err(message) => {
                eprintln!("{message}");
                return Some(USAGE);
            }
        };
        let request = headless::StemsRequest { session, out: cli.out.as_deref().unwrap_or(Path::new(".")), format, rate: cli.sample_rate };
        let progress = stoppable();
        return Some(ended(headless::stems(&request, &progress, |line| println!("{line}"), shown()), "stems"));
    }
    if let Some(path) = &cli.loudness {
        return Some(loudness(path, cli.json));
    }
    if let Some(paths) = &cli.diff {
        return Some(diff(paths, cli.version.flatten(), cli.json));
    }
    if let Some(session) = &cli.versions {
        let list = match song_tools::versions::of(session) {
            Ok(list) => list,
            Err(message) => {
                eprintln!("{message}");
                return Some(FAILED);
            }
        };
        if cli.json {
            print_json(&song_tools::versions::json(&list));
        } else {
            print(&song_tools::versions::lines(session, &list, phosphor_app::wall_clock::now()));
        }
        return Some(OK);
    }
    if let Some(session) = &cli.info {
        return Some(match open(session) {
            Ok(opened) => {
                let info = song_tools::info::of(opened);
                if cli.json {
                    print_json(&info.json());
                } else {
                    print(&info.lines(paint()));
                }
                OK
            }
            Err(code) => code,
        });
    }
    None
}

/// `--loudness`: a song rendered and measured, or a file read.
fn loudness(path: &Path, json: bool) -> i32 {
    use song_tools::loudness;
    let reading = if loudness::is_audio_file(path) {
        loudness::of_file(path).map_err(|message| {
            eprintln!("{message}");
            FAILED
        })
    } else {
        let progress = stoppable();
        loudness::of_song(path, &progress, |line| eprintln!("{line}"), shown()).map_err(|stopped| ended(Err(stopped), "measuring"))
    };
    match reading {
        Ok(reading) if json => {
            print_json(&loudness::json(&reading));
            OK
        }
        Ok(reading) => {
            print(&loudness::lines(&reading));
            OK
        }
        Err(code) => code,
    }
}

/// `--diff a b`, or `--diff song --version N`, with diff(1)'s exit codes:
/// 0 the same, 1 different, 2 trouble — a song that would not read, or
/// arguments that make no sense.
fn diff(paths: &[std::path::PathBuf], version: Option<usize>, json: bool) -> i32 {
    use song_tools::diff::TROUBLE;
    let (before, after) = match (paths, version) {
        ([a, b], None) => (a.clone(), b.clone()),
        ([song], Some(n)) => match song_tools::versions::pick(song, n) {
            Ok(kept) => (kept, song.clone()),
            Err(message) => {
                eprintln!("{message}");
                return TROUBLE;
            }
        },
        _ => {
            eprintln!("--diff takes two songs, or one song and --version N \u{00b7} see phosphor --help");
            return TROUBLE;
        }
    };
    let (a, b) = match (open(&before), open(&after)) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return TROUBLE,
    };
    let diff = song_tools::diff::between(&a, &b);
    if json {
        print_json(&diff.json());
    } else {
        print(&diff.lines());
    }
    diff.exit_code()
}
