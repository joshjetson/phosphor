//! Space+I: a MIDI file's tracks into the song. Space+O on a `.mid`: the
//! file as a new, untitled song.
//!
//! The reading and the planning are [`phosphor_app::midi_file`]'s; this is
//! the glue. The tracks it is handed are whole — instrument, panel, clip —
//! and each is given sound by [`App::materialize_track`], the road undo
//! and duplicate take, so an imported track is a track like any other the
//! moment it lands. The whole import is one step on the undo stack: the
//! tracks, and the tempo map when the song took the file's.

use super::*;

use std::path::Path;

use phosphor_app::midi_file::{self, SongMidi};
use phosphor_app::state::PickerPurpose;
use phosphor_core::project::TrackKind;

use crate::state::undo::StateSlice;

impl App {
    /// Space+I: the MIDI files in the projects folder — the same folder
    /// Space+O lists them in.
    pub(crate) fn open_midi_import_picker(&mut self) {
        let dir = self.projects_dir();
        crate::debug_log::user(&format!("file picker: midi files in {}", dir.display()));
        self.nav.file_picker.show(PickerPurpose::ImportMidi, dir, None);
    }

    /// Read a MIDI file, or say why it cannot be read and answer `None`.
    fn read_midi(&mut self, path: &Path) -> Option<SongMidi> {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let read = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| midi_file::read::read(&bytes));
        match read {
            Ok(song) => Some(song),
            Err(why) => {
                self.flash(format!("{name}: {why}"));
                None
            }
        }
    }

    /// The picker's answer, or the typed path: import that file.
    pub(crate) fn do_import_midi(&mut self, path: &str) {
        // A take lands on the armed track when recording stops, and a
        // dozen tracks arriving under it would leave it guessing which.
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first (spc+r) \u{00b7} then import");
        }
        let path = Path::new(path);
        crate::debug_log::user(&format!("import midi \u{2192} {}", path.display()));
        let Some(song) = self.read_midi(path) else { return };
        if let Some(plan) = self.import_midi(&song) {
            self.flash(plan.summary());
        }
    }

    /// Lay a read file into the song as one undo step, answering what it
    /// laid — or `None`, having said why nothing went in.
    fn import_midi(&mut self, song: &SongMidi) -> Option<midi_file::import::Import> {
        // A held ruler point is put down first, its carry a step of its own.
        self.drop_held_edit();
        let playhead = self.engine.transport.position_ticks();
        let plan = match midi_file::import::plan(song, &self.nav.tracks, &self.nav.tempo, playhead) {
            Ok(plan) => plan,
            Err(why) => {
                self.flash(why);
                return None;
            }
        };
        // New tracks go where a new track always goes: after the last
        // track, before the buses.
        let first = self.nav.tracks.iter().position(|t| t.is_bus()).unwrap_or(self.nav.tracks.len());
        let mut before = Vec::new();
        let mut after = Vec::new();
        if let Some(map) = &plan.tempo {
            before.push(StateSlice::Tempo { map: Arc::clone(&self.nav.tempo) });
            self.nav.tempo = Arc::new(map.clone());
            self.push_tempo_map();
            after.push(StateSlice::Tempo { map: Arc::clone(&self.nav.tempo) });
        }
        for (offset, track) in plan.tracks.iter().enumerate() {
            let idx = first + offset;
            self.materialize_track(idx, track);
            if let Some(made) = self.nav.tracks.get(idx).filter(|t| t.kind == TrackKind::Instrument) {
                after.push(StateSlice::Track { track_idx: idx, track: Some(Box::new(made.clone())) });
            }
        }
        // Undone from the last track up, so each removal leaves the ones
        // still to go where the step says they are.
        let made = after.iter().filter(|s| matches!(s, StateSlice::Track { .. })).count();
        before.extend((first..first + made).rev().map(|track_idx| StateSlice::Track { track_idx, track: None }));
        self.nav.push_undo_step(StateSlice::Group(before), StateSlice::Group(after), "import midi");
        Some(plan)
    }

    /// Space+O on a MIDI file: a new song holding nothing but the file —
    /// its tracks, its tempo, its signatures — with no name of its own, so
    /// that Ctrl+S asks for one and the `.mid` is never written over.
    pub(crate) fn open_midi_song(&mut self, path: &Path) {
        // Read first: a file that will not open, or holds nothing to
        // import, costs the song nothing.
        let Some(song) = self.read_midi(path) else { return };
        if let Err(why) = midi_file::import::check(&song) {
            return self.flash(why);
        }
        // A new song starts from the default map; the import gives it the
        // file's, which a file with no tempo in it leaves at 120 and 4/4.
        self.clear_song(phosphor_core::tempo_map::TempoMap::default());
        self.apply_transport(&crate::session::SessionTransport::default());
        self.restore_buses(None);
        self.nav.export.settings = phosphor_app::export::ExportSettings::default();
        self.set_session_path(None);
        self.untitled_stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        let imported = self.import_midi(&song);
        // Like any load, the song starts with no history.
        self.nav.undo_stack.clear();
        self.nav.automation.record.new_song();
        if let Some(plan) = imported {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let tracks = phosphor_app::midi_file::counted(plan.tracks.len(), "track", "tracks");
            let mut said = format!("opened {name} \u{00b7} {tracks} \u{00b7} ctrl+s names it");
            if let Some(first) = plan.left_out.first() {
                said = format!("{said} \u{00b7} {first}");
            }
            self.flash(said);
        }
    }
}
