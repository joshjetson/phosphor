//! User tables: imported from files, active while the knob stays, kept in
//! and found in the library, missing ones playing the factory saw table.

use std::path::PathBuf;

use phosphor_dsp::wavetable::bank::patch;
use phosphor_dsp::wavetable::panel::{osc, osc_param};
use phosphor_dsp::wavetable::table::factory;

use super::*;
use crate::wavetable::files::{library, riff};

/// A scratch folder of the test's own.
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-wt-user-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A WAV of `frames` frames of `frame` points, with no chunk, at `path`.
fn plain_wav(path: &Path, frames: usize, frame: usize) {
    let points: Vec<f32> = (0..frames * frame).map(|i| ((i % frame) as f32 / frame as f32) * 2.0 - 1.0).collect();
    // Written as a table writes, then its chunk taken away by hand: the
    // layout of a plain float WAV.
    let mut bytes = riff::write(&points, frame, true);
    let clm = bytes.windows(4).position(|w| w == b"clm ").unwrap();
    let len = u32::from_le_bytes(bytes[clm + 4..clm + 8].try_into().unwrap()) as usize;
    bytes.drain(clm..clm + 8 + len + (len & 1));
    let riff_len = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff_len.to_le_bytes());
    std::fs::write(path, bytes).unwrap();
}

/// A file of whole 2048-point frames imports as a table of that many; one
/// whose size it cannot tell asks, and the answer cuts it.
#[test]
fn a_file_imports_or_asks() {
    let dir = scratch("import");
    let path = dir.join("ramps.wav");
    plain_wav(&path, 3, 2048);
    let Imported::Table(table) = import(&path, None, 3).unwrap() else { panic!("asked of whole frames") };
    assert_eq!((table.name.as_str(), table.table().unwrap().frames(), table.place), ("ramps", 3, 3));
    let odd = dir.join("odd.wav");
    plain_wav(&odd, 5, 1200);
    let Imported::AskFrameSize { name, points } = import(&odd, None, 3).unwrap() else { panic!("6000 points were not asked about") };
    assert_eq!((name.as_str(), points.len()), ("odd", 6000));
    let Imported::Table(cut) = import(&odd, Some(1200), 3).unwrap() else { panic!() };
    assert_eq!(cut.table().unwrap().frames(), 5);
    assert!(import(&dir.join("absent.wav"), None, 3).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A user table plays while the knob stays where it was; turned, the
/// factory table; missing, the factory saw table.
#[test]
fn a_user_table_plays_while_the_knob_stays() {
    let params = patch(0);
    let place = phosphor_dsp::wavetable::factory_table(&params, 0);
    let user_table = from_points("mine", &[0.5; 4096], 2048, true, place).unwrap();
    let id = user_table.id;
    let user: UserTables = [Some(Arc::new(user_table)), None];
    assert_eq!(tables_of(&params, &user)[0].id(), id);
    assert_eq!(tables_of(&params, &user)[1].id(), factory_tables(&params)[1].id());
    let mut turned = params;
    turned[osc_param(0, osc::TABLE)] = phosphor_dsp::wavetable::panel::at(1, factory::COUNT);
    assert_eq!(tables_of(&turned, &user)[0].id(), factory::table(1).id(), "a turned knob kept the user table");
    let missing: UserTables = [Some(Arc::new(UserTable::missing("gone", id, place))), None];
    assert_eq!(tables_of(&params, &missing)[0].id(), factory::table(0).id());
}

/// The library keeps a table under its name, the same table again in the
/// same file, a different one under the next free name; and finds each by
/// name and id.
#[test]
fn the_library_keeps_and_finds() {
    let dir = scratch("library");
    let a = from_points("pad/1", &[0.25; 2048], 2048, true, 0).unwrap();
    let b = from_points("pad/1", &[0.5, -0.5].repeat(1024), 2048, true, 0).unwrap();
    let first = library::keep_in(&dir, &a).unwrap();
    assert_eq!(first.file_name().unwrap(), "pad-1.wav");
    assert_eq!(library::keep_in(&dir, &a).unwrap(), first, "the same table was written again");
    let second = library::keep_in(&dir, &b).unwrap();
    assert_eq!(second.file_name().unwrap(), "pad-1 2.wav");
    assert_eq!(std::fs::read(&first).unwrap(), **a.bytes().unwrap(), "a different table wrote over the first");
    assert_eq!(library::find_in(&dir, "pad/1", b.id, 0).map(|t| t.id), Some(b.id));
    assert!(library::find_in(&dir, "pad/1", 7, 0).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
