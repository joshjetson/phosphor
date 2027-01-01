//! The favourites view — Space then capital F, or its row on the Space
//! menu: every favourite of every instrument, in one list.
//!
//! Grouped by instrument, in the add browser's order: an "instruments"
//! group first for whole instruments and kinds of track, then each synth,
//! the drums, the sampler and the plugins. Inside a group, the order they
//! were starred. A favourite whose sound has gone keeps its row and is
//! drawn red.
//!
//! UI-free: the rows, the cursor and the filter. What Enter does — load
//! onto the track, or add one — is the front end's, which has the engine
//! and the undo stack. The rows are built when the view opens and after a
//! change, never while drawing: whether a preset is still in its bank is a
//! file read.

use crate::favourites::Favourites;
use crate::sound_ref::{Resolved, SoundRef};
use crate::state::add_browser::catalog;
use crate::state::InstrumentType;

/// One row of the view.
#[derive(Debug, Clone, PartialEq)]
pub enum FavRow {
    /// A group's name.
    Header(String),
    Entry(FavEntry),
}

/// One favourite, as the view shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct FavEntry {
    pub sound: SoundRef,
    /// What it names in this build, when it names anything.
    pub resolved: Option<Resolved>,
    /// Its name: the patch's, the preset's, the kit's.
    pub name: String,
    /// Where it lives: a factory patch's bank, or empty.
    pub bank: String,
    /// What kind of sound it is, in a word.
    pub kind: &'static str,
    /// The sound is no longer there: drawn red, Enter says so.
    pub missing: bool,
}

/// The view's state.
#[derive(Debug, Default)]
pub struct FavouritesView {
    pub open: bool,
    /// The rows, headers among them, as last built.
    pub rows: Vec<FavRow>,
    /// The cursor, as a place among the entries — headers are skipped.
    pub cursor: usize,
    /// What `/` has had typed, while it is filtering.
    pub filter: Option<String>,
    /// The favourite a "remove? y/n" is about.
    pub pending: Option<SoundRef>,
}

/// The word for a kind of sound.
#[must_use]
pub fn kind_word(sound: &SoundRef) -> &'static str {
    match sound {
        SoundRef::Instrument { .. } => "instrument",
        SoundRef::Factory { .. } => "factory",
        SoundRef::Preset { .. } => "preset",
        SoundRef::Kit { .. } => "kit",
        SoundRef::Track { .. } => "track",
        SoundRef::EffectFactory { .. } => "factory fx",
        SoundRef::EffectPreset { .. } => "fx preset",
        SoundRef::Dream { .. } => "dream",
    }
}

/// Where a group sits, and what it is called: whole instruments and track
/// kinds first, then the instruments in the add browser's order, the
/// plugins by name, then each effect, in the effect menu's order — and last
/// anything this build cannot name.
fn group_of(sound: &SoundRef, resolved: Option<&Resolved>) -> (usize, String) {
    if let Some(key) = sound.effect() {
        let fx = crate::state::FxType::from_key(key);
        let at = fx.and_then(|fx| crate::state::FxType::ALL.iter().position(|&f| f == fx));
        let name = fx.map_or_else(|| key.to_string(), |fx| fx.label().into_owned());
        return (at.map_or(usize::MAX, |at| usize::MAX / 2 + at), name);
    }
    let instrument = match (sound, resolved) {
        (SoundRef::Instrument { .. } | SoundRef::Track { .. }, _) => return (0, "instruments".to_string()),
        (_, Some(r)) => r.instrument(),
        (_, None) => crate::sound_ref::synth_of(sound.synth().unwrap_or_default()),
    };
    let Some(instrument) = instrument else {
        return (usize::MAX, sound.synth().unwrap_or("kits").to_string());
    };
    let order = catalog::synths()
        .chain([InstrumentType::DrumRack, InstrumentType::Sampler])
        .position(|i| i == instrument)
        .map_or(usize::MAX - 1, |at| at + 1);
    (order, instrument.label().into_owned())
}

impl FavouritesView {
    /// Open on the list as it is now. `present` answers whether a sound
    /// that resolved is still there — a preset in its bank, a kit in the
    /// library, a plugin installed.
    pub fn show(&mut self, favourites: &Favourites, present: &dyn Fn(&SoundRef, &Resolved) -> bool) {
        self.open = true;
        self.cursor = 0;
        self.filter = None;
        self.pending = None;
        self.rebuild(favourites, present);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.rows.clear();
        self.filter = None;
        self.pending = None;
    }

    /// Build the rows again — after a change, or as the filter narrows —
    /// keeping the cursor on the same favourite where it is still listed.
    pub fn rebuild(&mut self, favourites: &Favourites, present: &dyn Fn(&SoundRef, &Resolved) -> bool) {
        let was = self.selected().map(|e| e.sound.clone());
        let wanted = self.filter.as_deref().map(str::to_lowercase).filter(|w| !w.is_empty());
        let mut grouped: Vec<((usize, String), FavEntry)> = favourites
            .list()
            .iter()
            .map(|sound| {
                let resolved = sound.resolve();
                let missing = resolved.as_ref().is_none_or(|r| !present(sound, r));
                let bank = match sound {
                    SoundRef::Factory { bank, .. } => bank.clone(),
                    _ => String::new(),
                };
                let entry = FavEntry { name: sound.name(), bank, kind: kind_word(sound), missing, sound: sound.clone(), resolved };
                (group_of(&entry.sound, entry.resolved.as_ref()), entry)
            })
            .filter(|((_, group), e)| {
                wanted.as_deref().is_none_or(|w| {
                    [e.name.as_str(), e.bank.as_str(), group.as_str()].iter().any(|t| t.to_lowercase().contains(w))
                })
            })
            .collect();
        // Stable: inside a group, the order they were starred.
        grouped.sort_by_key(|((order, group), _)| (*order, group.clone()));
        self.rows.clear();
        let mut last: Option<String> = None;
        for ((_, group), entry) in grouped {
            if last.as_deref() != Some(group.as_str()) {
                self.rows.push(FavRow::Header(group.clone()));
                last = Some(group);
            }
            self.rows.push(FavRow::Entry(entry));
        }
        let count = self.entry_count();
        self.cursor = was
            .and_then(|sound| self.entries().position(|e| e.sound == sound))
            .unwrap_or(self.cursor)
            .min(count.saturating_sub(1));
    }

    /// The entries, in row order.
    pub fn entries(&self) -> impl Iterator<Item = &FavEntry> {
        self.rows.iter().filter_map(|row| match row {
            FavRow::Entry(e) => Some(e),
            FavRow::Header(_) => None,
        })
    }

    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.entries().count()
    }

    /// The favourite under the cursor.
    #[must_use]
    pub fn selected(&self) -> Option<&FavEntry> {
        self.entries().nth(self.cursor)
    }

    /// The row the cursor's entry is drawn on.
    #[must_use]
    pub fn cursor_row(&self) -> usize {
        let mut seen = 0;
        for (row, r) in self.rows.iter().enumerate() {
            if let FavRow::Entry(_) = r {
                if seen == self.cursor {
                    return row;
                }
                seen += 1;
            }
        }
        0
    }

    /// j/k, g/G: along the entries, held to the list.
    pub fn step(&mut self, delta: isize) {
        let last = self.entry_count().saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, last.max(0)) as usize;
    }
}

impl crate::state::NavState {
    /// Every instrument's favourites.
    #[must_use]
    pub fn favourites(&self) -> &Favourites {
        &self.instrument_modal.prefs.favourites
    }

    pub fn favourites_mut(&mut self) -> &mut Favourites {
        &mut self.instrument_modal.prefs.favourites
    }

    /// The sound track `track_idx`'s panel is, as a favourite keeps it: the
    /// user preset it was loaded from, the player's own kit a Drum Rack
    /// plays, or the factory patch its selectors are on — edited or not,
    /// because a star names a sound to come back to and never saves one. A
    /// plugin with no preset of ours is the plugin. `None` for a track with
    /// nothing to star: an audio track, an external synth, a sampler.
    #[must_use]
    pub fn panel_sound(&self, track_idx: usize) -> Option<SoundRef> {
        let track = self.tracks.get(track_idx)?;
        let instrument = track.instrument_type?;
        if let Some(name) = &track.preset {
            return SoundRef::preset(instrument, name);
        }
        if let Some(kit) = track.user_kit() {
            return Some(SoundRef::Kit { name: kit.name.clone() });
        }
        if instrument.plugin().is_some() {
            return SoundRef::instrument(instrument);
        }
        SoundRef::factory(instrument, crate::factory::place(instrument, &track.synth_params)?)
    }

    /// Whether the panel's sound is starred — what the patch control's star
    /// asks while it is drawn: a factory patch by its place, in constant
    /// time; anything else by its name.
    #[must_use]
    pub fn panel_starred(&self, track_idx: usize) -> bool {
        let Some(track) = self.tracks.get(track_idx) else { return false };
        let Some(instrument) = track.instrument_type else { return false };
        if track.preset.is_none() && track.user_kit().is_none() && instrument.plugin().is_none() {
            return crate::factory::place(instrument, &track.synth_params)
                .is_some_and(|index| self.favourites().has_factory(instrument, index));
        }
        self.panel_sound(track_idx).is_some_and(|sound| self.favourites().contains(&sound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn favourites(sounds: &[SoundRef]) -> Favourites {
        let mut favs = Favourites::load(None);
        for s in sounds {
            favs.toggle(s.clone());
        }
        favs
    }

    fn everything_present(_: &SoundRef, _: &Resolved) -> bool {
        true
    }

    /// Grouped by instrument in the browser's order, whole instruments
    /// first, the order starred kept inside a group.
    #[test]
    fn grouped_by_instrument() {
        let dx7 = SoundRef::factory(InstrumentType::DX7, 3).unwrap();
        let juno_a = SoundRef::factory(InstrumentType::Juno60, 5).unwrap();
        let juno_b = SoundRef::preset(InstrumentType::Juno60, "mine").unwrap();
        let audio = SoundRef::Track { track: crate::sound_ref::TrackKind::Audio };
        let favs = favourites(&[dx7.clone(), juno_a.clone(), audio.clone(), juno_b.clone()]);
        let mut view = FavouritesView::default();
        view.show(&favs, &everything_present);
        let headers: Vec<&str> = view
            .rows
            .iter()
            .filter_map(|r| if let FavRow::Header(h) = r { Some(h.as_str()) } else { None })
            .collect();
        let juno = catalog::synths().position(|i| i == InstrumentType::Juno60).unwrap();
        let dx = catalog::synths().position(|i| i == InstrumentType::DX7).unwrap();
        assert_eq!(headers[0], "instruments");
        assert_eq!(headers.len(), 3);
        assert_eq!(headers[1], if juno < dx { "Juno-60" } else { "DX7" });
        let order: Vec<&SoundRef> = view.entries().map(|e| &e.sound).collect();
        assert_eq!(order[0], &audio);
        let juno_rows: Vec<&SoundRef> = order.iter().copied().filter(|s| s.synth() == Some("juno60")).collect();
        assert_eq!(juno_rows, [&juno_a, &juno_b], "starring order lost inside the group");
        // The cursor skips the headers.
        view.step(1);
        assert!(matches!(view.rows[view.cursor_row()], FavRow::Entry(_)));
        assert_eq!(view.cursor_row(), 3, "the cursor stood on a group's name");
    }

    /// A sound that has gone is marked, and keeps its row.
    #[test]
    fn a_gone_sound_is_marked() {
        let gone = SoundRef::Factory { synth: "dx7".into(), bank: "nope".into(), patch: "nope".into(), repeat: 0 };
        let preset = SoundRef::preset(InstrumentType::Cs80, "deleted").unwrap();
        let favs = favourites(&[gone.clone(), preset.clone()]);
        let mut view = FavouritesView::default();
        view.show(&favs, &|s, _| !matches!(s, SoundRef::Preset { .. }));
        assert!(view.entries().all(|e| e.missing));
        assert_eq!(view.entry_count(), 2);
    }

    /// The filter narrows by name, bank or instrument, and the cursor stays
    /// on its favourite.
    #[test]
    fn the_filter_narrows() {
        let favs = favourites(&[
            SoundRef::factory(InstrumentType::Juno60, 0).unwrap(),
            SoundRef::preset(InstrumentType::Cs80, "glass bells").unwrap(),
        ]);
        let mut view = FavouritesView::default();
        view.show(&favs, &everything_present);
        view.filter = Some("bell".into());
        view.rebuild(&favs, &everything_present);
        assert_eq!(view.entry_count(), 1);
        assert_eq!(view.selected().unwrap().name, "glass bells");
        view.filter = Some("cs-80".into());
        view.rebuild(&favs, &everything_present);
        assert_eq!(view.entry_count(), 1);
    }
}
