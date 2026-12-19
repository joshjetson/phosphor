//! The space menu: what its keys do, and the menu itself.

use super::*;

/// Actions that can be triggered from the space menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceAction {
    PlayPause,
    /// Stop and return the playhead to the top of the song.
    Stop,
    ToggleRecord,
    /// Keep what was just played, recording or not (`K`: lower-case `k`
    /// moves the menu's cursor).
    KeepPlayed,
    ToggleLoop,
    ToggleMetronome,
    Panic,
    Save,
    Open,
    /// A MIDI file's tracks, into the song.
    Import,
    AddInstrument,
    Delete,
    CycleTheme,
    EditMode,
    Quantize,
    Presets,
    /// The practice room.
    Fingers,
    /// The list of what the player's controllers have been taught.
    MidiMap,
    /// The export panel: the song as an audio file.
    Export,
    /// The audio setup card: the interface, its input, the latency.
    AudioSetup,
    /// The ruler: sections, tempo changes, signatures and chords.
    Ruler,
    /// The keys to the clip view — when the track has one.
    FocusClipView,
    /// The song's saved versions: browse them and go back to one.
    Versions,
    /// The undo history: every step, and a jump to any of them.
    UndoHistory,
    /// The computer keyboard as a MIDI keyboard — Ctrl+K anywhere.
    ComputerKeys,
}

impl SpaceAction {
    /// Whether the action leaves the undo history or the saved versions
    /// list up where it is: the transport's keys, which a player reaches for
    /// while looking at something else. Everything else opens a mode or a
    /// menu of its own that wants the keys.
    #[must_use]
    pub fn leaves_lists_open(self) -> bool {
        matches!(
            self,
            Self::PlayPause | Self::Stop | Self::ToggleRecord | Self::KeepPlayed
                | Self::ToggleMetronome | Self::Panic | Self::CycleTheme
        )
    }
}

/// The space menu: press Space to open; Space again plays or pauses, and
/// Esc closes it.
/// Shows all Space+key shortcuts, actions, and help topics.
#[derive(Debug)]
pub struct SpaceMenu {
    pub open: bool,
    pub cursor: usize,
    /// Which section is active.
    pub section: SpaceMenuSection,
    /// The help topic whose card is open, if one is.
    ///
    /// The list used to be the whole of it: Enter resolved a row by looking
    /// up its shortcut key, help topics have no shortcut, and so pressing
    /// Enter on one did nothing at all. This is what Enter opens.
    pub topic: Option<usize>,
    /// First line of that card on the screen.
    pub scroll: usize,
    /// How many of its lines fit, set from the terminal each frame so that
    /// scrolling stops where the drawing does.
    pub page_rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceMenuSection {
    /// Main shortcuts list.
    Actions,
    /// Help topics.
    Help,
}

impl Default for SpaceMenu {
    fn default() -> Self { Self::new() }
}

impl SpaceMenu {
    pub fn new() -> Self {
        Self {
            open: false,
            cursor: 0,
            section: SpaceMenuSection::Actions,
            topic: None,
            scroll: 0,
            page_rows: 12,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.cursor = 0;
            self.section = SpaceMenuSection::Actions;
        }
        self.close_topic();
    }

    pub fn move_up(&mut self) {
        if self.topic.is_some() {
            self.scroll_body(-1);
        } else if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.topic.is_some() {
            self.scroll_body(1);
            return;
        }
        let max = self.item_count();
        if self.cursor + 1 < max { self.cursor += 1; }
    }

    pub fn switch_section(&mut self) {
        if self.topic.is_some() {
            return;
        }
        self.section = match self.section {
            SpaceMenuSection::Actions => SpaceMenuSection::Help,
            SpaceMenuSection::Help => SpaceMenuSection::Actions,
        };
        self.cursor = 0;
    }

    // ── The help card ──

    /// Open the topic under the cursor. Only the help section has any.
    pub fn open_topic(&mut self) {
        if self.section != SpaceMenuSection::Help {
            return;
        }
        if self.cursor < HELP_TOPICS.len() {
            self.topic = Some(self.cursor);
            self.scroll = 0;
        }
    }

    /// Shut the card, answering whether one was open — which is what tells
    /// Esc whether it has closed the card or should close the menu.
    pub fn close_topic(&mut self) -> bool {
        self.scroll = 0;
        self.topic.take().is_some()
    }

    /// The topic being read, if any.
    #[must_use]
    pub fn open_help(&self) -> Option<&'static HelpTopic> {
        HELP_TOPICS.get(self.topic?)
    }

    /// How much of the card is off the bottom of the screen.
    #[must_use]
    pub fn scroll_max(&self) -> usize {
        self.open_help()
            .map_or(0, |topic| topic.body.len().saturating_sub(self.page_rows.max(1)))
    }

    /// Move the card under the window, stopping at both ends: a page of text
    /// that scrolls past its own last line reads as a page that has been
    /// lost.
    pub fn scroll_body(&mut self, delta: i32) {
        let max = self.scroll_max();
        self.scroll = (self.scroll as i32 + delta).clamp(0, max as i32) as usize;
    }

    /// Told the terminal's height each frame, so that "the bottom" means the
    /// same thing to the keys and to the drawing.
    pub fn set_terminal_rows(&mut self, rows: u16) {
        let body = self.open_help().map_or(0, |topic| topic.body.len());
        self.page_rows = help_page_rows(rows, body).max(1);
        let max = self.scroll_max();
        self.scroll = self.scroll.min(max);
    }

    fn item_count(&self) -> usize {
        match self.section {
            SpaceMenuSection::Actions => SPACE_ACTIONS.len(),
            SpaceMenuSection::Help => HELP_TOPICS.len(),
        }
    }
}

/// The one row whose key is not Space and a letter: the computer keyboard,
/// which is Ctrl+K from anywhere and so from the menu too.
pub const KEYS_ROW: &str = "ctrl+k";

/// Space menu action entries: (key, label, description).
pub const SPACE_ACTIONS: &[(&str, &str, &str)] = &[
    ("spc+1", "transport", "focus transport controls"),
    ("spc+2", "tracks",    "focus the tracks panel"),
    ("spc+3", "clip view", "focus clip / piano roll panel"),
    ("spc+p", "play/pause","toggle playback · space again does too"),
    ("spc+0", "stop",      "stop and return to bar 1"),
    ("spc+r", "record",    "toggle global recording"),
    ("spc+K", "keep",      "keep what you just played"),
    ("spc+l", "loop",      "edit loop region"),
    ("spc+m", "metronome", "toggle click track"),
    ("spc+!", "panic",     "kill all sound immediately"),
    ("spc+a", "add instr", "new track: instrument, audio, plugin"),
    ("spc+s", "save",      "save project"),
    ("spc+o", "open",      "open project, or a .mid as a new song"),
    ("spc+i", "import",    "a .mid file's tracks into the song"),
    ("spc+d", "delete",    "delete selected track/clip"),
    ("spc+e", "edit mode", "note-level piano roll editing"),
    ("spc+q", "quantize",  "snap notes to grid"),
    ("spc+w", "presets",   "save / load instrument presets"),
    ("spc+v", "vibe",      "cycle color theme"),
    ("spc+f", "fingers",   "practice room: technique drills"),
    (KEYS_ROW, "keys",     "play the computer keyboard"),
    ("spc+c", "midi map",  "what your controller's knobs do"),
    ("spc+b", "export",    "the song as a wav, mp3 or midi file"),
    ("spc+g", "audio",     "input, latency, test tone"),
    ("spc+t", "ruler",     "sections, tempo, signatures, chords"),
    ("spc+u", "versions",  "saved versions: go back to one"),
    ("spc+z", "history",   "undo history: go back to any step"),
    ("spc+h", "help",      "open help topics"),
];
