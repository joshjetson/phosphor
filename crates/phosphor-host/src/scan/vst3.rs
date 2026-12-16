//! Reading a VST3 bundle's plugin list.
//!
//! Since SDK 3.7.5 a bundle describes itself in
//! `Contents/Resources/moduleinfo.json`: every class, its name, vendor and
//! category. Reading that runs none of the plugin's code, so it is done in
//! Phosphor itself, instantly — [`from_moduleinfo`]. Only a bundle without
//! one has to be loaded, in the scanning child.

use std::path::Path;

use serde::Deserialize;

use super::{Found, Reason};
use crate::Format;

/// The category every processor class carries; controllers and other
/// helper classes in the same file are not plugins a player picks.
pub const AUDIO_MODULE_CLASS: &str = "Audio Module Class";

#[derive(Deserialize)]
struct ModuleInfo {
    #[serde(rename = "Factory Info", default)]
    factory: FactoryInfo,
    #[serde(rename = "Classes", default)]
    classes: Vec<Class>,
}

#[derive(Deserialize, Default)]
struct FactoryInfo {
    #[serde(rename = "Vendor", default)]
    vendor: String,
}

#[derive(Deserialize)]
struct Class {
    #[serde(rename = "CID")]
    cid: String,
    #[serde(rename = "Category", default)]
    category: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Vendor", default)]
    vendor: String,
    #[serde(rename = "Version", default)]
    version: String,
    #[serde(rename = "Sub Categories", default)]
    sub_categories: Vec<String>,
}

/// The bundle's plugins from its `moduleinfo.json`, or `None` when it has
/// none or it cannot be read — the child scan's cue.
#[must_use]
pub fn from_moduleinfo(bundle: &Path) -> Option<Vec<Found>> {
    let text = std::fs::read_to_string(bundle.join("Contents/Resources/moduleinfo.json")).ok()?;
    let info: ModuleInfo = serde_json::from_str(&text).ok()?;
    Some(
        info.classes
            .into_iter()
            .filter(|c| c.category == AUDIO_MODULE_CLASS && !c.cid.is_empty())
            .map(|c| Found {
                format: Format::Vst3,
                id: c.cid.to_ascii_uppercase(),
                name: c.name,
                vendor: if c.vendor.is_empty() { info.factory.vendor.clone() } else { c.vendor },
                version: c.version,
                path: bundle.to_path_buf(),
                instrument: is_instrument(&c.sub_categories),
            })
            .collect(),
    )
}

/// Whether a class's sub-categories (`Instrument|Synth`, `Fx|Reverb`) name
/// an instrument.
#[must_use]
pub fn is_instrument<S: AsRef<str>>(sub_categories: &[S]) -> bool {
    sub_categories.iter().any(|s| s.as_ref().split('|').any(|part| part == "Instrument"))
}

/// The bundle's plugins, by loading its binary. The child's job.
pub(super) fn scan_binary(_bundle: &Path) -> Result<Vec<Found>, Reason> {
    Err("has no moduleinfo.json, and this version only reads VST3 plugins that have one".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moduleinfo_lists_the_processors_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("phosphor-moduleinfo-{}", std::process::id()));
        let bundle = dir.join("Synth.vst3");
        std::fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
        std::fs::write(
            bundle.join("Contents/Resources/moduleinfo.json"),
            r#"{
              "Name": "Synth", "Version": "1.0",
              "Factory Info": { "Vendor": "Makers" },
              "Classes": [
                { "CID": "abcdef0123456789ABCDEF0123456789", "Category": "Audio Module Class",
                  "Name": "Synth", "Version": "1.0.2", "Sub Categories": ["Instrument", "Synth"] },
                { "CID": "00000000000000000000000000000001", "Category": "Component Controller Class",
                  "Name": "Synth Controller" },
                { "CID": "00000000000000000000000000000002", "Category": "Audio Module Class",
                  "Name": "Synth Verb", "Vendor": "Other", "Sub Categories": ["Fx|Reverb"] }
              ]
            }"#,
        )
        .unwrap();
        let found = from_moduleinfo(&bundle).expect("read");
        assert_eq!(found.len(), 2, "the controller class is not a plugin");
        assert_eq!(found[0].id, "ABCDEF0123456789ABCDEF0123456789");
        assert_eq!((found[0].vendor.as_str(), found[0].instrument), ("Makers", true));
        assert_eq!((found[1].vendor.as_str(), found[1].instrument), ("Other", false));
        assert_eq!(from_moduleinfo(&dir.join("Nothing.vst3")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
