//! The one guard there is against a plugin that crashes Phosphor.
//!
//! A plugin runs inside Phosphor's own process, so a plugin that crashes
//! takes Phosphor with it, and nothing on this side of the crash can catch
//! it. What can be done is to notice afterwards. Just before a plugin is
//! loaded, a note is left in Phosphor's folder — `loading.json`, naming it —
//! and taken away once it has loaded. A note still there at the next launch
//! means the last run died loading that plugin, and the player is asked
//! before it is loaded again. A plugin that crashes Phosphor twice goes on
//! the skip list, where a rescan can bring it back.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Serialize};

use super::{Origin, PluginId, PluginRef};

/// The note left while a plugin loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loading {
    pub format: super::Format,
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

fn marker() -> Option<PathBuf> {
    super::armed().then(crate::paths::app_dir).flatten().map(|dir| dir.join("loading.json"))
}

fn crash_counts() -> Option<PathBuf> {
    crate::paths::app_dir().map(|dir| dir.join("plugin_crashes.json"))
}

/// Leave the note: `plugin` is about to load. Written through to the disk
/// before returning, because the next thing that happens may be the end of
/// the process.
pub fn begin(plugin: &PluginRef) {
    let Some(path) = marker() else { return };
    let note = Loading { format: plugin.format, id: plugin.id.clone(), name: plugin.name.clone(), path: plugin.path.clone() };
    let Ok(json) = serde_json::to_vec(&note) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::File::create(&path) {
        let _ = file.write_all(&json);
        let _ = file.sync_all();
    }
}

/// Take the note away: it loaded.
pub fn end() {
    if let Some(path) = marker() {
        let _ = std::fs::remove_file(path);
    }
}

/// The plugin the last run died loading, if it did — read, counted, and the
/// note taken away. The second time the same plugin is found here it is put
/// on the skip list, and the answer says so.
#[must_use]
pub fn last_run() -> Option<(Loading, u32)> {
    let path = marker()?;
    let note: Loading = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    let _ = std::fs::remove_file(&path);
    let counts_path = crash_counts()?;
    let mut counts: HashMap<String, u32> = std::fs::read(&counts_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let key = format!("{}:{}", note.format.key(), note.id);
    let count = counts.entry(key).or_insert(0);
    *count += 1;
    let times = *count;
    if let Ok(json) = serde_json::to_vec_pretty(&counts) {
        let _ = std::fs::write(&counts_path, json);
    }
    if times >= 2 {
        skip(&note);
    }
    Some((note, times))
}

/// Put the file `note` names on the scan's skip list, so it is not offered
/// again until the player rescans.
fn skip(note: &Loading) {
    let Some(cache_path) = super::scan::cache_path() else { return };
    let mut cache = super::host::scan::cache::Cache::load(&cache_path);
    for file in cache.files.iter_mut().filter(|f| f.path == note.path) {
        file.plugins.clear();
        file.skipped = Some("crashed Phosphor twice while loading".into());
    }
    let _ = cache.save(&cache_path);
}

/// Plugins the player chose not to load this run, after a crash.
static HELD_BACK: RwLock<Vec<PluginId>> = RwLock::new(Vec::new());

fn id_of(note: &Loading) -> PluginId {
    super::intern(Origin::Plugin(PluginRef {
        format: note.format,
        id: note.id.clone(),
        name: note.name.clone(),
        vendor: String::new(),
        version: String::new(),
        path: note.path.clone(),
        instrument: true,
    }))
}

/// Keep `note`'s plugin from loading for the rest of this run: it stands in
/// silent and red, its saved state kept. What happens unless the player
/// says otherwise.
pub fn hold_back(note: &Loading) {
    HELD_BACK.write().unwrap_or_else(PoisonError::into_inner).push(id_of(note));
}

/// The player said to load it anyway.
pub fn release(note: &Loading) {
    let id = id_of(note);
    HELD_BACK.write().unwrap_or_else(PoisonError::into_inner).retain(|&held| held != id);
}

/// Whether `id` was held back after a crash.
#[must_use]
pub fn is_held_back(id: PluginId) -> bool {
    HELD_BACK.read().unwrap_or_else(PoisonError::into_inner).contains(&id)
}
