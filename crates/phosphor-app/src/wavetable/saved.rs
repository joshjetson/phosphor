//! What the wavetable synth keeps beyond its knobs, as songs and presets
//! write it: each LFO's drawn curve, and each oscillator's own table.
//! Optional everywhere it appears and absent until there is one, so every
//! file written before — and every file of every other instrument — reads
//! and writes byte for byte as it did.
//!
//! A song carries its tables as files in its own folder (`<song>.samples`,
//! where its recordings go), named for the table and its id, so the song
//! names a table by name, id and factory place alone and finds the file
//! from those.
//! A table not in the song's folder is looked for in the library; one in
//! neither keeps its place, missing (see [`super::user`]).

use std::path::Path;
use std::sync::Arc;

use phosphor_dsp::wavetable::panel::{LFOS, OSCS};
use phosphor_plugin::curve::{Curve, Point};
use serde::{Deserialize, Serialize};

use super::files::library;
use super::user::{self, UserTable, UserTables};
use crate::state::{InstrumentType, TrackState};

/// One oscillator's own table, as a song or a preset names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTable {
    pub osc: usize,
    pub name: String,
    /// The table's id, what the file found must build.
    pub id: u64,
    /// The factory place the table knob named when the table was put on:
    /// a place, as every selector is saved, so a longer list keeps it.
    pub place: usize,
}

impl SavedTable {
    /// The table's file in a song's folder.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("wavetable-{}-{:016x}.wav", library::file_name(&self.name), self.id)
    }
}

/// The tables `track` plays of its own, as written: active ones only — a
/// table whose knob has been turned away plays nothing, and is not kept.
#[must_use]
pub fn saved_tables(track: &TrackState) -> Vec<SavedTable> {
    if track.instrument_type != Some(InstrumentType::Wavetable) {
        return Vec::new();
    }
    (0..OSCS)
        .filter_map(|o| {
            let t = user::active(&track.synth_params, &track.user_tables, o)?;
            Some(SavedTable { osc: o, name: t.name.clone(), id: t.id, place: t.place })
        })
        .collect()
}

/// Every found table the `tracks` play, written into the folder beside
/// the song at `session`, once each: how many were written.
///
/// # Errors
///
/// Words for a player when the folder or a file cannot be written.
pub fn write_beside(session: &Path, tracks: &[TrackState]) -> Result<usize, String> {
    let dir = crate::sampler::sidecar::sidecar_dir(session);
    let mut written = 0;
    for track in tracks {
        for saved in saved_tables(track) {
            let Some(bytes) = track.user_tables[saved.osc].as_ref().and_then(|t| t.bytes().cloned()) else { continue };
            let path = dir.join(saved.file_name());
            if path.exists() {
                continue;
            }
            std::fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
            phosphor_core::safe_file::write(&path, &bytes).map_err(|e| format!("could not write {}: {e}", path.display()))?;
            written += 1;
        }
    }
    Ok(written)
}

/// The tables a song names, found in a `.samples` folder beside it in
/// `session_dir` (its own, under whatever name the song has now), or in the
/// library, or kept missing. The id in a file's name makes it the one.
#[must_use]
pub fn restore_tables(saved: &[SavedTable], session_dir: &Path) -> UserTables {
    let folders: Vec<std::path::PathBuf> = std::fs::read_dir(session_dir)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.extension().is_some_and(|x| x == "samples")).collect())
        .unwrap_or_default();
    let mut tables: UserTables = Default::default();
    for s in saved.iter().filter(|s| s.osc < OSCS) {
        let beside = folders
            .iter()
            .find_map(|dir| std::fs::read(dir.join(s.file_name())).ok())
            .and_then(|bytes| UserTable::from_bytes(&s.name, Arc::from(bytes), s.place).ok())
            .filter(|t| t.id == s.id);
        let found = beside.or_else(|| library::dir().and_then(|d| library::find_in(&d, &s.name, s.id, s.place)));
        tables[s.osc] = Some(Arc::new(found.unwrap_or_else(|| UserTable::missing(&s.name, s.id, s.place))));
    }
    tables
}

/// What a preset of `track` keeps beyond its knobs — its drawn curves and
/// its own tables, those kept in the library on the way so the preset can
/// find them — or `None` with nothing to keep.
///
/// # Errors
///
/// Words for a player when a table cannot be written to the library.
pub fn preset_extra(track: &TrackState) -> Result<Option<crate::preset::PresetExtra>, String> {
    let tables = saved_tables(track);
    if let Some(dir) = library::dir() {
        for s in &tables {
            if let Some(table) = track.user_tables[s.osc].as_deref().filter(|t| t.found.is_some()) {
                library::keep_in(&dir, table)?;
            }
        }
    }
    let lfo_curves = track.drawn_curves().map(|c| SavedCurves::from_curves(c));
    Ok((lfo_curves.is_some() || !tables.is_empty()).then_some(crate::preset::PresetExtra { lfo_curves, tables, ..Default::default() }))
}

/// A loaded preset's extra put on `track`: its drawn curves, or the
/// defaults; its tables found in the library, or kept missing.
pub fn apply_preset_extra(track: &mut TrackState, extra: Option<&crate::preset::PresetExtra>) {
    track.lfo_curves = extra.and_then(|e| e.lfo_curves.as_ref()).map(SavedCurves::to_curves);
    // No song folder: the library, or missing.
    track.user_tables = extra.map_or_else(Default::default, |e| restore_tables(&e.tables, Path::new("")));
}

/// The synth's drawn curves as a file holds them: one list of points an
/// LFO, each point `[place, level, bend]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCurves(pub Vec<Vec<[f32; 3]>>);

impl SavedCurves {
    /// A track's or a preset's curves, as written.
    #[must_use]
    pub fn from_curves(curves: &[Curve]) -> Self {
        Self(curves.iter().map(|c| c.points().iter().map(|p| [p.x, p.y, p.bend]).collect()).collect())
    }

    /// The curves back, one an LFO: a file with fewer has the default curve
    /// where it stops, and points past the thirty-two a curve holds, or
    /// out of range, are kept to it as any curve keeps them.
    #[must_use]
    pub fn to_curves(&self) -> Arc<[Curve]> {
        (0..LFOS)
            .map(|l| {
                self.0.get(l).map_or_else(Curve::default, |points| {
                    let points: Vec<Point> = points.iter().map(|&[x, y, bend]| Point::new(x, y, bend)).collect();
                    Curve::new(&points)
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Curves written and read back are the curves; a short or empty file
    /// reads as the defaults where it stops; the JSON is the plain shape.
    #[test]
    fn curves_survive_the_file() {
        let drawn = Curve::new(&[Point::new(0.0, -0.5, 0.25), Point::new(0.5, 1.0, -0.5)]);
        let curves: Arc<[Curve]> = (0..LFOS).map(|l| if l == 1 { drawn } else { Curve::default() }).collect();
        let saved = SavedCurves::from_curves(&curves);
        let json = serde_json::to_string(&saved).unwrap();
        let back: SavedCurves = serde_json::from_str(&json).unwrap();
        assert_eq!(*back.to_curves(), *curves);
        assert!(json.starts_with("[[[0.0,0.0,0.0]"), "{json}");
        let short = SavedCurves(vec![vec![[0.0, 0.5, 0.0]]]);
        let read = short.to_curves();
        assert_eq!(read.len(), LFOS);
        assert_eq!(read[0].level(0.7), 0.5);
        assert_eq!(read[3], Curve::default());
    }
}
