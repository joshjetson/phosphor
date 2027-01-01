//! The one-line text field behind every typed answer: a path, a name.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputModalKind {
    SaveAs,
    Open,
    /// Naming a user preset from the preset browser.
    PresetName,
    /// A new name for the preset under the preset browser's cursor (`n`).
    PresetRename,
    /// Naming a drum kit made from a sampler's pads.
    KitName,
    /// Renaming the track under the cursor.
    RenameTrack,
    /// Naming the progression in the progression editor.
    ProgressionName,
    /// A sample file to put on the sampler's current pad.
    SamplePath,
    /// A recording to open in the chop screen.
    ChopPath,
    /// A file to import: a MIDI file's tracks, or a WAV or MP3 as a clip.
    ImportPath,
    /// A value for the ruler's point at the cursor: a tempo ("128") on the
    /// tempo row, a signature ("7/8") on the signature row.
    RulerValue,
    /// The tempo a loop or a recording was made at ("92.5"), typed on its
    /// held `bpm`.
    LoopTempo,
    /// A name for the section boundary at the ruler's cursor — a new one
    /// (`a`) or one renamed (`n`).
    SectionName,
    /// A value typed into the control under the cursor of a device's face
    /// or panel ("2.5k", "300ms", "brass").
    ControlValue,
    /// A new name for the playground's circle under the cursor.
    CircleName,
    /// A WAV or MP3 for a new circle in the playground, typed as a path.
    LoopPath,
    /// A wavetable file for an oscillator, typed as a path.
    TablePath,
    /// The points in a frame of a wavetable file that does not say
    /// ("2048").
    FrameSize,
    /// The name an oscillator's table is written to the library under.
    TableName,
    /// The song bar the piano roll goes to (`G`), "17".
    RollBar,
    /// A name for the Dream Synth's bank (`true`) or patch (`false`) the
    /// panel stands on — a new one or one renamed.
    DreamName { bank: bool },
    /// How much of track `track` goes to the return in `slot`, in percent
    /// ("35", "off").
    SendAmount { track: usize, slot: phosphor_core::fx::ReturnSlot },
    /// A pattern for clip `clip` of track `track` ("bd*2 [~ sn]"), or for a
    /// new clip on it when `None` — see [`crate::pattern_clip`].
    Pattern { track: usize, clip: Option<usize> },
}

#[derive(Debug)]
pub struct InputModal {
    pub open: bool,
    pub kind: InputModalKind,
    pub buffer: String,
    pub cursor: usize,
    /// The name Enter uses when nothing has been typed after the directory.
    ///
    /// Shown dim, after the cursor, rather than sitting in the field: a
    /// prompt that opens with `sessions/untitled.phos` already in it and the
    /// cursor at the end means every character typed lands *after* the
    /// extension. A player typing the name of their song got
    /// `sessions/untitled.phosneon_causeway`, and the file that appeared was
    /// called untitled.
    placeholder: String,
    /// The folder the answer will be written into, drawn dim under the
    /// field.
    ///
    /// The save prompt asks for a name rather than a path now, so the
    /// folder is no longer in the field where a player could read it — and
    /// a prompt that writes a file somewhere it never named is how a save
    /// goes missing. Empty on every prompt that is not about a file.
    hint: String,
}

impl Default for InputModal {
    fn default() -> Self { Self::new() }
}

impl InputModal {
    pub fn new() -> Self {
        Self {
            open: false,
            kind: InputModalKind::SaveAs,
            buffer: String::new(),
            cursor: 0,
            placeholder: String::new(),
            hint: String::new(),
        }
    }

    /// Ask for a name to save under.
    ///
    /// The escape hatch behind the save picker rather than the front door:
    /// `/` in that picker opens this, for the folders and the paths a list
    /// cannot reach. A name, not a path — the field is empty and the folder
    /// it will be written into is named under it; see
    /// [`crate::paths::sessions_home`] for which folder that is by default
    /// and [`crate::paths::save_target`] for the joining.
    ///
    /// A path typed here is still honoured exactly as typed, so `ideas/jam`
    /// keeps meaning what it always did.
    ///
    /// `default_name` is what Enter falls back to on an untouched prompt,
    /// and is shown dim where the name would go — a suggestion rather than
    /// text to delete. `folder` is where the name will be written, which
    /// the caller supplies rather than this looking it up: the save and the
    /// prompt have to name the same folder, and two lookups are two answers
    /// waiting to differ.
    pub fn open_save(&mut self, default_name: &str, folder: &str) {
        self.open = true;
        self.kind = InputModalKind::SaveAs;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder = default_name.to_string();
        self.hint = folder.to_string();
    }

    /// [`Self::open_save`] with `typed` already in the field.
    ///
    /// `/` in the save picker can be pressed with a name half typed, and a
    /// road out that silently drops what was typed is a road nobody takes
    /// twice. The suggestion goes with it: there is nothing to suggest once
    /// there is a name in the field.
    pub fn open_save_typed(&mut self, typed: &str, folder: &str) {
        self.open_save("untitled.phos", folder);
        if !typed.is_empty() {
            self.buffer = typed.to_string();
            self.cursor = self.len_chars();
        }
    }

    /// Ask for a path to open, typed out, starting on the sessions home.
    ///
    /// The escape hatch behind the picker rather than the front door: `/`
    /// in the picker opens this, for the paths a list cannot reach. The
    /// folder is in the field rather than under it, because here it is
    /// something to edit. A relative path typed here is also looked for
    /// under the application directory, so the way a checkout spells a
    /// session keeps working from anywhere. See
    /// [`crate::paths::find_session`].
    pub fn open_load(&mut self) {
        self.open_load_in(&crate::paths::session_prompt_dir());
    }

    /// [`Self::open_load`] starting on `folder` — the one the picker was
    /// showing, so that `/` continues the walk rather than undoing it.
    pub fn open_load_in(&mut self, folder: &str) {
        self.open_path_in(InputModalKind::Open, folder);
    }

    /// The typed road behind the import picker: a file's path, starting on
    /// the folder the picker was showing.
    pub fn open_import_path_in(&mut self, folder: &str) {
        self.open_path_in(InputModalKind::ImportPath, folder);
    }

    fn open_path_in(&mut self, kind: InputModalKind, folder: &str) {
        self.open = true;
        self.kind = kind;
        self.buffer = folder.to_string();
        if !self.buffer.is_empty() && !self.buffer.ends_with(std::path::MAIN_SEPARATOR) {
            self.buffer.push(std::path::MAIN_SEPARATOR);
        }
        self.cursor = self.len_chars();
        self.placeholder.clear();
        self.hint.clear();
    }

    /// Name a user preset. Starts empty rather than on a suggestion, because
    /// a suggestion the player accepts by reflex is how a bank fills up with
    /// eight sounds called "juno".
    pub fn open_preset_name(&mut self) {
        self.open_named(InputModalKind::PresetName, "");
    }

    /// Rename a track. Starts empty with the current name as the dim
    /// fallback, so Enter on an untouched prompt changes nothing and the
    /// first key pressed is the first letter of the new name.
    pub fn open_rename(&mut self, current: &str) {
        self.open_named(InputModalKind::RenameTrack, current);
    }

    /// A generic named prompt: empty field, `current` as the dim fallback.
    pub fn open_named(&mut self, kind: InputModalKind, current: &str) {
        self.open = true;
        self.kind = kind;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder = current.to_string();
        self.hint.clear();
    }

    /// A prompt holding `text` to edit, the cursor at its end: a pattern
    /// reopened to change one step.
    pub fn open_typed(&mut self, kind: InputModalKind, text: &str) {
        self.open_named(kind, "");
        self.buffer = text.to_string();
        self.cursor = self.len_chars();
    }

    /// How many characters are in the field.
    ///
    /// The cursor counts characters, not bytes. It has to: it is drawn as a
    /// column on a screen and moved by an arrow key, both of which are
    /// character-shaped. `String` is indexed in bytes, so every method here
    /// converts — and the ones that did not used to panic the whole
    /// application the first time an accented letter was typed into a
    /// filename, which is a perfectly ordinary thing to do.
    fn len_chars(&self) -> usize {
        self.buffer.chars().count()
    }

    /// The byte offset of character `index`, or the end of the string.
    fn byte_at(&self, index: usize) -> usize {
        self.buffer
            .char_indices()
            .nth(index)
            .map_or(self.buffer.len(), |(offset, _)| offset)
    }

    pub fn type_char(&mut self, ch: char) {
        let at = self.byte_at(self.cursor);
        self.buffer.insert(at, ch);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let at = self.byte_at(self.cursor);
            self.buffer.remove(at);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.len_chars() {
            let at = self.byte_at(self.cursor);
            self.buffer.remove(at);
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.len_chars() { self.cursor += 1; }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.len_chars();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder.clear();
        self.hint.clear();
    }

    pub fn value(&self) -> &str {
        &self.buffer
    }

    /// The folder this answer goes into, for the line under the field, or
    /// nothing when the prompt is not about a file.
    #[must_use]
    pub fn hint(&self) -> &str {
        &self.hint
    }

    /// Whether the field names a file yet, or is still just a directory.
    fn names_a_file(&self) -> bool {
        !self
            .buffer
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .is_empty()
    }

    /// The dim suggestion drawn where the name would go, or nothing once
    /// there is a name there.
    #[must_use]
    pub fn placeholder(&self) -> &str {
        if self.placeholder.is_empty() || self.names_a_file() {
            ""
        } else {
            &self.placeholder
        }
    }

    /// What Enter means: exactly what was typed, or the suggestion when
    /// nothing was typed after the directory.
    ///
    /// The distinction matters because the two used to be the same string in
    /// the field, and "what was typed" then included a filename the player
    /// never chose.
    #[must_use]
    pub fn resolved(&self) -> String {
        if self.names_a_file() {
            self.buffer.clone()
        } else {
            format!("{}{}", self.buffer, self.placeholder)
        }
    }
}
