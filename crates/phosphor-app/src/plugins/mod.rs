//! Instruments and effects that are not built into Phosphor.
//!
//! Two kinds of stranger can sit in a track's instrument slot or in an
//! insert: a CLAP or VST3 plugin the player has installed, and a name a
//! newer build of Phosphor wrote into a session that this build has never
//! heard of. Both are the same problem to everything above the engine — a
//! thing with a name, a panel and some saved state that has to keep its
//! place in the song whether or not it can be made to sound — so both go
//! through the one registry here.
//!
//! # Why a registry, and why a process-wide one
//!
//! [`crate::state::InstrumentType`] and [`crate::state::FxType`] are `Copy`
//! enums, and a great deal leans on that: the menus, MIDI learn's targets,
//! undo's scopes and the session format all pass them by value and compare
//! them with `==`. A plugin's identity is strings — a format, an id, a path —
//! so it is interned here once and the enums carry a [`PluginId`], a number
//! that indexes this table. The table only ever grows, so an id never
//! dangles: a plugin removed from disk keeps its entry and shows as missing.
//!
//! It is one table for the process rather than one per front end because
//! its readers are pure functions with nowhere else to look — an
//! instrument's `label()`, a control's name — and because an export renders
//! on a thread of its own and has to resolve the same ids the screen does.
//! It is read far more than it is written (a write is a scan or a session
//! load), so it sits behind a read-write lock that nothing on the audio
//! thread ever touches.

pub mod base64;
pub mod build;
pub mod crash;
pub mod latency;
pub mod missing;
pub mod recent;
pub mod scan;
pub mod session;

/// Whether this run writes what it learns about plugins into Phosphor's
/// folder — the crash note, the recent list. Only the real launch turns it
/// on ([`arm`]), so no test ever writes into the player's own folder.
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on writing. Called once, by the real launch.
pub fn arm() {
    ARMED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn armed() -> bool {
    ARMED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Where a song is saved aside before a plugin is loaded into it, on a run
/// that writes ([`arm`]).
#[must_use]
pub fn autosave_dir() -> Option<PathBuf> {
    armed().then(crate::paths::app_dir).flatten().map(|dir| dir.join("autosave"))
}

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

/// A plugin, or an unknown instrument or effect, by its place in the registry.
///
/// Meaningful only within one run of the program: sessions and maps store
/// the [`Origin`] it stands for, never the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PluginId(u32);

/// The hosting itself — scanning, loading, the audio-thread adapters —
/// lives in its own crate, the one place with FFI into other people's code.
pub use phosphor_host as host;
pub use phosphor_host::Format;

/// Everything that identifies one installed plugin.
///
/// The format and the id are the identity: a CLAP's reverse-DNS id
/// (`com.u-he.diva`) or a VST3's class id in hex. The path is where it was
/// last found, and is only a hint — plugins move when they are updated —
/// so two refs with the same identity and different paths are one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRef {
    pub format: Format,
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub path: PathBuf,
    /// Whether it makes sound from notes (an instrument) or rewrites audio
    /// (an effect), as the plugin describes itself.
    pub instrument: bool,
}

/// What a [`PluginId`] stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// An installed CLAP or VST3 plugin.
    Plugin(PluginRef),
    /// An instrument or effect name this build does not have, read from a
    /// session a newer build wrote. Kept as written so saving the song again
    /// does not throw it away.
    Unknown(String),
}

impl Origin {
    /// Whether two origins are the same thing, ignoring where it was found
    /// and what it currently calls itself.
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Plugin(a), Self::Plugin(b)) => a.format == b.format && a.id == b.id,
            (Self::Unknown(a), Self::Unknown(b)) => a == b,
            _ => false,
        }
    }

    /// The name a player knows it by — its id, until something has said
    /// what it is called.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Plugin(plugin) if plugin.name.is_empty() => &plugin.id,
            Self::Plugin(plugin) => &plugin.name,
            Self::Unknown(key) => key,
        }
    }
}

/// One control of a plugin, as its panel needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// The plugin's own, stable id for it.
    pub id: u32,
    pub name: String,
    /// The plugin's own range, in its own units. The panel's 0–1 knob maps
    /// onto it linearly.
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// How many positions a stepped control has (an on/off switch has 2),
    /// or 0 for a continuous one.
    pub steps: u32,
}

impl Param {
    /// A value in the plugin's units as the panel's 0–1 knob position.
    #[must_use]
    pub fn normalise(&self, plain: f64) -> f32 {
        let span = self.max - self.min;
        if span <= 0.0 {
            return 0.0;
        }
        (((plain - self.min) / span).clamp(0.0, 1.0)) as f32
    }

    /// A 0–1 knob position in the plugin's own units.
    #[must_use]
    pub fn plain(&self, knob: f32) -> f64 {
        self.min + f64::from(knob.clamp(0.0, 1.0)) * (self.max - self.min)
    }

    /// A value in the plugin's units as the panel reads it: a stepped
    /// control as its whole number, a 0–1 control as a percentage (the way
    /// the built-ins' levels read, and short enough for the narrow strip),
    /// anything else to the precision its range deserves.
    #[must_use]
    pub fn text(&self, plain: f64) -> String {
        let span = (self.max - self.min).abs();
        if self.steps <= 1 && self.min >= 0.0 && self.max <= 1.0 {
            format!("{:.0}%", plain * 100.0)
        } else if self.steps > 1 || span >= 100.0 {
            format!("{plain:.0}")
        } else if span >= 10.0 {
            format!("{plain:.1}")
        } else {
            format!("{plain:.2}")
        }
    }
}

/// A plugin's whole panel, in the plugin's own order.
///
/// Learned from the first instance of the plugin that is built, and
/// replaced whenever an instance reports a different one. The names are
/// held separately as one shared slice so the panel can borrow them every
/// frame without copying a string.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub params: Vec<Param>,
    pub names: Arc<[String]>,
    /// Each control's place on the panel, by the plugin's own id for it.
    by_id: std::collections::HashMap<u32, usize>,
}

impl Layout {
    #[must_use]
    pub fn new(params: Vec<Param>) -> Self {
        let names = params.iter().map(|p| p.name.clone()).collect();
        let by_id = params.iter().enumerate().map(|(index, p)| (p.id, index)).collect();
        Self { params, names, by_id }
    }

    /// Where on the panel the control the plugin calls `id` is: one lookup,
    /// for a learned knob that names its control by the plugin's own id.
    #[must_use]
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.by_id.get(&id).copied()
    }

    /// Every control at the plugin's own default, as knob positions.
    #[must_use]
    pub fn defaults(&self) -> Vec<f32> {
        self.params.iter().map(|p| p.normalise(p.default)).collect()
    }
}

/// One row of the registry.
struct Entry {
    origin: Origin,
    layout: Option<Arc<Layout>>,
    /// Why the last attempt to build one failed — not installed, would not
    /// load, held back after a crash — or `None` when it played. Unknown
    /// names are always missing.
    missing: Option<String>,
    /// Whether the last scan found it on this computer.
    installed: bool,
}

static REGISTRY: RwLock<Vec<Entry>> = RwLock::new(Vec::new());

/// Held by a test that replaces what is installed ([`adopt_scan`]), so two
/// of them running at once cannot uninstall each other's plugins.
#[cfg(test)]
pub(crate) static SCAN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn read<R>(id: PluginId, f: impl FnOnce(&Entry) -> R) -> Option<R> {
    let table = REGISTRY.read().unwrap_or_else(PoisonError::into_inner);
    table.get(id.0 as usize).map(f)
}

fn write<R>(id: PluginId, f: impl FnOnce(&mut Entry) -> R) -> Option<R> {
    let mut table = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    table.get_mut(id.0 as usize).map(f)
}

/// The id for `origin`, adding it on first sight.
///
/// A plugin seen again under a new name, version or path — it was updated,
/// or moved — keeps its id and takes the newer description, field by field:
/// a mention that knows only the plugin's identity (a learned knob) does
/// not blank out what a scan or a session said about it.
#[must_use]
pub fn intern(origin: Origin) -> PluginId {
    let mut table = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = table.iter().position(|e| e.origin.same_as(&origin)) {
        if let (Origin::Plugin(old), Origin::Plugin(new)) = (&mut table[at].origin, origin) {
            let keep = |old: &mut String, new: String| {
                if !new.is_empty() {
                    *old = new;
                }
            };
            keep(&mut old.name, new.name);
            keep(&mut old.vendor, new.vendor);
            keep(&mut old.version, new.version);
            // A reference with a file behind it — a scan's, a session's — is
            // the one that knows what the plugin is; one made from a learned
            // knob's name only guesses.
            if !new.path.as_os_str().is_empty() {
                old.path = new.path;
                old.instrument = new.instrument;
            }
        }
        return PluginId(at as u32);
    }
    let missing = matches!(origin, Origin::Unknown(_)).then(|| UNKNOWN.to_string());
    table.push(Entry { origin, layout: None, missing, installed: false });
    PluginId((table.len() - 1) as u32)
}

/// Take what a scan found as what is installed: everything in `found` is
/// installed and playable, and nothing else is.
pub fn adopt_scan<'a>(found: impl IntoIterator<Item = &'a host::scan::Found>) {
    let ids: Vec<PluginId> = found
        .into_iter()
        .map(|f| {
            intern(Origin::Plugin(PluginRef {
                format: f.format,
                id: f.id.clone(),
                name: f.name.clone(),
                vendor: f.vendor.clone(),
                version: f.version.clone(),
                path: f.path.clone(),
                instrument: f.instrument,
            }))
        })
        .collect();
    let mut table = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    for entry in table.iter_mut() {
        entry.installed = false;
    }
    for id in ids {
        let entry = &mut table[id.0 as usize];
        entry.installed = true;
        entry.missing = None;
    }
}

/// The installed instruments (or effects), for a menu: one row per plugin,
/// sorted by name. A plugin installed as both CLAP and VST3 is listed once,
/// as the CLAP — the format that loads faster and says more about itself.
/// The session keeps the exact format chosen, so the other is never swapped
/// in behind the player's back.
#[must_use]
pub fn installed(instrument: bool) -> Vec<PluginId> {
    let table = REGISTRY.read().unwrap_or_else(PoisonError::into_inner);
    let rows: Vec<(usize, &PluginRef)> = table
        .iter()
        .enumerate()
        .filter(|(_, e)| e.installed)
        .filter_map(|(at, e)| match &e.origin {
            Origin::Plugin(p) if p.instrument == instrument => Some((at, p)),
            _ => None,
        })
        .collect();
    let same = |a: &PluginRef, b: &PluginRef| a.name.eq_ignore_ascii_case(&b.name) && a.vendor.eq_ignore_ascii_case(&b.vendor);
    let mut kept: Vec<(usize, &PluginRef)> = rows
        .iter()
        .copied()
        .filter(|(_, p)| p.format == Format::Clap || !rows.iter().any(|(_, o)| o.format == Format::Clap && same(o, p)))
        .collect();
    kept.sort_by_key(|(_, p)| p.name.to_lowercase());
    kept.into_iter().map(|(at, _)| PluginId(at as u32)).collect()
}

/// What `id` stands for.
#[must_use]
pub fn origin(id: PluginId) -> Option<Origin> {
    read(id, |e| e.origin.clone())
}

/// The installed plugin behind `id`, when it is one.
#[must_use]
pub fn plugin_ref(id: PluginId) -> Option<PluginRef> {
    read(id, |e| match &e.origin {
        Origin::Plugin(plugin) => Some(plugin.clone()),
        Origin::Unknown(_) => None,
    })
    .flatten()
}

/// The name a player knows it by.
#[must_use]
pub fn name(id: PluginId) -> String {
    read(id, |e| e.origin.name().to_string()).unwrap_or_default()
}

/// The line a menu shows under the name: who made it and in which format,
/// or why there is nothing to play.
#[must_use]
pub fn description(id: PluginId) -> String {
    read(id, |e| match &e.origin {
        Origin::Plugin(p) if p.vendor.is_empty() => format!("{} plugin", p.format.label()),
        Origin::Plugin(p) => format!("{} \u{00b7} {}", p.vendor, p.format.label()),
        Origin::Unknown(_) => "not in this version of Phosphor".to_string(),
    })
    .unwrap_or_default()
}

/// Its panel, once one instance has been built.
#[must_use]
pub fn layout(id: PluginId) -> Option<Arc<Layout>> {
    read(id, |e| e.layout.clone()).flatten()
}

/// How many positions control `param` of plugin `id` has, or 0 when it is
/// continuous or not known.
#[must_use]
pub fn steps(id: PluginId, param: usize) -> u32 {
    layout(id).and_then(|l| l.params.get(param).map(|p| p.steps)).unwrap_or(0)
}

/// The knob position one position up or down from `value` on a stepped
/// control, or `value` itself on a continuous one or at the end.
#[must_use]
pub fn step(id: PluginId, param: usize, value: f32, up: bool) -> f32 {
    let positions = steps(id, param);
    if positions < 2 {
        return value;
    }
    let last = (positions - 1) as f32;
    let at = (value.clamp(0.0, 1.0) * last).round();
    let next = if up { at + 1.0 } else { at - 1.0 };
    next.clamp(0.0, last) / last
}

/// Record the panel an instance reported.
pub fn set_layout(id: PluginId, layout: Layout) {
    write(id, |e| {
        if e.layout.as_deref() != Some(&layout) {
            e.layout = Some(Arc::new(layout));
        }
    });
}

/// Whether the last scan found it on this computer.
#[must_use]
pub fn is_installed(id: PluginId) -> bool {
    read(id, |e| e.installed).unwrap_or(false)
}

/// Why an unknown name cannot be played.
const UNKNOWN: &str = "needs a newer Phosphor";

/// Whether the last attempt to build one failed, or it can never be built.
#[must_use]
pub fn is_missing(id: PluginId) -> bool {
    read(id, |e| e.missing.is_some()).unwrap_or(true)
}

/// Why it cannot be played, in a few words — `None` when it plays.
#[must_use]
pub fn why_missing(id: PluginId) -> Option<String> {
    read(id, |e| e.missing.clone()).flatten()
}

/// Record how the last build went: `None` when it loaded, the reason when
/// it did not. An unknown name stays missing whatever is said.
pub fn set_missing(id: PluginId, reason: Option<String>) {
    write(id, |e| {
        if !matches!(e.origin, Origin::Unknown(_)) {
            e.missing = reason;
        }
    });
}

/// The saved state of one plugin instance: what it hands back when asked to
/// save itself, kept as the plugin's own bytes.
///
/// Shared rather than owned because a track is cloned whole for every undo
/// step and a plugin's state can be megabytes. Two slots are equal when
/// their bytes are: the live plugin a slot is heard through is not part of
/// what it *is*.
#[derive(Debug, Clone, Default)]
pub struct PluginSlot {
    /// The plugin's state (a CLAP's `state`, a VST3 component's).
    pub state: Arc<[u8]>,
    /// A VST3 edit controller's own state. Empty for CLAP.
    pub controller: Arc<[u8]>,
    /// The live plugin this slot is heard through, on the thread that built
    /// it — so its state can be read back before a save. Never saved.
    pub live: Option<u64>,
}

impl PartialEq for PluginSlot {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state && self.controller == other.controller
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: &str, path: &str) -> Origin {
        Origin::Plugin(PluginRef {
            format: Format::Clap,
            id: id.to_string(),
            name: format!("{id} name"),
            vendor: String::new(),
            version: String::new(),
            path: PathBuf::from(path),
            instrument: true,
        })
    }

    #[test]
    fn the_same_plugin_found_somewhere_else_keeps_its_id() {
        let first = intern(plugin("test.registry.moved", "/a/x.clap"));
        let again = intern(plugin("test.registry.moved", "/b/x.clap"));
        assert_eq!(first, again);
        let now = plugin_ref(first).expect("a plugin");
        assert_eq!(now.path, PathBuf::from("/b/x.clap"), "the newer path wins");
    }

    #[test]
    fn an_unknown_name_is_missing_whatever_is_said_about_it() {
        let id = intern(Origin::Unknown("test-kazoo".into()));
        assert!(is_missing(id));
        set_missing(id, None);
        assert!(is_missing(id), "an unknown name can never be built");
        assert_eq!(why_missing(id).as_deref(), Some(UNKNOWN));
        assert_eq!(name(id), "test-kazoo");
    }

    #[test]
    fn a_knob_maps_onto_the_plugins_own_range() {
        let p = Param { id: 1, name: "cut".into(), min: 20.0, max: 220.0, default: 120.0, steps: 0 };
        assert!((p.normalise(120.0) - 0.5).abs() < 1e-6);
        assert!((p.plain(0.25) - 70.0).abs() < 1e-9);
        assert_eq!(p.normalise(1e9), 1.0, "clamped");
    }
}
