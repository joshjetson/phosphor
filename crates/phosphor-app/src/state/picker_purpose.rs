//! What the file picker's answer is for, and everything that differs by
//! it: the extension it lists, its title, its footer, its empty folder.

use std::path::Path;

/// What the picker's answer is for.
///
/// One picker, two jobs, and the difference is in the type rather than in a
/// second modal that would drift out of step with the first — the same
/// shape [`InstrumentPick`](super::InstrumentPick) uses for the instrument
/// menu's two answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PickerPurpose {
    /// Space+O: the answer is a session to open — or a MIDI file, opened
    /// as a new song.
    #[default]
    OpenSession,
    /// Space+I, and `I` on the tracks: the answer is a file to bring into
    /// the song — a MIDI file's tracks, or a WAV or MP3 as an audio clip.
    Import,
    /// `a` on the sampler: the answer is a sound for the pad under the
    /// caret.
    LoadSample,
    /// `C` on the sampler: the answer is a recording to chop across the
    /// keys. Same files, same folder as a sound for a pad — only what the
    /// answer is for differs.
    ChopSample,
    /// `a` in the playground: the answer is a loop or a song for a new
    /// circle — a WAV or an MP3, from the samples folder.
    Loop,
    /// Space+S, and Ctrl+S on a session that has never been saved: the
    /// answer is a folder and a name to write into it.
    SaveSession,
    /// The export panel's `to` row: a folder and a name for the file, in
    /// the format the panel is set to.
    Export(crate::export::Format),
    /// `i` on a wavetable synth's oscillator page: the answer is a table
    /// file — a WAV, a `.wt` or an MP3 — for that oscillator.
    ImportTable(usize),
}

impl PickerPurpose {
    /// The extension a file has to carry to be worth showing.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::OpenSession | Self::SaveSession => crate::paths::SESSION_EXT,
            Self::Import => crate::midi_file::EXTENSIONS[0],
            Self::LoadSample | Self::ChopSample | Self::Loop | Self::ImportTable(_) => "wav",
            Self::Export(format) => format.extension(),
        }
    }

    /// [`PickerPurpose::extension`] with its dot, as the name line shows it.
    #[must_use]
    pub const fn dot_extension(self) -> &'static str {
        match self {
            Self::OpenSession | Self::SaveSession => crate::paths::SESSION_DOT_EXT,
            Self::Import => crate::midi_file::DOT_EXTENSION,
            Self::LoadSample | Self::ChopSample | Self::Loop | Self::ImportTable(_) => ".wav",
            Self::Export(format) => format.dot_extension(),
        }
    }

    /// The file a name typed into this picker becomes: a session gets its
    /// extension the session's way ([`crate::paths::with_session_extension`]);
    /// an export keeps every dot the player typed and adds its own.
    #[must_use]
    pub fn file_named(self, path: std::path::PathBuf) -> std::path::PathBuf {
        match self {
            Self::Export(format) => crate::export::with_audio_extension(&path, format.extension()),
            _ => crate::paths::with_session_extension(path),
        }
    }

    /// Whether this purpose is about a song rather than a sound.
    ///
    /// A song's purposes list songs the same way — a song's sidecar folders
    /// folded away — and opening and saving share the folder the picker
    /// is remembered in, songs living together. An import starts there and
    /// then remembers its own, so a sound fetched from far away never
    /// moves where a new song is saved; the sampler keeps its own too.
    #[must_use]
    pub const fn is_session(self) -> bool {
        matches!(self, Self::OpenSession | Self::SaveSession | Self::Import)
    }

    /// Whether typing goes into a name rather than into the filter.
    #[must_use]
    pub const fn names_a_file(self) -> bool {
        matches!(self, Self::SaveSession | Self::Export(_))
    }

    /// Whether a file of this name is one of ours.
    ///
    /// Case-insensitive, because a WAV exported by another application is
    /// as likely to be `KICK.WAV` as `kick.wav`, and a kit that is invisible
    /// for that reason reads as a picker that cannot see the folder.
    ///
    /// Opening lists MIDI files beside the projects, since one opens as a
    /// new song; importing lists those and the audio files it can read.
    #[must_use]
    pub fn shows(self, name: &str) -> bool {
        let path = Path::new(name);
        match self {
            Self::OpenSession => self.has_extension(path) || crate::midi_file::is_midi_path(path),
            Self::Import => crate::midi_file::is_midi_path(path) || crate::audio_track::import::can_read(path),
            Self::Loop => self.has_extension(path) || crate::audio_file::is_mp3(path),
            Self::ImportTable(_) => {
                self.has_extension(path)
                    || crate::audio_file::is_mp3(path)
                    || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wt"))
            }
            _ => self.has_extension(path),
        }
    }

    fn has_extension(self, path: &Path) -> bool {
        path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(self.extension()))
    }

    /// What the title bar of the picker says it is for.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::OpenSession => "open project",
            Self::Import => "import audio or midi",
            Self::LoadSample => "load sample",
            Self::ChopSample => "chop a recording",
            Self::Loop => "a loop for a circle",
            Self::ImportTable(_) => "import a wavetable",
            Self::SaveSession => "save project",
            Self::Export(_) => "export to",
        }
    }

    /// What an empty folder says. Not "no files": a player who has arrived
    /// here has a next move, and this is the line that names it.
    #[must_use]
    pub const fn empty_words(self) -> &'static str {
        match self {
            Self::OpenSession => "no projects yet \u{00b7} ctrl+s saves your first one here",
            Self::Import => "no .wav, .mp3 or .mid here \u{00b7} h goes up, / types a path",
            Self::LoadSample | Self::ChopSample => {
                "drop .wav files in this folder, or press / to type a path"
            }
            Self::Loop => "drop .wav or .mp3 files here, or / types a path",
            Self::ImportTable(_) => "no tables here \u{00b7} .wav, .wt or .mp3 \u{00b7} h goes up, / types a path",
            // An empty folder is a perfectly good place to save into, so
            // this says that rather than reading as a dead end.
            Self::SaveSession => "nothing here yet \u{00b7} a name still saves into this folder",
            Self::Export(_) => "nothing here yet \u{00b7} a name exports into this folder",
        }
    }

    /// The footer of the box, for a picker with something typed into it or
    /// nothing.
    ///
    /// Two states and two lines, because the keys genuinely change: on the
    /// open pickers the letters stop walking the list once a filter exists,
    /// and on the save picker Enter stops meaning "go in" once a name does.
    /// Here rather than in the renderer because these are the same facts the
    /// key handler branches on — see [`FilePicker::list_owns_letters`] — and
    /// a footer that says one thing while the keys do another is worse than
    /// no footer at all.
    #[must_use]
    pub const fn footer(self, typed: bool) -> &'static [(&'static str, &'static str)] {
        match (self, typed) {
            // `\u{2190}` rather than `bksp` for the walk upwards: both do it,
            // and this line has sixty columns to say six things in. The
            // arrow is the one that costs three characters instead of six.
            // The way out comes before `/`, so a narrow box that has to
            // leave one out leaves out the path.
            (Self::SaveSession, false) => &[
                ("\u{2191}\u{2193}", " move  "),
                ("enter", " go in  "),
                ("\u{2190}", " up  "),
                ("type", " name  "),
                ("esc", " cancel  "),
                ("/", " path"),
            ],
            // One footer whatever is typed: the name is always there, and
            // Enter means the row under the cursor — "here", or a folder.
            // No typed-path road: the export panel is behind the picker,
            // and the list reaches any folder there is.
            (Self::Export(_), _) => &[
                ("\u{2191}\u{2193}", " move  "),
                ("enter", " here / go in  "),
                ("\u{2190}", " up  "),
                ("type", " name  "),
                ("esc", " cancel"),
            ],
            (Self::SaveSession, true) => &[
                ("\u{2191}\u{2193}", " move  "),
                ("enter", " save  "),
                ("bksp", " edit  "),
                ("esc", " cancel  "),
                ("/", " path"),
            ],
            (_, false) => &[
                ("j/k", " move  "),
                ("enter", " open  "),
                ("h", " up  "),
                ("type", " find  "),
                ("esc", " close  "),
                ("/", " path"),
            ],
            (_, true) => &[
                ("\u{2191}\u{2193}", " move  "),
                ("enter", " open  "),
                ("bksp", " widen  "),
                ("esc", " close  "),
                ("/", " path"),
            ],
        }
    }
}
