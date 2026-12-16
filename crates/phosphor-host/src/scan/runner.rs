//! Running a scan: a few children at once, each on a clock.
//!
//! Every plugin file whose fingerprint the cache does not already know is
//! handed to a child process. A child that answers in time has its answer
//! kept; one that crashes, hangs past the time limit or prints nothing
//! readable puts its file on the skip list with the reason, and the scan
//! goes on. A scan can be stopped at any moment: the children running are
//! killed, everything already answered is kept, and the files not reached
//! are simply scanned next time — they are not skipped, because nothing is
//! known against them.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::cache::{Cache, Scanned};
use super::{child, vst3, Found, Reason};
use crate::discover::Candidate;
use crate::Format;

/// How long one plugin file is given to answer. Some first-run licence
/// checks are slow; anything slower than this is not coming back.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// The most children at once. Scanning is mostly waiting on plugins'
/// own start-up; more than this only fights the plugins for the disk.
pub const MAX_CHILDREN: usize = 4;

/// What starts a child to scan one file.
pub trait Scanner: Sync {
    fn command(&self, format: Format, path: &Path) -> Command;
}

/// The real thing: this program, run again as `--scan-plugin`.
pub struct SelfScanner;

impl Scanner for SelfScanner {
    fn command(&self, format: Format, path: &Path) -> Command {
        let exe = std::env::current_exe().unwrap_or_else(|_| "phosphor".into());
        let mut command = Command::new(exe);
        command.arg("--scan-plugin").arg(path).arg("--format").arg(format.key());
        command
    }
}

/// How far a scan has got, for whoever is watching from another thread,
/// and the switch that stops it.
#[derive(Debug, Default)]
pub struct Progress {
    /// Files that need a child, and how many of them have answered.
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    pub cancel: AtomicBool,
    /// The file most recently started, for the progress line.
    current: Mutex<String>,
}

impl Progress {
    /// The name of the file being scanned now.
    #[must_use]
    pub fn current(&self) -> String {
        self.current.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn started(&self, path: &Path) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = name;
    }
}

/// How a scan is run.
pub struct Options {
    pub children: usize,
    pub timeout: Duration,
    /// Try the skip list again, rather than trusting it.
    pub retry_skipped: bool,
}

impl Default for Options {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(2, usize::from);
        Self { children: (cores / 2).clamp(1, MAX_CHILDREN), timeout: TIMEOUT, retry_skipped: false }
    }
}

/// Scan `candidates` against what `known` already says, and return the new
/// cache: one entry per candidate that was answered for. A stopped scan
/// returns what it had.
#[must_use]
pub fn run(candidates: &[Candidate], known: &Cache, scanner: &dyn Scanner, options: &Options, progress: &Progress) -> Cache {
    let mut answered: Vec<Option<Scanned>> = vec![None; candidates.len()];
    let mut queue = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        match known.get(candidate) {
            Some(old) if !(options.retry_skipped && old.skipped.is_some()) => answered[index] = Some(old.clone()),
            _ => match quick_look(candidate) {
                Some(found) => answered[index] = Some(Scanned::of(candidate, Ok(found))),
                None => queue.push(index),
            },
        }
    }

    progress.total.store(queue.len(), Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..options.children.max(1).min(queue.len()) {
            scope.spawn(|| loop {
                if progress.cancel.load(Ordering::Relaxed) {
                    return;
                }
                let Some(&index) = queue.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                let candidate = &candidates[index];
                progress.started(&candidate.path);
                let Some(answer) = scan_in_child(candidate, scanner, options.timeout, &progress.cancel) else {
                    return; // stopped: not an answer, so not remembered
                };
                results.lock().unwrap_or_else(PoisonError::into_inner).push((index, answer));
                progress.done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    for (index, answer) in results.into_inner().unwrap_or_else(PoisonError::into_inner) {
        answered[index] = Some(Scanned::of(&candidates[index], answer));
    }
    Cache { version: known.version, files: answered.into_iter().flatten().collect() }
}

/// What can be known about a file without loading it — a VST3's own
/// description of itself.
fn quick_look(candidate: &Candidate) -> Option<Vec<Found>> {
    match candidate.format {
        Format::Vst3 => vst3::from_moduleinfo(&candidate.path),
        Format::Clap => None,
    }
}

/// One file through one child. `None` when the scan was stopped before it
/// answered.
fn scan_in_child(candidate: &Candidate, scanner: &dyn Scanner, timeout: Duration, cancel: &AtomicBool) -> Option<Result<Vec<Found>, Reason>> {
    let mut command = scanner.command(candidate.format, &candidate.path);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return Some(Err(format!("could not be scanned ({e})"))),
    };
    // Read as it is written, on a thread of its own: a chatty plugin that
    // fills the pipe would otherwise block until the clock ran out.
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(out) = stdout.as_mut() {
            let _ = out.read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            end(&mut child);
            return None;
        }
        if started.elapsed() > timeout {
            end(&mut child);
            return Some(Err(format!("took too long to answer (over {} s)", timeout.as_secs())));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                end(&mut child);
                return Some(Err(format!("could not be scanned ({e})")));
            }
        }
    };
    let text = reader.join().unwrap_or_default();
    Some(match child::read(&text) {
        Some(answer) => answer,
        None if status.success() => Err("answered with something Phosphor could not read".into()),
        None => Err(died(&status)),
    })
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Why a child that ended without answering ended.
fn died(status: &std::process::ExitStatus) -> Reason {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // Nothing here sends a kill to a child it is still waiting on, so a
        // kill came from outside — on macOS, the system refusing to run an
        // unsigned or quarantined plugin.
        if status.signal() == Some(9) && cfg!(target_os = "macos") {
            return "was stopped by macOS \u{00b7} allow it in System Settings \u{203a} Privacy & Security".into();
        }
    }
    let _ = status;
    "crashed while scanning".into()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A stand-in for the real child: a shell line per file, chosen by the
    /// file's name, so every way a child can end is one file away.
    struct FakeScanner;

    impl Scanner for FakeScanner {
        fn command(&self, _format: Format, path: &Path) -> Command {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let found = format!(
                r#"{}{{"format":"clap","id":"fake.{name}","name":"{name}","path":"{}","instrument":true}}"#,
                child::MARK,
                path.display()
            );
            let script = match name.as_str() {
                "slow" => "sleep 30".to_string(),
                "crash" => "kill -SEGV $$".to_string(),
                "refuse" => format!("echo '{}not a plugin'; exit 2", child::REFUSED),
                "mumble" => "echo hello".to_string(),
                _ => format!("echo 'chatter'; echo '{found}'; echo '{}'", child::DONE),
            };
            let mut command = Command::new("sh");
            command.arg("-c").arg(script);
            command
        }
    }

    fn candidates(names: &[&str]) -> Vec<Candidate> {
        names
            .iter()
            .map(|n| Candidate { format: Format::Clap, path: format!("/fake/{n}.clap").into(), mtime: 1, size: 1 })
            .collect()
    }

    fn quick() -> Options {
        Options { children: 4, timeout: Duration::from_millis(600), retry_skipped: false }
    }

    #[test]
    fn every_way_a_child_can_end_is_answered_for() {
        let files = candidates(&["good", "slow", "crash", "refuse", "mumble"]);
        let progress = Progress::default();
        let started = Instant::now();
        let cache = run(&files, &Cache::default(), &FakeScanner, &quick(), &progress);
        assert!(started.elapsed() < Duration::from_secs(5), "the slow one held the scan up");
        let reason = |n: &str| cache.files.iter().find(|f| f.path.ends_with(format!("{n}.clap"))).unwrap().skipped.clone();
        assert_eq!(cache.plugins().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["fake.good"]);
        assert_eq!(reason("good"), None);
        assert!(reason("slow").unwrap().starts_with("took too long"));
        assert_eq!(reason("crash").as_deref(), Some("crashed while scanning"));
        assert_eq!(reason("refuse").as_deref(), Some("not a plugin"));
        assert!(reason("mumble").unwrap().contains("could not read"));
        assert_eq!(progress.done.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn a_known_file_is_not_scanned_again_and_the_skip_list_is_retried_on_request() {
        let files = candidates(&["good", "slow"]);
        let progress = Progress::default();
        let first = run(&files, &Cache::default(), &FakeScanner, &quick(), &progress);
        let again = Progress::default();
        let second = run(&files, &first, &FakeScanner, &quick(), &again);
        assert_eq!(again.total.load(Ordering::Relaxed), 0, "an unchanged file was loaded again");
        assert_eq!(second, first);
        let retry = Progress::default();
        let _ = run(&files, &first, &FakeScanner, &Options { retry_skipped: true, ..quick() }, &retry);
        assert_eq!(retry.total.load(Ordering::Relaxed), 1, "only the skipped file is tried again");
    }

    #[test]
    fn a_stopped_scan_keeps_what_it_has_and_skips_nothing_it_did_not_reach() {
        let files = candidates(&["slow", "good"]);
        let progress = Progress::default();
        let options = Options { children: 1, timeout: Duration::from_secs(20), retry_skipped: false };
        let started = Instant::now();
        let cache = std::thread::scope(|scope| {
            let job = scope.spawn(|| run(&files, &Cache::default(), &FakeScanner, &options, &progress));
            std::thread::sleep(Duration::from_millis(200));
            progress.cancel.store(true, Ordering::Relaxed);
            job.join().unwrap()
        });
        assert!(started.elapsed() < Duration::from_secs(3), "stopping waited for the child");
        assert!(cache.files.is_empty(), "a file the scan never finished was remembered: {cache:?}");
    }
}
