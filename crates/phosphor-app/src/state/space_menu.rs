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
    /// The count-in a step on: off, 1, 2, 4 bars.
    CountIn,
    /// The punch a step on: off, a bar of pre-roll, two, none.
    Punch,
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
    /// The groove card for the clip in the roll (`;` there).
    Groove,
    /// A pattern typed for the clip at hand, or a new pattern clip (`"` on
    /// the tracks and in the roll).
    Pattern,
    Presets,
    /// Every favourite sound of every instrument, in one list.
    Favourites,
    /// The library: every sound in Phosphor, found as it is typed.
    Library,
    /// The practice room.
    Fingers,
    /// The playground: circles to launch, two decks to mix.
    Playground,
    /// The list of what the player's controllers have been taught.
    MidiMap,
    /// The export panel: the song as an audio file.
    Export,
    /// The track under the cursor to audio on a new track — `b` on its row.
    Bounce,
    /// The clip at hand chopped onto a sampler's keys — `C` on the clip.
    AutoChop,
    /// The audio setup card: the interface, its input, the latency.
    AudioSetup,
    /// The ruler: sections, tempo changes, signatures and chords.
    Ruler,
    /// The keys to the clip view — when the track has one.
    FocusClipView,
    /// The mixer: every strip side by side, as a console.
    Mixer,
    /// The song's saved versions: browse them and go back to one.
    Versions,
    /// The undo history: every step, and a jump to any of them.
    UndoHistory,
    /// The computer keyboard as a MIDI keyboard — Ctrl+K anywhere.
    ComputerKeys,
    /// The mouse on or off: a preference of this computer.
    ToggleMouse,
    /// Clips on the lanes snap, or move freely (`#`): kept with the song.
    ToggleSnap,
    /// The list of grids clips snap to on the lanes (`` ` `` steps them).
    LaneGrid,
    /// The right-click menu for what the tracks pane's cursor is on (`?`).
    ContextMenu,
    /// Every overridden automation lane plays again (`R`; the transport's
    /// `auto` cell).
    ReenableAutomation,
    /// Knob moves written into the automation lanes while the song plays,
    /// or not (`A`; the transport's `write` cell).
    WriteAutomation,
    /// Writing in touch or latch (`W`): a preference of this computer.
    WriteMode,
    /// The scope — the mix as a vectorscope and a spectrum — up in the
    /// clip view's place, or put away.
    Scope,
    /// Motion a step on: off, calm, full. A preference of this computer.
    Motion,
    /// The first-run tour, from its row in help.
    Tour,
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
                | Self::ToggleMetronome | Self::CountIn | Self::Punch | Self::Panic | Self::CycleTheme | Self::ToggleMouse
                | Self::Motion | Self::WriteAutomation | Self::WriteMode
        )
    }

    /// Whether the playground stays up under the action: the transport's
    /// keys, and the cards and lists that open over any screen. The rest
    /// are the song screen's, and leave the playground to show it.
    #[must_use]
    pub fn keeps_playground(self) -> bool {
        self.leaves_lists_open()
            || matches!(
                self,
                Self::Save
                    | Self::Open
                    | Self::Import
                    | Self::Export
                    | Self::AudioSetup
                    | Self::Versions
                    | Self::UndoHistory
                    | Self::MidiMap
                    | Self::ComputerKeys
                    | Self::Playground
                    | Self::Tour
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
    /// What `/` has had typed into it, while it searches every action and
    /// every key in help — see [`super::space_search`]. `None` is the
    /// sheet, where a letter runs its action.
    pub search: Option<String>,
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
            search: None,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.search = None;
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
        if self.search.is_some() {
            return self.hits().len();
        }
        match self.section {
            SpaceMenuSection::Actions => SPACE_ACTIONS.len(),
            SpaceMenuSection::Help => HELP_TOPICS.len(),
        }
    }
}

/// A row whose key is not Space and a letter: the computer keyboard,
/// which is Ctrl+K from anywhere and so from the menu too.
pub const KEYS_ROW: &str = "ctrl+k";

/// The other such row: bounce, whose key is `b` on the tracks pane. It has
/// no Space letter on purpose — Space then capital B, one Shift away from
/// the export's small b, would have bounced and muted a track by a slip —
/// so it runs from the sheet with Enter alone.
pub const BOUNCE_ROW: &str = "tracks b";

/// And auto chop, whose key is `C` on a clip: Space then capital C is the
/// count-in already, so it runs from the sheet with Enter too.
pub const CHOP_ROW: &str = "tracks C";

/// What the sheet's narrow key column shows for row key `key`, and what
/// the sentence under the sheet says it is.
#[must_use]
pub fn row_key(key: &'static str) -> (&'static str, String) {
    match key {
        KEYS_ROW => ("^k", key.to_string()),
        BOUNCE_ROW => ("trk", "b on the tracks pane".to_string()),
        CHOP_ROW => ("trk", "C on a clip".to_string()),
        _ => (space_key(key), format!("space {}", space_key(key))),
    }
}

/// How text is selected while the mouse is on: the key a terminal wants
/// held while dragging — Option in iTerm2 (fn in Terminal), Shift almost
/// everywhere else. A macro so the words can be joined into constants.
#[cfg(target_os = "macos")]
#[macro_export]
macro_rules! select_drag {
    () => {
        "Option+drag"
    };
}
#[cfg(not(target_os = "macos"))]
#[macro_export]
macro_rules! select_drag {
    () => {
        "Shift+drag"
    };
}

/// Space menu action entries: (key, label, description), in the groups of
/// [`SPACE_GROUPS`]. The sheet shows as much of a description as its
/// column holds, so each one leads with the few words that matter; the
/// sentence row under the sheet says the whole of it.
pub const SPACE_ACTIONS: &[(&str, &str, &str)] = &[
    // PLAY
    ("spc+p", "play/pause","start or pause the song · space again does too"),
    ("spc+0", "stop",      "stop, back to bar 1"),
    ("spc+r", "record",    "arm global recording: armed tracks record"),
    ("spc+K", "keep",      "keep what you just played, as a clip"),
    ("spc+l", "loop",      "edit the loop brace: h/l and H/L move its edges, Enter turns it on, Esc leaves"),
    ("spc+m", "metronome", "the click on or off"),
    ("spc+C", "count-in",  "bars of click before recording: off, 1, 2, 4"),
    ("spc+|", "punch",     "record inside the loop brace only, bars of pre-roll: off, 1, 2, 0"),
    ("spc+!", "panic",     "silence everything at once"),
    // SONG
    ("spc+a", "add track", "instrument, drums, audio or plugin, after this track"),
    ("spc+s", "save",      "save the project under a name"),
    ("spc+o", "open",      "a project, or a .mid as a new song"),
    ("spc+i", "import",    "a .wav or .mp3 as a clip, or a .mid's tracks"),
    ("spc+b", "export",    "the song as a wav, mp3 or midi file"),
    ("spc+u", "versions",  "saved versions: go back to one"),
    ("spc+z", "history",   "undo history: go back to any step"),
    // EDIT
    ("spc+d", "delete",    "the selected track or clip, after asking"),
    ("spc+e", "edit mode", "note by note in the piano roll"),
    ("spc+q", "quantize",  "snap notes to the grid: strength, swing, ends"),
    ("spc+;", "groove",    "swing the roll's clip as it plays, notes left put"),
    ("spc+\"", "pattern",  "type a rhythm as a clip: bd*2 [~ sn] hh*4, c3 <e3 g3>"),
    ("spc+w", "presets",   "save and load sounds for this instrument"),
    ("spc+F", "favourites","every starred sound of every synth · * stars"),
    ("spc+L", "library",   "search every sound: patches, presets, kits, effects"),
    (BOUNCE_ROW, "bounce", "this track to audio on a new track, it muted · Enter here"),
    (CHOP_ROW, "auto chop","the clip at hand cut onto a new sampler's keys · Enter here"),
    ("spc+t", "ruler",     "sections, tempo, signatures and chords"),
    ("spc+#", "snap",      "clips snap to the grid and edges, or move freely"),
    ("spc+`", "grid",      "the grid clips snap to: auto, a note, a triplet"),
    ("spc+?", "actions",   "the right-click menu for the clip or track you're on"),
    ("spc+R", "re-enable", "overridden automation lanes play again"),
    ("spc+A", "write",     "knob moves record into automation while the song plays"),
    ("spc+W", "write mode","writing automation: touch, or latch to stop"),
    // GO TO
    ("spc+1", "transport", "the transport: tempo, key, record, loop, click"),
    ("spc+2", "tracks",    "the tracks and their clips"),
    ("spc+3", "clip view", "the open clip: piano roll, instrument, effects"),
    ("spc+4", "mixer",     "every strip side by side: EQ, sends, pan, faders, meters"),
    ("spc+f", "fingers",   "the practice room: technique drills"),
    ("spc+x", "playground","circles to launch, two decks to mix"),
    ("spc+=", "scope",     "the mix as a vectorscope and a spectrum"),
    // SETUP
    ("spc+g", "audio",     "input, latency, tone, midi clock"),
    ("spc+c", "midi map",  "what your controller's knobs do"),
    ("spc+v", "vibe",      "the next colour theme"),
    ("spc+*", "motion",    "sparks and glow while playing: off, calm, full"),
    ("spc+M", "mouse",     concat!("clicks on or off · ", crate::select_drag!(), " still selects text")),
    (KEYS_ROW, "keys",     "play the computer keyboard"),
    ("spc+h", "help",      "help topics, a card each"),
];

/// The sheet's groups, in order: a name and how many rows of
/// [`SPACE_ACTIONS`] it holds, taken in turn.
pub const SPACE_GROUPS: &[(&str, usize)] = &[("PLAY", 9),("SONG", 7), ("EDIT", 17), ("GO TO", 7), ("SETUP", 7)];

/// The menu letter of an action row — `p`, `K`, `!` — or its whole key
/// when it is not Space and a letter (`ctrl+k`).
#[must_use]
pub fn space_key(key: &'static str) -> &'static str {
    key.strip_prefix("spc+").unwrap_or(key)
}
