//! User tables: imported from files, active while the knob stays, kept in
//! and found in the library, missing ones playing Basic Shapes.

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

/// 2048-point frames of `points` as a user table at factory place `place`.
pub(crate) fn table_of(name: &str, points: &[f32], place: usize) -> UserTable {
    from_points(name, points, FRAME, true, place, &Building::default()).unwrap()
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
    let quiet = Building::default();
    let Imported::Table(table) = import(&path, None, 3, &quiet).unwrap() else { panic!("asked of whole frames") };
    assert_eq!((table.name.as_str(), table.table().unwrap().frames(), table.place), ("ramps", 3, 3));
    let odd = dir.join("odd.wav");
    plain_wav(&odd, 5, 1200);
    let Imported::AskFrameSize { name, points } = import(&odd, None, 3, &quiet).unwrap() else { panic!("6000 points were not asked about") };
    assert_eq!((name.as_str(), points.len()), ("odd", 6000));
    let building = Building::default();
    let Imported::Table(cut) = import(&odd, Some(1200), 3, &building).unwrap() else { panic!() };
    assert_eq!(cut.table().unwrap().frames(), 5);
    // Two passes of five frames: the 1200-point frames made 2048-point ones.
    assert_eq!((building.done.load(Ordering::Relaxed), building.total.load(Ordering::Relaxed)), (10, 10));
    // And it is the table its own file builds.
    let rebuilt = UserTable::from_bytes("odd", cut.bytes().unwrap().clone(), 3).unwrap();
    assert_eq!(rebuilt.id, cut.id);
    assert!(import(&dir.join("absent.wav"), None, 3, &quiet).is_err());
    let stopped = Building::default();
    stopped.cancel.store(true, Ordering::Relaxed);
    assert_eq!(import(&path, None, 3, &stopped).err().as_deref(), Some(CANCELLED));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A user table plays while the knob stays where it was; turned, the
/// factory table; missing, Basic Shapes.
#[test]
fn a_user_table_plays_while_the_knob_stays() {
    let params = patch(0);
    let place = phosphor_dsp::wavetable::factory_table(&params, 0);
    let user_table = table_of("mine", &[0.5; 4096], place);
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
    let a = table_of("pad/1", &[0.25; 2048], 0);
    let b = table_of("pad/1", &[0.5, -0.5].repeat(1024), 0);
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

/// A name held by a file that will not read is not free: it is left be,
/// and the table goes under the next name. A name that only starts like
/// the table's is not one of its copies.
#[test]
fn an_unreadable_name_is_never_written_over() {
    let dir = scratch("unreadable");
    // A folder where the file would go reads as an error, not as nothing.
    std::fs::create_dir_all(dir.join("pad.wav")).unwrap();
    let table = table_of("pad", &[0.25; 2048], 0);
    let kept = library::keep_in(&dir, &table).unwrap();
    assert_eq!(kept.file_name().unwrap(), "pad 2.wav");
    assert!(dir.join("pad.wav").is_dir(), "what was at the name was touched");
    let other = table_of("padding", &[0.5, -0.5].repeat(1024), 0);
    library::keep_in(&dir, &other).unwrap();
    assert!(library::find_in(&dir, "pad", other.id, 0).is_none(), "padding was taken for a copy of pad");
    assert_eq!(library::find_in(&dir, "pad", table.id, 0).map(|t| t.id), Some(table.id));
    let _ = std::fs::remove_dir_all(&dir);
}
