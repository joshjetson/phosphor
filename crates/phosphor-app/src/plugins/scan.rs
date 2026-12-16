//! The plugin scan as the application runs it: off the screen's thread,
//! against the cache in Phosphor's own folder, its findings handed to the
//! registry so the menus can list them.
//!
//! A launch reads the cache first — instant, nothing loaded — so the menus
//! are full before the first frame; then a background scan walks the
//! plugin folders and only loads what is new or changed since.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

use super::host::scan::cache::Cache;
use super::host::scan::runner::{self, Options, Progress, SelfScanner};
use super::host::scan::Reason;

/// Where the scan's findings are kept between runs.
#[must_use]
pub fn cache_path() -> Option<PathBuf> {
    crate::paths::app_dir().map(|dir| dir.join("plugins.json"))
}

/// What the last scan left: how many plugins, and what was skipped and why.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Plugins found, of both kinds.
    pub found: usize,
    pub skipped: Vec<(PathBuf, Reason)>,
    /// The scan was stopped before it was done.
    pub stopped: bool,
}

impl Report {
    fn of(cache: &Cache, stopped: bool) -> Self {
        Self {
            found: cache.plugins().count(),
            skipped: cache.skipped().map(|f| (f.path.clone(), f.skipped.clone().unwrap_or_default())).collect(),
            stopped,
        }
    }

    /// `10 instruments · 46 effects · 3 skipped`: what the two plugin lists
    /// now hold, in the words the lists themselves count in.
    #[must_use]
    pub fn summary(&self) -> String {
        let instruments = super::installed(true).len();
        format!("{} \u{00b7} {}", noun(instruments, "instrument"), self.counted(super::installed(false).len(), "effect"))
    }

    /// `found` of a kind called `word`, and what the scan skipped: the
    /// line under a list that shows only one kind of plugin.
    #[must_use]
    pub fn counted(&self, found: usize, word: &str) -> String {
        let mut line = noun(found, word);
        if !self.skipped.is_empty() {
            line.push_str(&format!(" \u{00b7} {} skipped", self.skipped.len()));
        }
        line
    }
}

/// `1 effect`, `2 effects`.
fn noun(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// Fill the registry from the cache, without scanning. What a launch does
/// before anything else, so the menus are ready at once.
#[must_use]
pub fn load_cached() -> Report {
    let cache = cache_path().map(|path| Cache::load(&path)).unwrap_or_default();
    super::adopt_scan(cache.plugins());
    Report::of(&cache, false)
}

/// A scan running on a thread of its own.
pub struct Scanning {
    progress: Arc<Progress>,
    job: JoinHandle<Cache>,
}

impl Scanning {
    /// Start one. `retry_skipped` tries the skip list again rather than
    /// trusting it — what the player asks for when they rescan.
    #[must_use]
    pub fn start(retry_skipped: bool) -> Self {
        let progress = Arc::new(Progress::default());
        let watched = Arc::clone(&progress);
        let job = std::thread::spawn(move || {
            let path = cache_path();
            let known = path.as_deref().map(Cache::load).unwrap_or_default();
            let candidates = super::host::discover::find_all(&super::host::discover::process_env);
            let options = Options { retry_skipped, ..Options::default() };
            let cache = runner::run(&candidates, &known, &SelfScanner, &options, &watched);
            if let Some(path) = path {
                if let Err(e) = cache.save(&path) {
                    tracing::warn!("plugin scan: could not write {}: {e}", path.display());
                }
            }
            cache
        });
        Self { progress, job }
    }

    /// Stop at once. What was answered is kept; what was not is scanned
    /// next time.
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.job.is_finished()
    }

    /// `scanning plugins 42/180 · Diva · esc stops`.
    #[must_use]
    pub fn line(&self) -> String {
        let done = self.progress.done.load(Ordering::Relaxed);
        let total = self.progress.total.load(Ordering::Relaxed);
        if total == 0 {
            return "looking for plugins\u{2026}".to_string();
        }
        let current = self.progress.current();
        let current = if current.is_empty() { String::new() } else { format!(" \u{00b7} {current}") };
        format!("scanning plugins {done}/{total}{current} \u{00b7} esc stops")
    }

    /// Wait for it, put what it found in the registry, and say what it was.
    #[must_use]
    pub fn finish(self) -> Report {
        let stopped = self.progress.cancel.load(Ordering::Relaxed);
        let cache = self.job.join().unwrap_or_default();
        super::adopt_scan(cache.plugins());
        Report::of(&cache, stopped)
    }
}
