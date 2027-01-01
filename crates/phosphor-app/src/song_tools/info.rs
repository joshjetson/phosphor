//! `phosphor --info song.phos`: what a song is, at a glance — its length,
//! tempo, key and sections, every strip and what plays on it, and whether
//! the sample files and plugins it needs are all on this computer (what is
//! missing is said in red).

use std::path::PathBuf;

use serde::Serialize;

use crate::export::headless::Opened;
use crate::state::{FxType, InstrumentType, TrackState};

use super::{count, Paint};

/// A file or a plugin the song needs, and whether it is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Needed {
    pub name: String,
    pub found: bool,
}

/// One strip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Strip {
    pub name: String,
    /// `track`, `group`, `return`, `master`.
    pub kind: &'static str,
    pub instrument: Option<String>,
    pub clips: usize,
    pub notes: usize,
    pub effects: Vec<String>,
    pub muted: bool,
    pub soloed: bool,
    /// The fader, in dB; `None` at the bottom of its travel.
    pub volume_db: Option<f32>,
}

/// Everything `--info` says.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Info {
    pub path: String,
    /// When the file was last written, on this computer's clock.
    pub saved: Option<String>,
    pub bars: i64,
    /// The arrangement's length, before any tail rings out.
    pub seconds: f64,
    pub tempo_bpm: f64,
    pub tempo_changes: usize,
    pub signature: String,
    pub key: Option<String>,
    pub chords: usize,
    /// Each section's name and the bar it starts on.
    pub sections: Vec<(String, i64)>,
    pub sample_rate: u32,
    pub strips: Vec<Strip>,
    pub samples: Vec<Needed>,
    pub wavetables: Vec<Needed>,
    pub plugins: Vec<Needed>,
}

/// The instrument on `track` as a player names it: `Juno-106 · Strings`,
/// its patch after the instrument.
fn instrument(track: &TrackState) -> Option<String> {
    let kind = track.instrument_type?;
    Some(match super::patch(track) {
        Some(patch) => format!("{} \u{00b7} {patch}", kind.label()),
        None => kind.label().into_owned(),
    })
}

/// The strip at `row` of `nav`, as the listing shows it.
fn strip(nav: &crate::state::NavState, row: usize) -> Strip {
    let track = &nav.tracks[row];
    let held = |id| nav.tracks.iter().filter(|t| t.group == Some(id)).count();
    let group = track.is_group().then(|| track.mixer_id.map_or(0, held)).map(|n| format!("group of {}", count(n, "track")));
    Strip {
        name: super::strip_name(nav, row),
        kind: super::strip_kind(track),
        instrument: instrument(track).or_else(|| track.is_audio().then(|| "audio".into())).or(group),
        clips: track.clips.len(),
        notes: track.clips.iter().map(|c| c.notes.len()).sum(),
        effects: track.fx_chain.iter().map(|fx| fx.fx_type.label().into_owned()).collect(),
        muted: track.muted,
        soloed: track.soloed,
        volume_db: track.volume_db(),
    }
}

/// A plugin the song names, by the name it knows it by, and whether this
/// computer has it: the last scan found it, or its file is where the song
/// last found it.
fn plugin(id: crate::plugins::PluginId) -> Needed {
    let reference = crate::plugins::plugin_ref(id);
    let here = crate::plugins::is_installed(id) || reference.as_ref().is_some_and(|r| r.path.exists());
    let name = match &reference {
        Some(r) if !r.vendor.is_empty() => format!("{} ({})", crate::plugins::name(id), r.vendor),
        _ => crate::plugins::name(id),
    };
    Needed { name, found: here }
}

/// What `--info` says about `opened`.
#[must_use]
pub fn of(mut opened: Opened) -> Info {
    // What the last scan found: read from its cache, never scanned here.
    let _ = crate::plugins::scan::load_cached();
    let map = std::sync::Arc::clone(&opened.song.tempo);
    let tracks = &opened.song.tracks;
    let end = crate::timeline::arranged_end(tracks, &map).unwrap_or(0);
    let dir = crate::session_load::session_dir(&opened.path);
    // A frozen track's audio missing costs the song nothing but time: the
    // track plays live. Said so, beside its name.
    let frozen: Vec<String> = opened.file.tracks.iter().filter_map(|t| t.frozen.clone()).collect();
    let mut samples: Vec<Needed> = Vec::new();
    for stored in crate::versions::audio::paths_mut(&mut opened.file) {
        let path = stored.clone();
        let found = crate::sampler::sidecar::find_layer_file(&dir, &PathBuf::from(&path)).is_file();
        let name = if !found && frozen.contains(&path) { format!("{path} (frozen audio \u{00b7} plays live)") } else { path };
        if !name.is_empty() && !samples.iter().any(|n| n.name == name) {
            samples.push(Needed { name, found });
        }
    }
    let wavetables = tracks
        .iter()
        .flat_map(|t| t.user_tables.iter().flatten())
        .map(|table| Needed { name: table.name.clone(), found: table.found.is_some() })
        .collect();
    let mut plugins: Vec<Needed> = Vec::new();
    for track in tracks {
        let instrument = match track.instrument_type {
            Some(InstrumentType::Plugin(id)) => Some(id),
            _ => None,
        };
        let effects = track.fx_chain.iter().filter_map(|fx| if let FxType::Plugin(id) = fx.fx_type { Some(id) } else { None });
        for needed in instrument.into_iter().chain(effects).map(plugin) {
            if !plugins.contains(&needed) {
                plugins.push(needed);
            }
        }
    }
    let rows = crate::state::NavState::new(crate::session_load::screen_rows(tracks.clone()));
    let file = &opened.file;
    let saved =std::fs::metadata(&opened.path).and_then(|m| m.modified()).ok();
    Info {
        path: opened.path.display().to_string(),
        saved: saved.map(|t| super::versions::stamp(crate::wall_clock::of(t))),
        bars: super::diff::bars(tracks, &map),
        seconds: map.seconds_at(end),
        tempo_bpm: map.base_bpm(),
        tempo_changes: map.tempos().len().saturating_sub(1),
        signature: map.signature_at(0).to_string(),
        key: crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()).key().map(|k| k.name()),
        chords: file.chords.len(),
        sections: map.sections().iter().map(|s| (s.name.to_string(), map.bar_at(s.tick) + 1)).collect(),
        sample_rate: file.transport.sample_rate,
        strips: (0..rows.tracks.len()).map(|row| strip(&rows, row)).collect(),
        samples,
        wavetables,
        plugins,
    }
}

/// A strip's line: `  bass        Juno-60 · 3 clips · 48 notes · Delay`.
fn strip_line(s: &Strip) -> String {
    let mut parts: Vec<String> = s.instrument.iter().cloned().collect();
    // The master has nothing to play: its level is what there is to say.
    if s.kind == "master" {
        parts.push(format!("{} dB", super::db(s.volume_db.map(f64::from))));
    }
    if s.clips > 0 {
        parts.push(count(s.clips, "clip"));
    }
    if s.notes > 0 {
        parts.push(count(s.notes, "note"));
    }
    if !s.effects.is_empty() {
        parts.push(s.effects.join(", "));
    }
    if s.muted {
        parts.push("muted".into());
    }
    if s.soloed {
        parts.push("soloed".into());
    }
    let name = crate::state::elide_right(&s.name, 14);
    format!("  {name:<15}{}", parts.join(" \u{00b7} "))
}

/// A list of what the song needs, missing ones in red.
fn needed(lines: &mut Vec<String>, title: &str, list: &[Needed], paint: Paint) {
    if list.is_empty() {
        return;
    }
    let missing = list.iter().filter(|n| !n.found).count();
    let tail = if missing > 0 { paint.red(&format!(", {missing} missing")) } else { ", all found".into() };
    lines.push(String::new());
    lines.push(format!("{title} ({}{tail})", list.len()));
    for n in list {
        lines.push(if n.found { format!("  {}", n.name) } else { paint.red(&format!("  missing  {}", n.name)) });
    }
}

impl Info {
    /// What the terminal shows.
    #[must_use]
    pub fn lines(&self, paint: Paint) -> Vec<String> {
        let mut lines = vec![self.path.clone()];
        let saved = self.saved.as_ref().map_or_else(String::new, |s| format!(" \u{00b7} saved {s}"));
        lines.push(format!("  length   {} \u{00b7} {}{saved}", count(usize::try_from(self.bars).unwrap_or(0), "bar"), super::clock(self.seconds)));
        let changes = if self.tempo_changes > 0 { format!(" ({})", count(self.tempo_changes, "change")) } else { String::new() };
        let bpm = phosphor_core::tempo_map::bpm_words(phosphor_core::tempo_map::centibpm(self.tempo_bpm));
        lines.push(format!("  tempo    {bpm} bpm{changes} \u{00b7} {}", self.signature));
        if let Some(key) = &self.key {
            let chords = if self.chords > 0 { format!(" \u{00b7} {}", count(self.chords, "chord")) } else { String::new() };
            lines.push(format!("  key      {key}{chords}"));
        }
        if !self.sections.is_empty() {
            let sections: Vec<String> = self.sections.iter().map(|(name, bar)| format!("{name} (bar {bar})")).collect();
            lines.push(format!("  sections {}", sections.join(", ")));
        }
        lines.push(format!("  rate     {}", crate::export::khz(self.sample_rate)));
        let soloed: Vec<&str> = self.strips.iter().filter(|s| s.soloed).map(|s| s.name.as_str()).collect();
        for (title, kinds) in [("tracks", &["track", "group"][..]), ("returns", &["return"][..]), ("master", &["master"][..])] {
            let of: Vec<&Strip> = self.strips.iter().filter(|s| kinds.contains(&s.kind)).collect();
            if of.is_empty() {
                continue;
            }
            lines.push(String::new());
            if title != "master" {
                lines.push(format!("{title} ({})", of.len()));
            }
            lines.extend(of.into_iter().map(strip_line));
        }
        if !soloed.is_empty() {
            lines.push(format!("  solo is on \u{00b7} only {} heard, and only they get stems", soloed.join(", ")));
        }
        needed(&mut lines, "samples", &self.samples, paint);
        needed(&mut lines, "wavetables", &self.wavetables, paint);
        needed(&mut lines, "plugins", &self.plugins, paint);
        lines
    }

    /// What `--info --json` prints.
    #[must_use]
    pub fn json(&self) -> super::Json {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        value["missing"] = self.missing().into();
        value
    }

    /// How many of the files and plugins the song needs are missing.
    #[must_use]
    pub fn missing(&self) -> usize {
        self.samples.iter().chain(&self.wavetables).chain(&self.plugins).filter(|n| !n.found).count()
    }
}
