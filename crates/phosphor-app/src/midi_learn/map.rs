//! The table of learned controls, and the file it lives in.
//!
//! # The rules
//!
//! * A control does one thing — except a knob learned onto instrument
//!   controls, which does one thing *per instrument*: cutoff on the
//!   Prophet-6, brightness on the Rhodes. Learning it onto anything else
//!   replaces all of that, and learning a strip control or a switch onto a
//!   knob that had instrument controls replaces those.
//! * A thing is done by one control: learning play onto a second pad takes
//!   it off the first.
//! * A knob with instrument controls moves the selected track's instrument
//!   even when that instrument is not one it was taught: it moves the
//!   control in the same place on the panel as the one it was taught last.
//!   Teach it on that instrument too, and that instrument gets its own.
//! * Pads and keys are buttons, so they can only be learned onto switches.
//!
//! # The file
//!
//! `<app dir>/midi-map.json`, written whole and atomically (a temporary file
//! renamed over the old one) like the preset banks. A file that does not
//! parse is reported and set aside rather than trusted or overwritten: the
//! next save moves it to `midi-map.json.bad` first, so hand edits are never
//! lost to a typo.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::source::{Kind, Source, Style, Watch};
use super::target::Target;
use crate::plugins::PluginId;
use crate::state::InstrumentType;
use crate::surface::fader::Pickup;

/// The file format's version. Read files say which they are, so a later
/// change can be told apart from this one.
pub const FORMAT_VERSION: u32 = 1;

/// One learned control.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub source: Source,
    pub target: Target,
    /// How a control change's value reads. Kept, so an encoder is only
    /// discovered once.
    pub style: Style,
    /// What a fresh binding has said so far — see [`Watch`].
    pub watch: Watch,
    /// An absolute knob's grip on what it moves, so it does not jump.
    pub pickup: Pickup,
    /// What the knob last held — the track and the control — and the rung
    /// it left it on. Anything else moving that control, or the knob moving
    /// on to another track, makes it catch the value again.
    pub held: Option<(usize, Target, i32)>,
}

impl Binding {
    fn new(source: Source, target: Target) -> Self {
        Self { source, target, style: Style::default(), watch: Watch::default(), pickup: Pickup::default(), held: None }
    }
}

/// Whether a control of `kind` can be learned onto `target`: a pad or key
/// only presses, so it can only be a switch.
#[must_use]
pub fn accepts(kind: Kind, target: Target) -> bool {
    kind == Kind::Cc || target.is_button()
}

/// Everything learned on this machine.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MidiMap {
    bindings: Vec<Binding>,
}

/// A map read from its file, and how many of its entries this version did
/// not understand.
#[derive(Debug, Default)]
pub struct Loaded {
    pub map: MidiMap,
    pub skipped: usize,
}

#[derive(Serialize, Deserialize)]
struct MapFile {
    version: u32,
    mappings: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    source: Source,
    target: String,
    #[serde(default)]
    style: Style,
}

impl MidiMap {
    #[must_use]
    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    pub fn binding_mut(&mut self, index: usize) -> Option<&mut Binding> {
        self.bindings.get_mut(index)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Every control the map listens to — what the MIDI callback is told to
    /// keep away from the instrument.
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.bindings.iter().map(|b| &b.source)
    }

    /// The control that does `target`, if one does.
    #[must_use]
    pub fn source_for(&self, target: Target) -> Option<&Source> {
        self.bindings.iter().find(|b| b.target == target).map(|b| &b.source)
    }

    /// Bind `source` to `target` under the rules in the module notes. The
    /// caller has checked [`accepts`].
    pub fn learn(&mut self, source: Source, target: Target) {
        let ours = target.panel_owner();
        self.bindings.retain(|b| {
            if b.target == target {
                return false;
            }
            if b.source != source {
                return true;
            }
            // The same control: it keeps its other instruments' and plugins'
            // controls only when it is being taught another one's.
            match (b.target.panel_owner(), ours) {
                (Some(theirs), Some(ours)) => theirs != ours,
                _ => false,
            }
        });
        self.bindings.push(Binding::new(source, target));
    }

    /// Unbind whatever does `target`. Says whether anything did.
    pub fn forget(&mut self, target: Target) -> bool {
        let before = self.bindings.len();
        self.bindings.retain(|b| b.target != target);
        self.bindings.len() != before
    }

    /// What `source` does on a track whose panel is `instrument`'s with
    /// `panel_len` controls (or no panel at all): the binding that decides
    /// it, by index, and the target it resolves to.
    #[must_use]
    pub fn find(
        &self,
        source: &Source,
        instrument: Option<InstrumentType>,
        panel_len: usize,
    ) -> Option<(usize, Target)> {
        let mut fallback = None;
        for (index, binding) in self.bindings.iter().enumerate().filter(|(_, b)| b.source == *source) {
            match binding.target {
                // A plugin's control is found by `find_plugin`, on a track
                // that has the plugin, and nowhere else.
                Target::Plugin { .. } => {}
                Target::Instrument { instrument: taught, param } => {
                    if Some(taught) == instrument {
                        return Some((index, binding.target));
                    }
                    // The last one taught wins: bindings are kept in the
                    // order they were learned.
                    fallback = Some((index, param));
                }
                other => return Some((index, other)),
            }
        }
        let (index, param) = fallback?;
        let instrument = instrument?;
        (param < panel_len).then_some((index, Target::Instrument { instrument, param }))
    }

    /// What `source` does on a track that has the plugins `here` — its
    /// instrument and its inserts — when it was taught a control of one of
    /// them: the binding, by index, and its target. Asked before
    /// [`MidiMap::find`]: a knob taught a plugin's control moves that, where
    /// the plugin is.
    #[must_use]
    pub fn find_plugin(&self, source: &Source, here: &[PluginId]) -> Option<(usize, Target)> {
        self.bindings.iter().enumerate().find_map(|(index, binding)| match binding.target {
            Target::Plugin { plugin, .. } if binding.source == *source && here.contains(&plugin) => {
                Some((index, binding.target))
            }
            _ => None,
        })
    }

    /// Whether `source` is learned at all, onto anything.
    #[must_use]
    pub fn knows(&self, source: &Source) -> bool {
        self.bindings.iter().any(|b| b.source == *source)
    }

    // ── The file ──

    /// Read the map. A file that is not there is an empty map; one that
    /// cannot be read or parsed is an error, in words.
    pub fn load(path: &Path) -> Result<Loaded, String> {
        if !path.exists() {
            return Ok(Loaded::default());
        }
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let file: MapFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut loaded = Loaded::default();
        for entry in file.mappings {
            let source = entry.source;
            let usable = source.channel < 16 && source.number < 128 && !source.port.is_empty();
            match Target::from_key(&entry.target).filter(|t| usable && accepts(source.kind, *t)) {
                Some(target) => {
                    let mut binding = Binding::new(source, target);
                    binding.style = entry.style;
                    loaded.map.bindings.push(binding);
                }
                None => loaded.skipped += 1,
            }
        }
        Ok(loaded)
    }

    /// Write the map, atomically.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let file = MapFile {
            version: FORMAT_VERSION,
            mappings: self
                .bindings
                .iter()
                .map(|b| Entry { source: b.source.clone(), target: b.target.key(), style: b.style })
                .collect(),
        };
        let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(())
    }
}

/// Move a file that would not parse out of the way of the next save, so the
/// player's hand edits survive it. Answers where it went.
pub fn set_aside(path: &Path) -> Result<std::path::PathBuf, String> {
    let aside = path.with_extension("json.bad");
    std::fs::rename(path, &aside).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_learn::target::{Button, Mix};

    fn cc(port: &str, number: u8) -> Source {
        Source { port: port.into(), channel: 0, kind: Kind::Cc, number }
    }

    fn pad(number: u8) -> Source {
        Source { port: "Pads".into(), channel: 9, kind: Kind::Note, number }
    }

    fn inst(instrument: InstrumentType, param: usize) -> Target {
        Target::Instrument { instrument, param }
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-midimap-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_knob_moves_its_target_and_nothing_else_does() {
        let mut map = MidiMap::default();
        map.learn(cc("Knobs", 7), Target::Mix(Mix::Volume));
        assert_eq!(map.find(&cc("Knobs", 7), None, 0), Some((0, Target::Mix(Mix::Volume))));
        assert_eq!(map.find(&cc("Knobs", 8), None, 0), None);
        assert_eq!(map.find(&cc("Other", 7), None, 0), None, "the same number on another port is another knob");
    }

    #[test]
    fn one_knob_holds_one_control_per_instrument() {
        let mut map = MidiMap::default();
        let knob = cc("Knobs", 74);
        map.learn(knob.clone(), inst(InstrumentType::Prophet6, 7));
        map.learn(knob.clone(), inst(InstrumentType::Rhodes, 2));
        assert_eq!(map.find(&knob, Some(InstrumentType::Prophet6), 40).unwrap().1, inst(InstrumentType::Prophet6, 7));
        assert_eq!(map.find(&knob, Some(InstrumentType::Rhodes), 10).unwrap().1, inst(InstrumentType::Rhodes, 2));
        // Taught again on the Prophet: the old Prophet control goes, the
        // Rhodes stays.
        map.learn(knob.clone(), inst(InstrumentType::Prophet6, 9));
        assert_eq!(map.bindings().len(), 2);
        assert_eq!(map.find(&knob, Some(InstrumentType::Prophet6), 40).unwrap().1, inst(InstrumentType::Prophet6, 9));
    }

    /// A knob taught a plugin's control reaches it on a track that has the
    /// plugin — as its instrument or an insert — and nowhere else, beside
    /// what it was taught on other panels.
    #[test]
    fn a_plugins_control_is_found_where_the_plugin_is() {
        use crate::plugins::{intern, Format, Origin, PluginRef};
        let plugin = |id: &str| {
            intern(Origin::Plugin(PluginRef {
                format: Format::Clap,
                id: id.into(),
                name: String::new(),
                vendor: String::new(),
                version: String::new(),
                path: std::path::PathBuf::new(),
                instrument: false,
            }))
        };
        let (comp, verb) = (plugin("test.map.comp"), plugin("test.map.verb"));
        let mut map = MidiMap::default();
        let knob = cc("Knobs", 21);
        map.learn(knob.clone(), Target::Plugin { plugin: comp, param: 1001 });
        map.learn(knob.clone(), Target::Plugin { plugin: verb, param: 7 });
        map.learn(knob.clone(), inst(InstrumentType::Rhodes, 2));
        assert_eq!(map.bindings().len(), 3, "one control per plugin and per instrument");
        assert_eq!(map.find_plugin(&knob, &[verb]).unwrap().1, Target::Plugin { plugin: verb, param: 7 });
        assert_eq!(map.find_plugin(&knob, &[]), None, "not on a track without it");
        assert_eq!(map.find(&knob, Some(InstrumentType::Rhodes), 10).unwrap().1, inst(InstrumentType::Rhodes, 2));
    }

    /// Never taught on the Juno: it moves the Juno's control in the place
    /// it was taught last, and nothing on a panel too short for it.
    #[test]
    fn an_untaught_instrument_gets_the_control_in_the_same_place() {
        let mut map = MidiMap::default();
        let knob = cc("Knobs", 74);
        map.learn(knob.clone(), inst(InstrumentType::Prophet6, 7));
        map.learn(knob.clone(), inst(InstrumentType::Rhodes, 3));
        assert_eq!(map.find(&knob, Some(InstrumentType::Juno60), 20).unwrap().1, inst(InstrumentType::Juno60, 3));
        assert_eq!(map.find(&knob, Some(InstrumentType::Sampler), 2), None, "past the end of a short panel");
        assert_eq!(map.find(&knob, None, 0), None, "a bus has no panel");
    }

    #[test]
    fn learning_a_strip_control_replaces_a_knobs_instrument_controls_and_back() {
        let mut map = MidiMap::default();
        let knob = cc("Knobs", 74);
        map.learn(knob.clone(), inst(InstrumentType::Prophet6, 7));
        map.learn(knob.clone(), inst(InstrumentType::Rhodes, 3));
        map.learn(knob.clone(), Target::Mix(Mix::Pan));
        assert_eq!(map.bindings().len(), 1);
        map.learn(knob.clone(), inst(InstrumentType::Rhodes, 3));
        assert_eq!(map.bindings().len(), 1);
        assert_eq!(map.bindings()[0].target, inst(InstrumentType::Rhodes, 3));
    }

    #[test]
    fn a_thing_is_done_by_one_control() {
        let mut map = MidiMap::default();
        let play = Target::Button(Button::PlayPause);
        map.learn(pad(36), play);
        map.learn(pad(37), play);
        assert_eq!(map.source_for(play), Some(&pad(37)));
        assert!(!map.knows(&pad(36)), "the first pad still plays");
        assert!(map.forget(play));
        assert!(map.is_empty());
        assert!(!map.forget(play), "forgot something that was not there");
    }

    #[test]
    fn a_pad_can_only_be_a_switch() {
        assert!(accepts(Kind::Note, Target::Button(Button::Stop)));
        assert!(!accepts(Kind::Note, Target::Mix(Mix::Volume)));
        assert!(accepts(Kind::Cc, Target::Button(Button::Stop)), "a button that sends a CC is a switch too");
        assert!(accepts(Kind::Cc, inst(InstrumentType::DX7, 0)));
    }

    #[test]
    fn the_map_survives_a_round_trip_through_its_file() {
        let dir = scratch("round-trip");
        let path = dir.join("midi-map.json");
        let mut map = MidiMap::default();
        map.learn(cc("Arturia MiniLab mkII", 74), inst(InstrumentType::Prophet6, 7));
        map.learn(pad(36), Target::Button(Button::PlayPause));
        map.learn(cc("Knobs", 10), Target::Mix(Mix::SendB));
        map.binding_mut(2).unwrap().style = Style::Offset;
        map.save(&path).unwrap();
        assert!(!path.with_extension("json.tmp").exists(), "the temporary file was left behind");
        let loaded = MidiMap::load(&path).unwrap();
        assert_eq!(loaded.skipped, 0);
        assert_eq!(loaded.map, map);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_file_is_an_empty_map() {
        let dir = scratch("missing");
        let loaded = MidiMap::load(&dir.join("midi-map.json")).unwrap();
        assert!(loaded.map.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_is_an_error_and_can_be_set_aside() {
        let dir = scratch("broken");
        let path = dir.join("midi-map.json");
        std::fs::write(&path, "{ \"version\": 1, \"mappings\": [ oops").unwrap();
        assert!(MidiMap::load(&path).is_err());
        let aside = set_aside(&path).unwrap();
        assert!(!path.exists());
        assert!(aside.exists(), "the player's file was lost");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A newer version's targets, a pad bound to a knob's job and a channel
    /// that does not exist are each skipped, and counted; the rest loads.
    #[test]
    fn entries_this_version_cannot_use_are_skipped_not_fatal() {
        let dir = scratch("skipped");
        let path = dir.join("midi-map.json");
        std::fs::write(
            &path,
            r#"{ "version": 1, "mappings": [
                { "port": "Knobs", "channel": 0, "kind": "cc", "number": 7, "target": "mix/volume" },
                { "port": "Knobs", "channel": 0, "kind": "cc", "number": 8, "target": "mix/warp-drive" },
                { "port": "Pads", "channel": 0, "kind": "note", "number": 36, "target": "mix/pan" },
                { "port": "Knobs", "channel": 22, "kind": "cc", "number": 9, "target": "button/stop" }
            ] }"#,
        )
        .unwrap();
        let loaded = MidiMap::load(&path).unwrap();
        assert_eq!(loaded.skipped, 3);
        assert_eq!(loaded.map.bindings().len(), 1);
        assert_eq!(loaded.map.bindings()[0].style, Style::Unsure, "a missing style is a fresh one");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
