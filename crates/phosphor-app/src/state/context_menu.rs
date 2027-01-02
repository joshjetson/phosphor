//! The right-click menu: what can be done with the thing under the
//! pointer, each item with the key that does the same.
//!
//! A right-click on a clip, on several selected clips, on an empty stretch
//! of lane, on a track's header or on the bar numbers opens a small menu
//! there, as every arranger has one — and `?` opens the same menu for
//! whatever the keys' cursor is on, so a player at the keyboard has it
//! too. Nothing in it is new: each item is a key the lanes (or the ruler)
//! already have, and choosing it runs that key's own function, so its
//! rules, its questions and its undo step come along. The menu names the
//! key beside each item; it is how the keys are learned.
//!
//! Its grid item opens a second list over it — the lanes' grids, the one
//! in use marked — which `` ` `` steps through from the keys.
//!
//! On an instrument panel, a right-click on the patch control (or the bank
//! row over it, or a bank knob) opens the program menu: the banks and the
//! patches, as `H`/`L` and `h`/`l` step them.
//!
//! The tables below are the one list of what each menu holds. The help
//! card, `controls.json` and `docs/editing.md` are kept in step with them by a
//! test (see the front end's `test_context_menu`).
//!
//! Where the player is looking, not part of the song: never saved, never
//! on the undo stack.

use super::LoopStep;

/// What an item does — each one a key's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Cut,
    Copy,
    PasteAfter,
    Duplicate,
    /// The clips selected joined into one, as `g` joins them.
    Join,
    /// The clip joined with the one after it, as `g` on the held clip.
    JoinNext,
    /// The clip chopped across a sampler's keys, as `C` on it.
    Chop,
    /// The clip's pattern opened to type in, as `"` on it.
    Pattern,
    /// A group's own: taken away (it asks), and folded, as `G` and `f` on
    /// its row.
    Ungroup,
    Fold,
    LinkedCopy,
    SplitHere,
    SplitAtPlayhead,
    Loop,
    Unlink,
    /// An audio clip's fades mode, as `f` on the held clip opens it.
    Fades,
    /// A fade to the playhead, as `F` on the held clip makes it.
    FadeToPlayhead,
    Open,
    Snap,
    /// The grid list, opened over the menu.
    Grid,
    /// One grid of that list: `None` is auto.
    SetGrid(Option<LoopStep>),
    Delete,
    PasteHere,
    NewClip,
    Rename,
    DuplicateTrack,
    Mute,
    Solo,
    Arm,
    Freeze,
    /// The track to audio on a new track under it, as `b` on its row.
    Bounce,
    /// The track replaced by its audio, as `B` (it asks).
    BounceInPlace,
    Group,
    /// A strip's effects: its rack in the clip view, as Space 3 opens it.
    Effects,
    /// A new return under the others, as `a` on a return's row adds one.
    AddReturn,
    /// A return's pre/post switch, as Enter on its `pst` cell throws it.
    PreFader,
    /// The master's mono check, as Enter on its `mono` cell throws it.
    Mono,
    /// The mixer's: the control right-clicked back to its default, as
    /// Backspace.
    ResetControl,
    /// The strip's EQ in or out, as `e` in the mixer.
    EqIn,
    /// The strip's low cut, as Enter on its `LC`.
    LowCut,
    /// The strip's EQ copied, and pasted on this strip, as `y` and `p`.
    CopyEq,
    PasteEq,
    /// The mixer, from the master's menu, as Space 4 opens it.
    OpenMixer,
    /// The ruler's: the brace on the bar right-clicked, switched on, its
    /// editor focused as Space L focuses it.
    LoopBar,
    /// A section starting at the bar right-clicked, as `a` on the ruler's
    /// sections row adds one.
    AddSection,
    /// The song's end mark at the bar right-clicked, as `e` there sets it.
    SongEnd,
    /// The section lifted with `y`, stamped at the place right-clicked:
    /// the brace moved there, its editor on it, and `p` pressed.
    PasteSection,
    /// A key of the loop editor's, pressed with the editor on the brace
    /// right-clicked — `\n` for Enter.
    LoopKey(char),
    /// A key of the ruler's row right-clicked, pressed with the ruler's
    /// cursor on that row at the bar right-clicked.
    RulerKey(char),
    /// A key of the take lanes, pressed with their cursor on the take and
    /// at the tick right-clicked — `\n` for Enter.
    TakeKey(char),
    /// A program control's: the bank after or before, as `L`/`H` on it.
    NextBank,
    PrevBank,
    /// The program after or before in its bank, as `l`/`h` on it.
    NextPatch,
    PrevPatch,
    /// A bank by its name, typed into the bank row as a double click asks.
    PickBank,
    /// One of the sound keys every instrument's panel answers — the
    /// presets, save, the star, the favourites — pressed on that panel.
    SoundKey(char),
    /// The piano roll's overview strip's: its navigation keys.
    ZoomIn,
    ZoomOut,
    WholeClip,
    GoToBar,
    GoToPlayhead,
    PrevClip,
    NextClip,
    /// The piano roll's notes menu: a key of the roll, pressed there.
    NoteKey(char),
    /// A note tool's card.
    NoteCard(super::note_card::Card),
    /// A note tool with no settings, run at once.
    NoteTool(super::note_card::Direct),
    /// A key of the effects rack, pressed with its cursor on the slot
    /// right-clicked — `\n` for Enter.
    RackKey(char),
    /// A key of the open device's panel or face, pressed with the control
    /// right-clicked picked.
    PanelKey(char),
    /// The control right-clicked, a value typed into it, as its double
    /// click asks.
    TypeValue,
    /// A key of an automation lane, pressed with the lane's cursor at the
    /// place right-clicked — `\u{8}` for Backspace.
    LaneKey(char),
}

/// One line of a menu: an item, or the rule between two groups of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Item { action: MenuAction, label: &'static str, key: &'static str },
    Rule,
}

const fn item(action: MenuAction, label: &'static str, key: &'static str) -> Line {
    Line::Item { action, label, key }
}

use MenuAction as A;

/// A clip's menu.
pub const CLIP: &[Line] = &[
    item(A::Cut, "cut", "^X"),
    item(A::Copy, "copy", "y"),
    item(A::PasteAfter, "paste after", "p"),
    item(A::Duplicate, "duplicate", "d"),
    item(A::LinkedCopy, "linked copy", "D"),
    Line::Rule,
    item(A::SplitHere, "split here", "t"),
    item(A::SplitAtPlayhead, "split at playhead", "S"),
    item(A::JoinNext, "join with next", "g"),
    Line::Rule,
    item(A::Loop, "loop", "o"),
    item(A::Unlink, "unlink", "c"),
    item(A::Fades, "fades", "f"),
    item(A::FadeToPlayhead, "fade to playhead", "F"),
    item(A::Chop, "chop to sampler\u{2026}", "C"),
    item(A::Pattern, "pattern\u{2026}", "\""),
    Line::Rule,
    item(A::Open, "open in clip view", "spc 3"),
    Line::Rule,
    item(A::Snap, "snap", "#"),
    item(A::Grid, "grid", "`"),
    Line::Rule,
    item(A::Delete, "delete\u{2026}", "spc d"),
];

/// The menu of several selected clips.
pub const CLIPS: &[Line] = &[
    item(A::Cut, "cut", "^X"),
    item(A::Copy, "copy", "y"),
    item(A::Duplicate, "duplicate", "d"),
    item(A::Join, "join clips", "g"),
    Line::Rule,
    item(A::Snap, "snap", "#"),
    item(A::Grid, "grid", "`"),
    Line::Rule,
    item(A::Delete, "delete clips\u{2026}", "spc d"),
];

/// An empty stretch of lane's menu.
pub const LANE: &[Line] = &[
    item(A::PasteHere, "paste here", "p"),
    item(A::NewClip, "new clip here", "dbl-click"),
    Line::Rule,
    item(A::Snap, "snap", "#"),
    item(A::Grid, "grid", "`"),
];

/// The grid list the grid item opens, in the order of
/// [`super::lane_grid::LANE_GRIDS`] — a test keeps the two the same. Its
/// lines are chosen by the cursor; `` ` `` steps through them on the lanes.
pub const GRID: &[Line] = &[
    item(A::SetGrid(None), "auto", ""),
    item(A::SetGrid(Some(LoopStep::Bar)), "bar", ""),
    item(A::SetGrid(Some(LoopStep::Half)), "1/2", ""),
    item(A::SetGrid(Some(LoopStep::Beat)), "beat", ""),
    item(A::SetGrid(Some(LoopStep::Eighth)), "1/8", ""),
    item(A::SetGrid(Some(LoopStep::Sixteenth)), "1/16", ""),
    item(A::SetGrid(Some(LoopStep::ThirtySecond)), "1/32", ""),
    item(A::SetGrid(Some(LoopStep::QuarterT)), "1/4T", ""),
    item(A::SetGrid(Some(LoopStep::EighthT)), "1/8T", ""),
    item(A::SetGrid(Some(LoopStep::SixteenthT)), "1/16T", ""),
];

/// A track header's menu.
pub const TRACK: &[Line] = &[
    item(A::Rename, "rename", "n"),
    item(A::DuplicateTrack, "duplicate track", "D"),
    Line::Rule,
    item(A::Mute, "mute", "m"),
    item(A::Solo, "solo", "s"),
    item(A::Arm, "arm", "r"),
    Line::Rule,
    item(A::Freeze, "freeze", "F"),
    item(A::Bounce, "bounce to audio", "b"),
    item(A::BounceInPlace, "bounce in place\u{2026}", "B"),
    item(A::Group, "group", "g"),
    item(A::Ungroup, "ungroup\u{2026}", "G"),
    item(A::Fold, "fold", "f"),
    item(A::Effects, "effects", "fx"),
    Line::Rule,
    item(A::Delete, "delete track\u{2026}", "spc d"),
];

/// A return's menu. No arm, freeze or group: a return records nothing,
/// holds no clips and plays into the master, not a group.
pub const RETURN: &[Line] = &[
    item(A::Rename, "rename", "n"),
    item(A::Effects, "effects", "fx"),
    Line::Rule,
    item(A::Mute, "mute", "m"),
    item(A::PreFader, "pre-fader sends", "pst"),
    Line::Rule,
    item(A::AddReturn, "add return", "a"),
    item(A::Delete, "delete return\u{2026}", "spc d"),
];

/// The master's menu.
pub const MASTER: &[Line] = &[
    item(A::Effects, "effects", "fx"),
    Line::Rule,
    item(A::Mute, "mute", "m"),
    item(A::Mono, "mono check", "mono"),
    Line::Rule,
    item(A::AddReturn, "add return", "a"),
    item(A::OpenMixer, "open the mixer", "spc 4"),
];

/// A strip's menu in the mixer (Space 4), about the control right-clicked.
pub const MIXER: &[Line] = &[
    item(A::ResetControl, "back to default", "\u{232b}"),
    Line::Rule,
    item(A::EqIn, "eq in or out", "e"),
    item(A::LowCut, "low cut", "LC"),
    item(A::CopyEq, "copy eq", "y"),
    item(A::PasteEq, "paste eq", "p"),
    Line::Rule,
    item(A::Mute, "mute", "m"),
    item(A::Solo, "solo", "s"),
    item(A::Arm, "arm", "r"),
    Line::Rule,
    item(A::Rename, "rename", "n"),
    item(A::Effects, "effects", "fx"),
];

/// The bar numbers' menu, about the bar right-clicked. The section and
/// the end mark are the ruler's own keys on its sections row (Space T).
pub const RULER: &[Line] = &[
    item(A::LoopBar, "loop this bar", "spc l"),
    item(A::PasteSection, "paste section here", "p"),
    item(A::AddSection, "add section here", "a"),
    item(A::SongEnd, "song ends here", "e"),
    Line::Rule,
    item(A::Snap, "snap", "#"),
    item(A::Grid, "grid", "`"),
];

/// The loop brace's menu, on the bar numbers: the loop editor's keys, for
/// the music of every track between its markers.
pub const BRACE: &[Line] = &[
    item(A::LoopKey('y'), "copy section", "y"),
    item(A::LoopKey('x'), "cut section", "x"),
    item(A::LoopKey('p'), "paste here", "p"),
    item(A::LoopKey('P'), "paste layered", "P"),
    item(A::LoopKey('D'), "duplicate after", "D"),
    Line::Rule,
    item(A::LoopKey('\n'), "loop", "enter"),
    item(A::LoopKey('c'), "brace on clip", "c"),
    item(A::LoopKey('a'), "whole song", "a"),
    item(A::LoopKey('z'), "zoom to brace", "z"),
    item(A::LoopKey('g'), "marker grid", "g"),
];

/// The ruler strip's tempo row's menu, about the bar right-clicked: the
/// row's own keys there.
pub const TEMPO_ROW: &[Line] = &[
    item(A::RulerKey('a'), "tempo here\u{2026}", "a"),
    item(A::RulerKey('r'), "ramp to the next", "r"),
    Line::Rule,
    item(A::RulerKey('d'), "delete change\u{2026}", "d"),
];

/// The time signature row's menu.
pub const SIGNATURE_ROW: &[Line] = &[
    item(A::RulerKey('a'), "time sig here\u{2026}", "a"),
    Line::Rule,
    item(A::RulerKey('d'), "delete change\u{2026}", "d"),
];

/// The chord row's menu.
pub const CHORD_ROW: &[Line] = &[
    item(A::RulerKey('a'), "chord here\u{2026}", "a"),
    item(A::RulerKey('P'), "progression\u{2026}", "P"),
    item(A::RulerKey('f'), "track follows chords", "f"),
    Line::Rule,
    item(A::RulerKey('d'), "delete chord\u{2026}", "d"),
];

/// A program control's menu — the patch knob, the bank row over it, a
/// bank knob — on an instrument panel: its banks and its patches, the
/// steps its keys take.
pub const PROGRAM: &[Line] = &[
    item(A::NextBank, "next bank", "L"),
    item(A::PrevBank, "previous bank", "H"),
    Line::Rule,
    item(A::NextPatch, "next patch in bank", "l"),
    item(A::PrevPatch, "previous patch in bank", "h"),
    Line::Rule,
    item(A::PickBank, "pick bank\u{2026}", "dbl-click"),
    Line::Rule,
    item(A::SoundKey('w'), "presets\u{2026}", "w"),
    item(A::SoundKey('W'), "save as preset\u{2026}", "W"),
    item(A::SoundKey('*'), "favourite on/off", "*"),
];

/// The piano roll's overview strip's menu: getting about the clip, and
/// to the track's other clips, each item the roll's own key.
pub const ROLL: &[Line] = &[
    item(A::ZoomIn, "zoom in", "z"),
    item(A::ZoomOut, "zoom out", "Z"),
    item(A::WholeClip, "whole clip or highlight", "w"),
    Line::Rule,
    item(A::GoToBar, "go to bar\u{2026}", "G"),
    item(A::GoToPlayhead, "go to playhead", "g"),
    Line::Rule,
    item(A::PrevClip, "previous clip", "("),
    item(A::NextClip, "next clip", ")"),
];

/// A take's row in a comp's take lanes: the take lanes' own keys, about
/// the take and the tick right-clicked.
pub const TAKE: &[Line] = &[
    item(A::TakeKey('w'), "this take whole", "w"),
    item(A::TakeKey('\n'), "swipe from here", "enter"),
    item(A::TakeKey('t'), "this take over the brace", "t"),
    Line::Rule,
    item(A::TakeKey('s'), "hear it alone", "s"),
    item(A::TakeKey('c'), "print the comp", "c"),
    Line::Rule,
    item(A::TakeKey('d'), "delete take\u{2026}", "d"),
];

/// The piano roll's notes menu — `?` in the roll, or a right-click on its
/// empty grid: every note tool, the ones with a key by their key, about
/// the highlight (or the edit-mode selection), or the whole clip.
pub const NOTES: &[Line] = &[
    item(A::NoteKey('Q'), "quantize", "Q"),
    item(A::NoteCard(Card::Quantize), "quantize\u{2026}", "spc q"),
    item(A::NoteTool(Direct::PlayedBack), "played timing back", ""),
    item(A::NoteCard(Card::Groove), "groove\u{2026}", ";"),
    Line::Rule,
    item(A::NoteKey('}'), "octave up", "}"),
    item(A::NoteKey('{'), "octave down", "{"),
    item(A::NoteKey('F'), "fit to scale", "F"),
    item(A::NoteCard(Card::Invert), "invert\u{2026}", ""),
    Line::Rule,
    item(A::NoteKey('D'), "duplicate", "D"),
    item(A::NoteKey('t'), "chop", "t"),
    item(A::NoteTool(Direct::Glue), "glue", ""),
    item(A::NoteKey('E'), "legato", "E"),
    item(A::NoteTool(Direct::Reverse), "reverse", ""),
    item(A::NoteCard(Card::Strum), "strum\u{2026}", ""),
    item(A::NoteCard(Card::Overlaps), "overlaps\u{2026}", ""),
    Line::Rule,
    item(A::NoteCard(Card::Humanize), "humanize\u{2026}", ""),
    item(A::NoteCard(Card::Velocity), "velocity\u{2026}", ""),
    item(A::NoteCard(Card::SelectBy), "select by\u{2026}", ""),
];

use super::note_card::{Card, Direct};

/// A slot's menu in a track's effects rack: the rack's own keys, about the
/// slot right-clicked.
pub const EFFECT: &[Line] = &[
    item(A::RackKey('\n'), "open", "enter"),
    item(A::RackKey('b'), "bypass", "b"),
    Line::Rule,
    item(A::RackKey('w'), "presets\u{2026}", "w"),
    item(A::RackKey('W'), "save as preset\u{2026}", "W"),
    item(A::RackKey('*'), "favourite on/off", "*"),
    Line::Rule,
    item(A::RackKey('['), "move earlier", "["),
    item(A::RackKey(']'), "move later", "]"),
    item(A::RackKey('y'), "copy", "y"),
    item(A::RackKey('p'), "paste after", "p"),
    Line::Rule,
    item(A::RackKey('d'), "delete\u{2026}", "d"),
];

/// A control's menu on an open effect — a knob, a number, a handle on its
/// picture: the control's own, then the effect's.
pub const PANEL: &[Line] = &[
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    item(A::PanelKey('~'), "lfo on it", "~"),
    Line::Rule,
    item(A::PanelKey('w'), "presets\u{2026}", "w"),
    item(A::PanelKey('W'), "save as preset\u{2026}", "W"),
    item(A::PanelKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('b'), "bypass", "b"),
    item(A::PanelKey('i'), "signal view", "i"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// An EQ band's menu — its dot, its chip, a number of its: the band's own,
/// then the effect's.
pub const BAND: &[Line] = &[
    item(A::PanelKey('o'), "band on/off", "o"),
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    Line::Rule,
    item(A::PanelKey('w'), "presets\u{2026}", "w"),
    item(A::PanelKey('W'), "save as preset\u{2026}", "W"),
    item(A::PanelKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('b'), "bypass", "b"),
    item(A::PanelKey('i'), "signal view", "i"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// A control's menu on an instrument's panel or face — a knob, a row, a
/// handle on a picture: the control's own, then the instrument's sound.
pub const INSTRUMENT: &[Line] = &[
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    item(A::PanelKey('~'), "lfo on it", "~"),
    Line::Rule,
    item(A::SoundKey('w'), "presets\u{2026}", "w"),
    item(A::SoundKey('W'), "save as preset\u{2026}", "W"),
    item(A::SoundKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// An automation lane's menu, about the place right-clicked: the lane's
/// own keys there.
pub const AUTOMATION: &[Line] = &[
    item(A::LaneKey('a'), "add a point here", "a"),
    item(A::LaneKey(','), "bend down", ","),
    item(A::LaneKey('.'), "bend up", "."),
    item(A::LaneKey('|'), "hold to the next", "|"),
    Line::Rule,
    item(A::LaneKey('y'), "copy points", "y"),
    item(A::LaneKey('p'), "paste points", "p"),
    Line::Rule,
    item(A::LaneKey('c'), "pick the control\u{2026}", "c"),
    item(A::LaneKey('['), "lane before", "["),
    item(A::LaneKey(']'), "lane after", "]"),
    item(A::LaneKey('\u{8}'), "play it again", "\u{232b}"),
    Line::Rule,
    item(A::LaneKey('D'), "clear the lane\u{2026}", "D"),
];

/// Every menu, for the help card and the tests to read.
pub const ALL: [&[Line]; 21] = [
    CLIP,
    CLIPS,
    LANE,
    TRACK,
    RETURN,
    MASTER,
    MIXER,
    RULER,
    BRACE,
    TEMPO_ROW,
    SIGNATURE_ROW,
    CHORD_ROW,
    PROGRAM,
    ROLL,
    TAKE,
    NOTES,
    EFFECT,
    PANEL,
    BAND,
    INSTRUMENT,
    AUTOMATION,
];

/// Which menu: what was right-clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Clip,
    Clips,
    Lane,
    Track,
    /// A return's header.
    Return,
    /// The master's header.
    Master,
    /// A strip in the mixer.
    Mixer,
    /// The bar numbers over the lanes, and the strip's sections row.
    Ruler,
    /// The loop brace on the bar numbers.
    Brace,
    /// The rows of the ruler's strip (Space+T) under the sections.
    TempoRow,
    SignatureRow,
    ChordRow,
    /// The grid list, opened from the grid item or Space `` ` ``.
    Grid,
    /// A program control on an instrument panel.
    Program,
    /// The piano roll's overview strip.
    Roll,
    /// A take's row in a comp's take lanes.
    Take,
    /// The piano roll's notes.
    Notes,
    /// A slot in a track's effects rack.
    Effect,
    /// A control on an open effect.
    Panel,
    /// An EQ band.
    Band,
    /// A control on an instrument's panel or face.
    Instrument,
    /// An automation lane.
    Automation,
}

impl Scope {
    /// The lines of this menu.
    #[must_use]
    pub fn lines(self) -> &'static [Line] {
        match self {
            Self::Clip => CLIP,
            Self::Clips => CLIPS,
            Self::Lane => LANE,
            Self::Track => TRACK,
            Self::Return => RETURN,
            Self::Master => MASTER,
            Self::Mixer => MIXER,
            Self::Ruler => RULER,
            Self::Brace => BRACE,
            Self::TempoRow => TEMPO_ROW,
            Self::SignatureRow => SIGNATURE_ROW,
            Self::ChordRow => CHORD_ROW,
            Self::Grid => GRID,
            Self::Program => PROGRAM,
            Self::Roll => ROLL,
            Self::Take => TAKE,
            Self::Notes => NOTES,
            Self::Effect => EFFECT,
            Self::Panel => PANEL,
            Self::Band => BAND,
            Self::Instrument => INSTRUMENT,
            Self::Automation => AUTOMATION,
        }
    }
}

/// How an item stands as the menu opens: `dim` when its key would refuse
/// there — nothing to paste, a clip that is not linked — so the cursor
/// passes it by; chosen all the same, its key runs and says why in its own
/// words. And how it stands now, said after its name: a switch's "on" or
/// "off", the grid it is set to, the mark on the grid in use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    pub dim: bool,
    pub state: Option<&'static str>,
}

/// The menu while it is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenu {
    pub scope: Scope,
    /// What it is about, on its top edge: "clip 4", "3 clips", a track.
    pub title: String,
    /// The track it is about, the clip by name (its track's mixer id and
    /// its start, which a take landing meanwhile cannot make name another)
    /// and the song tick under the pointer, for the items that act there.
    pub track: usize,
    pub clip: Option<(usize, i64)>,
    pub tick: Option<i64>,
    /// On the bar numbers, the grid line the pointer was at — where
    /// "paste section here" stamps — while `tick` is the bar's start.
    pub place: Option<i64>,
    /// The screen cell it opened from.
    pub at: (u16, u16),
    /// Each line's standing, in the order of `scope.lines()`.
    pub standing: Vec<Standing>,
    /// The line the cursor is on: always an item.
    pub cursor: usize,
}

impl ContextMenu {
    /// The menu `scope` from `at`, its cursor on the first item that can
    /// run — or the first item, when none can.
    #[must_use]
    pub fn new(scope: Scope, title: String, track: usize, at: (u16, u16), standing: Vec<Standing>) -> Self {
        let mut menu = Self { scope, title, track, clip: None, tick: None, place: None, at, standing, cursor: 0 };
        menu.cursor = (0..menu.lines().len()).find(|&i| menu.runs(i)).or_else(|| menu.first_item()).unwrap_or(0);
        menu
    }

    #[must_use]
    pub fn lines(&self) -> &'static [Line] {
        self.scope.lines()
    }

    fn first_item(&self) -> Option<usize> {
        self.lines().iter().position(|l| matches!(l, Line::Item { .. }))
    }

    /// Whether line `i` is an item the cursor stops on: not a rule, not dim.
    #[must_use]
    pub fn runs(&self, i: usize) -> bool {
        matches!(self.lines().get(i), Some(Line::Item { .. })) && self.standing.get(i).is_none_or(|s| !s.dim)
    }

    /// The cursor to the next item that can run, `down` or up, stopping
    /// at the last one.
    pub fn step(&mut self, down: bool) {
        let n = self.lines().len();
        let mut i = self.cursor;
        loop {
            i = match (down, i) {
                (true, i) if i + 1 < n => i + 1,
                (false, i) if i > 0 => i - 1,
                _ => return,
            };
            if self.runs(i) {
                self.cursor = i;
                return;
            }
        }
    }

    /// The cursor onto line `i`, if it is an item that can run — as the
    /// pointer resting on it puts it.
    pub fn point(&mut self, i: usize) {
        if self.runs(i) {
            self.cursor = i;
        }
    }

    /// What the item at line `i` does — `None` on a rule.
    #[must_use]
    pub fn item(&self, i: usize) -> Option<MenuAction> {
        match self.lines().get(i)? {
            Line::Item { action, .. } => Some(*action),
            Line::Rule => None,
        }
    }

    /// The line whose key is the one letter `c` — the menu runs it, as the
    /// Space sheet runs a row by its letter.
    #[must_use]
    pub fn by_letter(&self, c: char) -> Option<usize> {
        self.lines().iter().position(|l| match l {
            Line::Item { key, .. } => {
                let mut chars = key.chars();
                chars.next() == Some(c) && chars.next().is_none()
            }
            Line::Rule => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(scope: Scope, greyed: &[usize]) -> ContextMenu {
        let standing = (0..scope.lines().len())
            .map(|i| Standing { dim: greyed.contains(&i), state: None })
            .collect();
        ContextMenu::new(scope, String::new(), 0, (0, 0), standing)
    }

    #[test]
    fn the_cursor_walks_the_items_that_run_and_passes_rules_and_dim_ones() {
        let mut m = menu(Scope::Clip, &[0]);
        assert_eq!(m.cursor, 1, "cut is dim, so the menu opens on copy");
        m.step(false);
        assert_eq!(m.cursor, 1, "nothing above copy runs");
        for _ in 0..4 {
            m.step(true);
        }
        assert_eq!(m.cursor, 6, "the rule after linked copy is passed over");
        for _ in 0..20 {
            m.step(true);
        }
        assert_eq!(m.item(m.cursor), Some(MenuAction::Delete), "the walk stops at the last item");
    }

    #[test]
    fn a_letter_finds_its_item_and_a_word_key_is_never_a_letter() {
        let m = menu(Scope::Clip, &[]);
        assert_eq!(m.by_letter('y').and_then(|i| m.item(i)), Some(MenuAction::Copy));
        assert_eq!(m.by_letter('D').and_then(|i| m.item(i)), Some(MenuAction::LinkedCopy));
        assert_eq!(m.by_letter('#').and_then(|i| m.item(i)), Some(MenuAction::Snap));
        assert_eq!(m.by_letter('j'), None);
        let track = menu(Scope::Track, &[]);
        assert_eq!(track.by_letter('D').and_then(|i| track.item(i)), Some(MenuAction::DuplicateTrack));
    }

    #[test]
    fn the_grid_list_is_the_lanes_grids_in_their_order_and_words() {
        let grids = super::super::lane_grid::LANE_GRIDS;
        assert_eq!(GRID.len(), grids.len());
        for (line, grid) in GRID.iter().zip(grids) {
            assert_eq!(*line, item(A::SetGrid(grid), super::super::lane_grid::grid_words(grid), ""));
        }
    }

    #[test]
    fn every_menu_holds_each_letter_once() {
        for lines in ALL {
            // An item with no key of its own (the notes menu's tools with
            // settings) is the menu's alone, and may be one of several.
            let keys: Vec<&str> = lines.iter().filter_map(|l| match l { Line::Item { key, .. } => Some(*key), Line::Rule => None }).filter(|k| !k.is_empty()).collect();
            for (i, k) in keys.iter().enumerate() {
                assert!(!keys[i + 1..].contains(k), "{k} twice in one menu");
            }
        }
    }
}
