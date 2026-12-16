//! Reading a CLAP file's plugin list: load the entry, ask its factory.
//!
//! The descriptors carry everything the menus need — id, name, vendor,
//! version, and the feature tags that say instrument or effect — so no
//! plugin is instantiated just to be listed.

use std::path::Path;

use clack_host::entry::{PluginEntry, PluginEntryError};

use super::{Found, Reason};
use crate::Format;

pub(super) fn scan(path: &Path) -> Result<Vec<Found>, Reason> {
    // SAFETY: loading a plugin runs its code; this is only ever called in
    // the scanning child, where a misbehaving plugin can take down nothing
    // but itself.
    let entry = unsafe { PluginEntry::load(path) }.map_err(|e| reason(&e))?;
    let factory = entry.get_plugin_factory().ok_or_else(|| "has no plugins in it".to_string())?;
    let text = |s: Option<&std::ffi::CStr>| s.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let found = factory
        .plugin_descriptors()
        .filter_map(|d| {
            let id = text(d.id());
            if id.is_empty() {
                return None;
            }
            let name = text(d.name());
            Some(Found {
                format: Format::Clap,
                name: if name.is_empty() { id.clone() } else { name },
                id,
                vendor: text(d.vendor()),
                version: text(d.version()),
                path: path.to_path_buf(),
                instrument: d.features().any(|f| f.to_bytes() == b"instrument"),
            })
        })
        .collect();
    Ok(found)
}

fn reason(error: &PluginEntryError) -> Reason {
    match error {
        PluginEntryError::IncompatibleClapVersion { .. } => "needs a newer plugin host".into(),
        PluginEntryError::EntryInitFailed => "would not start (its entry point failed)".into(),
        PluginEntryError::NullEntryPointer | PluginEntryError::LibraryLoadingError(_) => {
            tracing::debug!("scan: {error}");
            "is not a valid CLAP file".into()
        }
        other => format!("would not load ({other})"),
    }
}
