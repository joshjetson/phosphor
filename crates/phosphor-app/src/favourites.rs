//! The player's favourite sounds: one list for every instrument, kept on
//! this computer in `<app dir>/favourites.json` and the same in every song.
//!
//! The add browser's Favourites family and the favourites view (Space F)
//! are two windows on this one list, so a star made in either shows in
//! both. Each entry is a [`SoundRef`] — a name, never a place in a bank —
//! in the order it was starred.
//!
//! Written through [`crate::player_file`]: whole or not at all, a last good
//! copy beside it, a file that will not read set aside rather than
//! written over. The first run that has no file reads the add browser's
//! old list out of `config.json` once and carries it over; the old key is
//! left where it was.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::sound_ref::{Resolved, SoundRef};
use crate::state::InstrumentType;

/// What the bottom bar calls the file.
const LABEL: &str = "favourites";

/// The file's format version.
pub const VERSION: u32 = 1;

/// Most favourites kept: a bound against a runaway file, not a limit a
/// player meets.
pub const MAX_FAVOURITES: usize = 10_000;

/// The file as it is written.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    version: u32,
    favourites: Vec<SoundRef>,
}

/// The list, and what a star asks of it every frame.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Favourites {
    /// Where it is kept; `None` keeps it in memory only, which is every
    /// test that does not name a scratch file.
    path: Option<PathBuf>,
    /// In the order they were starred.
    list: Vec<SoundRef>,
    /// The same entries, for a constant-time "is this one starred".
    set: HashSet<SoundRef>,
    /// The factory patches among them, by place, worked out when the list
    /// changes: what a row of patches asks while it is drawn.
    factory: HashSet<(InstrumentType, usize)>,
    /// Why the last change could not be saved, until the screen says so.
    /// The change itself stands: the star is on the screen, and the next
    /// save that works writes it.
    unsaved: Option<String>,
}

impl Favourites {
    /// Where the list is kept on this computer: `<app dir>/favourites.json`.
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        crate::paths::app_dir().map(|dir| dir.join("favourites.json"))
    }

    /// The list at `path`, or carried over from the add browser's old list
    /// when there is no file yet.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let stored = path.as_deref().map(|p| crate::player_file::load::<Stored>(p, LABEL));
        let list = match stored {
            Some(Ok(Some(stored))) => stored.favourites,
            // A file that is there and cannot be read is left alone, and a
            // save refuses to write over it — see `player_file::save`.
            Some(Err(_)) => Vec::new(),
            Some(Ok(None)) => crate::state::add_browser::prefs::legacy_favourites(),
            None => Vec::new(),
        };
        // Every entry the file holds, however many: the bound only stops
        // a star being added, and a list loaded is never written back
        // shorter than it was read.
        let mut favourites = Self { path, ..Self::default() };
        for sound in list {
            favourites.insert(sound);
        }
        favourites
    }

    /// Every favourite, in the order it was starred.
    #[must_use]
    pub fn list(&self) -> &[SoundRef] {
        &self.list
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    #[must_use]
    pub fn contains(&self, sound: &SoundRef) -> bool {
        self.set.contains(sound)
    }

    /// Whether factory patch `index` of `instrument` is a favourite.
    #[must_use]
    pub fn has_factory(&self, instrument: InstrumentType, index: usize) -> bool {
        self.factory.contains(&(instrument, index))
    }

    /// Star `sound`, or unstar it, and save. Answers whether it is a
    /// favourite now. A full list stars nothing more.
    pub fn toggle(&mut self, sound: SoundRef) -> bool {
        let starred = if self.contains(&sound) {
            self.take(&sound);
            false
        } else {
            if self.list.len() >= MAX_FAVOURITES {
                self.unsaved = Some(format!("{MAX_FAVOURITES} favourites already \u{00b7} remove one first"));
                return false;
            }
            self.insert(sound);
            true
        };
        self.save();
        starred
    }

    /// Unstar `sound` and save. Answers whether it was a favourite.
    pub fn remove(&mut self, sound: &SoundRef) -> bool {
        let was = self.take(sound);
        if was {
            self.save();
        }
        was
    }

    /// A preset of `instrument` was renamed: its favourite follows, keeping
    /// its place in the list.
    pub fn rename_preset(&mut self, instrument: InstrumentType, from: &str, to: &str) {
        let (Some(old), Some(new)) = (SoundRef::preset(instrument, from), SoundRef::preset(instrument, to)) else {
            return;
        };
        let Some(at) = self.list.iter().position(|s| *s == old) else { return };
        self.set.remove(&old);
        if self.set.insert(new.clone()) {
            self.list[at] = new;
        } else {
            // The new name was starred already: one row, not two.
            self.list.remove(at);
        }
        self.save();
    }

    /// The names starred Dream patches go by now, where `name_of` knows
    /// them: a patch renamed — here or in another Phosphor — keeps its star
    /// and shows its new name. Saved only when a name moved.
    pub fn rename_dreams(&mut self, name_of: impl Fn(&str) -> Option<String>) {
        let mut moved = false;
        for sound in &mut self.list {
            let SoundRef::Dream { patch, name } = sound else { continue };
            if let Some(now) = name_of(patch).filter(|now| *now != name.0) {
                name.0 = now;
                moved = true;
            }
        }
        if moved {
            // The set holds the same identities: a name is not one.
            self.save();
        }
    }

    /// Why the last change was not saved, once.
    pub fn take_error(&mut self) -> Option<String> {
        self.unsaved.take()
    }

    fn insert(&mut self, sound: SoundRef) {
        if !self.set.insert(sound.clone()) {
            return;
        }
        if let Some(Resolved::Factory(instrument, index)) = sound.resolve() {
            self.factory.insert((instrument, index));
        }
        self.list.push(sound);
    }

    fn take(&mut self, sound: &SoundRef) -> bool {
        if !self.set.remove(sound) {
            return false;
        }
        self.list.retain(|s| s != sound);
        if let Some(Resolved::Factory(instrument, index)) = sound.resolve() {
            self.factory.remove(&(instrument, index));
        }
        true
    }

    fn save(&mut self) {
        let Some(path) = &self.path else { return };
        let stored = Stored { version: VERSION, favourites: self.list.clone() };
        if let Err(e) = crate::player_file::save(path, LABEL, &stored) {
            tracing::warn!("favourites not saved to {}: {e}", path.display());
            self.unsaved = Some(format!("favourites not saved: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound_ref::TrackKind;

    fn scratch(tag: &str) -> crate::paths::ScratchDir {
        crate::paths::ScratchDir::new(&format!("phosphor-favourites-{tag}"))
    }

    /// Starred, saved, read back in the order they were starred — by name,
    /// so the factory patch finds its place again.
    #[test]
    fn favourites_survive_a_restart() {
        let dir = scratch("restart");
        let path = dir.join("favourites.json");
        let mut favs = Favourites::load(Some(path.clone()));
        let brass = SoundRef::factory(InstrumentType::Juno106, 40).unwrap();
        let pad = SoundRef::preset(InstrumentType::Cs80, "my pad").unwrap();
        assert!(favs.toggle(brass.clone()));
        assert!(favs.toggle(pad.clone()));
        assert!(favs.toggle(SoundRef::Track { track: TrackKind::Audio }));
        assert_eq!(favs.take_error(), None);

        let back = Favourites::load(Some(path.clone()));
        assert_eq!(back.list(), &[brass.clone(), pad.clone(), SoundRef::Track { track: TrackKind::Audio }]);
        assert!(back.has_factory(InstrumentType::Juno106, 40));
        assert!(back.contains(&pad));

        // Unstarred, and gone from the file too.
        let mut favs = back;
        assert!(!favs.toggle(brass));
        assert!(!Favourites::load(Some(path)).has_factory(InstrumentType::Juno106, 40));
    }

    /// A favourite whose sound has gone keeps its place: it is the player's
    /// note that they liked something, and only they take it away.
    #[test]
    fn a_missing_sound_keeps_its_place() {
        let dir = scratch("missing");
        let path = dir.join("favourites.json");
        let gone = SoundRef::Factory { synth: "juno106".into(), bank: "A1".into(), patch: "not a patch".into(), repeat: 0 };
        std::fs::write(
            &path,
            serde_json::to_vec(&Stored { version: VERSION, favourites: vec![gone.clone()] }).unwrap(),
        )
        .unwrap();
        let favs = Favourites::load(Some(path));
        assert_eq!(favs.list(), &[gone.clone()]);
        assert_eq!(gone.resolve(), None);
    }

    /// A Dream patch is starred by its id: renamed, it is still the same
    /// favourite, and the list takes its new name — kept across a restart.
    #[test]
    fn a_dream_patch_keeps_its_star_through_a_rename() {
        let dir = scratch("dream");
        let path = dir.join("favourites.json");
        let mut patch = crate::dream::Patch::new("Pad");
        let mut favs = Favourites::load(Some(path.clone()));
        assert!(favs.toggle(SoundRef::dream(&patch)));
        patch.name = "Warm pad".into();
        assert!(favs.contains(&SoundRef::dream(&patch)), "the rename lost the star");
        favs.rename_dreams(|id| (id == patch.id).then(|| patch.name.clone()));
        let back = Favourites::load(Some(path));
        assert_eq!(back.list()[0].name(), "Warm pad");
        assert_eq!(back.list()[0].resolve(), Some(Resolved::Dream(patch.id.clone())));
    }

    /// Renaming a preset moves its star with it, in place.
    #[test]
    fn a_renamed_preset_keeps_its_star() {
        let mut favs = Favourites::load(None);
        let first = SoundRef::factory(InstrumentType::Juno60, 0).unwrap();
        favs.toggle(first.clone());
        favs.toggle(SoundRef::preset(InstrumentType::Juno60, "old").unwrap());
        favs.toggle(SoundRef::factory(InstrumentType::Juno60, 1).unwrap());
        favs.rename_preset(InstrumentType::Juno60, "old", "new");
        assert_eq!(favs.list()[0], first);
        assert_eq!(favs.list()[1], SoundRef::preset(InstrumentType::Juno60, "new").unwrap());
        assert!(!favs.contains(&SoundRef::preset(InstrumentType::Juno60, "old").unwrap()));
        assert_eq!(favs.list().len(), 3);
    }

    /// A file holding more than the bound — edited by hand — keeps every
    /// entry through the next save; the bound only refuses a new star.
    #[test]
    fn a_long_file_is_never_shortened() {
        let dir = scratch("long");
        let path = dir.join("favourites.json");
        let many: Vec<SoundRef> =
            (0..MAX_FAVOURITES + 5).map(|i| SoundRef::Kit { name: format!("kit {i}") }).collect();
        std::fs::write(&path, serde_json::to_vec(&Stored { version: VERSION, favourites: many.clone() }).unwrap()).unwrap();
        let mut favs = Favourites::load(Some(path.clone()));
        assert_eq!(favs.len(), MAX_FAVOURITES + 5, "the list was cut on loading");
        assert!(!favs.toggle(SoundRef::Kit { name: "one more".into() }), "a star was added past the bound");
        assert!(favs.take_error().is_some());
        // A change that is not an addition saves the whole list.
        assert!(!favs.toggle(many[0].clone()));
        assert_eq!(Favourites::load(Some(path)).len(), MAX_FAVOURITES + 4);
    }

    /// A file that will not read is never written over by the next star.
    #[test]
    fn a_damaged_file_is_set_aside_not_overwritten() {
        let dir = scratch("damaged");
        let path = dir.join("favourites.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let mut favs = Favourites::load(Some(path.clone()));
        assert!(favs.list().is_empty());
        favs.toggle(SoundRef::factory(InstrumentType::Rhodes, 0).unwrap());
        assert_eq!(favs.take_error(), None);
        let kept: Vec<_> = std::fs::read_dir(&*dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("unreadable"))
            .collect();
        assert_eq!(kept.len(), 1, "the damaged file was not kept");
        assert_eq!(Favourites::load(Some(path)).list().len(), 1);
    }
}
