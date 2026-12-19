//! The plugins picked most recently, kept in `config.json` so they lead the
//! plugin lists from one run to the next. A preference of the machine's,
//! not of any song.

use std::path::PathBuf;

use serde_json::Value;

use super::{intern, origin, Format, Origin, PluginId, PluginRef};

const KEY: &str = "recent_plugins";

/// The recent plugins, newest first. Each is kept as its format and id; a
/// plugin no longer installed is simply not listed.
#[must_use]
pub fn load() -> Vec<PluginId> {
    let Some(Value::Array(items)) = super::armed().then(|| crate::config::read(KEY)).flatten() else {
        return Vec::new();
    };
    items.iter().filter_map(Value::as_str).filter_map(from_key).collect()
}

/// Keep `ids` as the recent plugins.
pub fn save(ids: &[PluginId]) {
    if !super::armed() {
        return;
    }
    let items = ids.iter().filter_map(|&id| key_of(id)).map(Value::from).collect();
    crate::config::write(KEY, Value::Array(items));
}

/// How a plugin is named in a preference: its format and its id,
/// `clap:com.vendor.synth`. `None` for a name this build does not know.
#[must_use]
pub fn key_of(id: PluginId) -> Option<String> {
    match origin(id)? {
        Origin::Plugin(p) => Some(format!("{}:{}", p.format.key(), p.id)),
        Origin::Unknown(_) => None,
    }
}

/// The plugin a preference names — [`key_of`] read back. It is found
/// whether or not it is installed today; the caller asks that.
#[must_use]
pub fn from_key(item: &str) -> Option<PluginId> {
    let (format, id) = item.split_once(':')?;
    Some(intern(Origin::Plugin(PluginRef {
        format: Format::from_key(format)?,
        id: id.to_string(),
        name: String::new(),
        vendor: String::new(),
        version: String::new(),
        path: PathBuf::new(),
        instrument: true,
    })))
}
