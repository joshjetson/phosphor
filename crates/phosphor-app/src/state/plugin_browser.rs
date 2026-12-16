//! The installed plugins, as a list to pick from.
//!
//! Reached from the bottom row of the add-instrument menu (instrument
//! plugins) and of the insert-effect menu (effect plugins), and drawn in
//! the same box — a step down, `add › plugins`, the way a DAW's browser
//! opens a folder in place rather than in a second window.
//!
//! The house list rules: `j`/`k` walk the list until a letter has been
//! typed; from the first letter on, letters narrow it (name or vendor, any
//! case) and the arrows walk. Plugins used recently come first. Below the
//! plugins, while nothing is typed: the scan's own row — how many were
//! found, how many skipped, Enter to scan again — and each skipped file
//! with the reason it was skipped.

use super::NavState;
use crate::plugins::{self, scan::Report, PluginId};

/// How many plugins are remembered as recently used.
pub const RECENT: usize = 8;

/// One row of the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Plugin(PluginId),
    /// Scan the plugin folders again, retrying the skip list.
    Rescan,
    /// A file on the skip list, by its place in the report.
    Skipped(usize),
}

/// The list's own state: which kind it lists, what has been typed, where
/// the cursor is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginBrowser {
    /// Instruments, or effects.
    pub instrument: bool,
    pub filter: String,
    pub cursor: usize,
}

/// What the screen knows about the scan: its last report, and its progress
/// line while one is running.
#[derive(Debug, Clone, Default)]
pub struct PluginScanView {
    pub report: Report,
    pub running: Option<String>,
}

/// The insert menu's way into the effect plugins: its last row.
impl super::FxMenu {
    /// Open from the top, with the plugin list put away.
    pub fn open_at_top(&mut self) {
        self.open = true;
        self.cursor = 0;
        self.plugins = None;
    }

    /// Whether the cursor is on the last row, the way into the plugins.
    #[must_use]
    pub fn on_plugins_row(&self) -> bool {
        self.cursor + 1 == self.item_count()
    }
}

/// The add-track menu's way into the instrument plugins: its last row.
impl super::InstrumentModal {
    /// Whether the cursor is on the `plugins` row.
    #[must_use]
    pub fn on_plugins_row(&self) -> bool {
        self.target == super::InstrumentPick::NewTrack && self.cursor + 1 == self.row_count()
    }
}

impl PluginScanView {
    /// What there is to say about it in a line: the progress while a scan
    /// runs, what the last one found otherwise.
    #[must_use]
    pub fn line(&self) -> String {
        self.running.clone().unwrap_or_else(|| self.report.summary())
    }
}

impl PluginBrowser {
    #[must_use]
    pub fn new(instrument: bool) -> Self {
        Self { instrument, filter: String::new(), cursor: 0 }
    }

    /// Every row, top to bottom.
    #[must_use]
    pub fn rows(&self, scan: &PluginScanView, recent: &[PluginId]) -> Vec<Row> {
        let wanted = self.filter.to_lowercase();
        let matches = |id: &PluginId| {
            wanted.is_empty()
                || plugins::plugin_ref(*id).is_some_and(|p| {
                    p.name.to_lowercase().contains(&wanted) || p.vendor.to_lowercase().contains(&wanted)
                })
        };
        let installed: Vec<PluginId> = plugins::installed(self.instrument).into_iter().filter(matches).collect();
        let mut rows: Vec<Row> =
            recent.iter().filter(|id| installed.contains(id)).copied().map(Row::Plugin).collect();
        rows.extend(installed.iter().filter(|id| !recent.contains(id)).copied().map(Row::Plugin));
        if wanted.is_empty() {
            rows.push(Row::Rescan);
            rows.extend((0..scan.report.skipped.len()).map(Row::Skipped));
        }
        rows
    }

    /// How many of the rows are recently used plugins, so the screen can
    /// draw a rule under them.
    #[must_use]
    pub fn recent_count(&self, recent: &[PluginId]) -> usize {
        let installed = plugins::installed(self.instrument);
        recent.iter().filter(|id| installed.contains(id)).count()
    }

    /// The rescan row's words: how many of this list's kind the scan found
    /// — instruments in the instrument list, effects in the effect list —
    /// and what it skipped.
    #[must_use]
    pub fn rescan_summary(&self, report: &plugins::scan::Report) -> String {
        let word = if self.instrument { "instrument" } else { "effect" };
        report.counted(plugins::installed(self.instrument).len(), word)
    }

    /// Whether `j` and `k` walk the list rather than narrowing it.
    #[must_use]
    pub fn list_owns_letters(&self) -> bool {
        self.filter.is_empty()
    }

    /// A letter typed: the list narrows, and the cursor goes back to the
    /// top of what is left.
    pub fn type_letter(&mut self, ch: char) {
        if !ch.is_control() {
            self.filter.push(ch);
            self.cursor = 0;
        }
    }

    /// Backspace: one letter back. `false` when there was nothing typed.
    pub fn backspace(&mut self) -> bool {
        let had = self.filter.pop().is_some();
        if had {
            self.cursor = 0;
        }
        had
    }

    /// Walk `delta` rows, staying inside a list of `len`.
    pub fn move_cursor(&mut self, delta: isize, len: usize) {
        let last = len.saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, last.max(0)) as usize;
    }
}

impl NavState {
    /// The rows of the plugin list open in the add-instrument menu or the
    /// insert menu, if one is.
    #[must_use]
    pub fn plugin_browser(&self) -> Option<&PluginBrowser> {
        let instruments = self.instrument_modal.plugins.as_ref().filter(|_| self.instrument_modal.open);
        instruments.or(self.fx_menu.plugins.as_ref().filter(|_| self.fx_menu.open))
    }

    pub fn plugin_browser_mut(&mut self) -> Option<&mut PluginBrowser> {
        if self.instrument_modal.open && self.instrument_modal.plugins.is_some() {
            return self.instrument_modal.plugins.as_mut();
        }
        self.fx_menu.plugins.as_mut().filter(|_| self.fx_menu.open)
    }

    /// The row under the open plugin list's cursor.
    #[must_use]
    pub fn plugin_row(&self) -> Option<Row> {
        let browser = self.plugin_browser()?;
        browser.rows(&self.plugin_scan, &self.recent_plugins).get(browser.cursor).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::host::scan::Found;
    use crate::plugins::host::Format;

    fn found(id: &str, name: &str, vendor: &str, format: Format, instrument: bool) -> Found {
        Found {
            format,
            id: id.into(),
            name: name.into(),
            vendor: vendor.into(),
            version: String::new(),
            path: format!("/p/{id}").into(),
            instrument,
        }
    }

    /// The registry is one table for the process, so each test here owns
    /// names nobody else uses and looks only at those.
    fn mine(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .filter_map(|r| match r {
                Row::Plugin(id) => Some(plugins::name(*id)).filter(|n| n.starts_with("Brw")),
                Row::Rescan => Some("rescan".into()),
                Row::Skipped(i) => Some(format!("skipped {i}")),
            })
            .collect()
    }

    #[test]
    fn the_list_is_by_name_recent_first_one_row_per_plugin_and_narrows_as_typed() {
        let scanned = [
            found("brw.zeta", "BrwZeta", "Acme", Format::Clap, true),
            found("brw.alpha", "BrwAlpha", "Acme", Format::Clap, true),
            found("BRWALPHAVST3", "BrwAlpha", "Acme", Format::Vst3, true),
            found("brw.verb", "BrwVerb", "Acme", Format::Clap, false),
            found("brw.mid", "BrwMid", "Other", Format::Vst3, true),
        ];
        let _scan = plugins::SCAN_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        plugins::adopt_scan(&scanned);
        let scan = PluginScanView {
            report: Report { found: 5, skipped: vec![("/p/bad.clap".into(), "crashed while scanning".into())], stopped: false },
            running: None,
        };
        let zeta = plugins::installed(true).into_iter().find(|id| plugins::name(*id) == "BrwZeta").unwrap();
        let mut browser = PluginBrowser::new(true);
        assert_eq!(
            mine(&browser.rows(&scan, &[zeta])),
            ["BrwZeta", "BrwAlpha", "BrwMid", "rescan", "skipped 0"],
            "recent first, then by name; the VST3 twin of a CLAP is one row; effects are not instruments"
        );
        // The rescan row counts the list's own kind, not every plugin found.
        let instruments = plugins::installed(true).len();
        assert_eq!(browser.rescan_summary(&scan.report), format!("{instruments} instruments \u{00b7} 1 skipped"));
        let effects = PluginBrowser::new(false);
        let count = plugins::installed(false).len();
        let word = if count == 1 { "effect" } else { "effects" };
        assert_eq!(effects.rescan_summary(&scan.report), format!("{count} {word} \u{00b7} 1 skipped"));
        browser.type_letter('o');
        browser.type_letter('t');
        assert_eq!(mine(&browser.rows(&scan, &[])), ["BrwMid"], "narrowed by vendor too, and no scan rows");
        assert!(!browser.list_owns_letters());
        assert!(browser.backspace() && browser.backspace());
        assert!(!browser.backspace());
        assert!(browser.list_owns_letters());
    }
}
