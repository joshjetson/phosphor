//! Where a click lands: the frame's hit map.
//!
//! A click never has logic of its own. While the screen is drawn, each
//! renderer that draws something clickable says where it put it and what
//! it is — a [`Target`] — and a click is looked up here and answered by
//! the same functions the keys call (see `app::mouse`). Drawing and the
//! map can never disagree about where a thing is, because they are the
//! same pass.
//!
//! Draw order is z order: what is drawn later lies on top, and an overlay
//! lays a cover over what it hides before it registers its own rows, so a
//! click can never reach through a menu to the song behind it.
//!
//! The map is one list kept by the app and cleared each frame, so after
//! the first few frames registering allocates nothing.

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use phosphor_midi::note::note_name;

use crate::state::{ClipTab, FxPanelTab, NavState, Pane, SeqBand, SpaceAction, TrackElement, TransportElement};

/// A tab of the clip view: the effect panel's on the left, the clip's on
/// the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewTab {
    Side(FxPanelTab),
    Main(ClipTab),
}

/// What is under the pointer. Each is something a key already does; the
/// mouse module answers each with that key's own functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// What a question or a panel hides: a click there does nothing.
    Cover,
    /// What a menu hides: a click there backs out, as Esc does.
    Dismiss,
    /// A sheet of text the wheel reads through, as j/k do.
    Sheet,
    /// The LFO shape editor's plot: a click picks a point up or adds one,
    /// a drag moves a point or bends a segment, a right-click deletes.
    CurvePlot,
    /// The table editor's frame: a press draws there, a drag draws on.
    TablePlot,
    /// A key from the hint bar, pressed as typed.
    Key(KeyCode, KeyModifiers),
    /// A button the top bar draws for a key — `menu` for Space, `undo`
    /// for u, `redo` for Ctrl+R — pressed through the keys' own door, so
    /// it is never a note of the computer keyboard.
    Press(KeyCode, KeyModifiers),
    /// A Space menu action drawn as a button where it is wanted — `+ add`
    /// over the track headers — run as Space and its letter run it.
    Action(SpaceAction),
    /// A pane, focused as Space and its number focus it.
    Pane(Pane),
    /// A clip-view tab, reached the way Tab reaches it.
    Tab(ViewTab),
    /// A cell of the transport.
    Transport(TransportElement),
    /// The play state: Space Space.
    PlayStop,
    /// A cell of a track's row, by track index: its name, a header
    /// switch, or one of its clips.
    Track(usize, TrackElement),
    /// Row `n` of the Space menu's open list — actions, search hits or help
    /// topics — as j/k to it and Enter.
    MenuRow(usize),
    /// Line `n` of the right-click menu: the pointer on it puts the menu's
    /// cursor there, a click runs it as Enter does.
    ContextRow(usize),
    /// Line `n` of the sidechain source picker: the pointer on it puts the
    /// picker's cursor there, a click chooses it as Enter does.
    SideRow(usize),
    /// Line `n` of an automation lane's control picker, as `SideRow`.
    PickRow(usize),
    /// A row of the piano roll's grid as drawn: its pitch, the column at
    /// its left edge and how many columns its width holds (see
    /// `RollWindow`). The map hands out the cell under the pointer instead
    /// — see [`Target::RollCell`].
    RollRow { pitch: u8, first: u16, cols: u16 },
    /// A cell of the piano roll's grid: the column and the pitch the roll's
    /// cursor walks to with h/l and j/k.
    RollCell { col: u16, pitch: u8 },
    /// A note of the open clip, by its place in the clip's notes: its
    /// middle, which a drag moves.
    Note(usize),
    /// A note's first cell, the start a drag trims — on a note wide enough
    /// to keep a middle to move it by. See `ui::piano_roll::note_handles`.
    NoteStart(usize),
    /// A note's last cells, the end a drag stretches — or, on a note too
    /// short to spare one, the empty cell just after it.
    NoteEnd(usize),
    /// A row of the lane under the notes as drawn: the column at its left
    /// edge, how many columns its width holds, and the value a click on
    /// the row sets. The map hands out the cell — see [`Target::LaneCell`].
    LaneRow { first: u16, cols: u16, value: u8 },
    /// A cell of the lane under the notes: the column the lane's h and l
    /// walk to, and the value a click there sets.
    LaneCell { col: u16, value: u8 },
    /// The overview strip over the roll: the whole clip, the window shown
    /// boxed on it. A click centres the window there, a drag carries the
    /// box, a drag on its end zooms, the wheel zooms — see `roll_nav`.
    Overview,
    /// The ◀ or ▶ beside the clip's number over the roll: the track's
    /// clip before (`false`) or after (`true`), as `(` and `)` — from
    /// wherever the keys are.
    RollClip(bool),
    /// A key of a drawn keyboard, by the room it is in and its pitch.
    PianoKey(KeyRoom, u8),
    /// A triangle of the Tonnetz's lattice, by its chord (a triad index):
    /// pressed, it plays that chord as the keys under the split would.
    Triangle(u8),
    /// A triangle of the Tonnetz's pad grid, by the notes its three pads
    /// send: pressed, it plays them as the pads would.
    PadTriangle([u8; 3]),
    /// A triangle of the Tonnetz's grid, by the key that plays it:
    /// pressed, it plays that key.
    GridKey(u8),
    /// A step of the step grid: its lane and its step.
    Step(usize, usize),
    /// A lane's name at the left of the step grid.
    SeqLane(usize),
    /// A clip's first or last column on its lane, by track and clip: the
    /// edge a drag trims or stretches.
    ClipEdge(usize, usize, Edge),
    /// A track's automation lane, by the track's index: a click adds a
    /// point on the line, a press on a point picks it up and a drag moves
    /// it, a drag from empty lane draws a ramp, a right-click deletes a
    /// point — each the lane's keys' own edit.
    Envelope(usize),
    /// An automation lane's header, by the track's index: a click puts the
    /// cursor on the lane, as j/k walk there; a double click picks the
    /// control it draws, as `c`.
    EnvelopeHead(usize),
    /// The bar numbers over the lanes. No click of their own — no key puts
    /// the playhead on a bar — but they span the lanes' columns, so a drag
    /// along the lanes reads its ticks off them.
    Ruler,
    /// A row of the ruler's strip (Space+T) across the lanes' columns: a
    /// click puts the cursor on that row at the bar under it, a double
    /// click is `a` there, a right-click is that row's menu.
    Strip(phosphor_app::state::ruler::RulerRow),
    /// The loop brace on the bar numbers: an edge, or the span between.
    Brace(BracePart),
    /// One of the first ten sections' names, by its place in the song —
    /// the ten `'` and a digit reach.
    Section(usize),
    /// The sampler's waveform with its markers under it: the trim strip's
    /// or the chop screen's, the whole recording across the width — so a
    /// column is a stretch of frames, read off where it was drawn. Its
    /// markers drag as h/l and H/L move them.
    Wave,
    /// The master's loudness reading, on its page: a click starts it over,
    /// as Enter there does.
    MasterReading,
    /// A control: a click picks it as j/k would, a drag turns it as h/l
    /// do, a double click types a value into it as Enter does.
    Control(Control),
    /// A cell of one of the organ's drawbars: its control, and the position
    /// a click there pulls it to — the bar's footage pushes it in, the
    /// cells under it are 1 to 8. A drag along the bar pulls it to the cell
    /// under the pointer, as j and k step it.
    Drawbar { param: usize, level: u8 },
    /// The CS-80's ribbon on its face: a press is the reference, a drag
    /// left or right bends from it, letting go springs back.
    Ribbon,
    /// Row `n` of a list: a click walks the cursor there as the arrows do,
    /// a double click chooses it as Enter does.
    Row(List, usize),
    /// Row `n` of a list, then a key on it: a slot's bypass switch (`b`),
    /// a browser row's star (`f`).
    RowKey(List, usize, char),
    /// Page `n` of a face, reached as `[` and `]` reach it.
    Page(usize),
    /// A question's answer, `y` or `n`, pressed as typed.
    Answer(char),
    /// The ✂ beside the bar numbers: razor mode on and off, as `t` on the
    /// lanes — from wherever the keys are.
    Razor,
    /// A place on the playground's screen, each a key's.
    Playground(Spot),
    /// A place in the mixer (Space 4), each a key's — see [`MixHit`].
    Mixer(MixHit),
}

/// The mixer's places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MixHit {
    /// A control on strip `row`: a click picks it as h/l and j/k walk
    /// there (a switch throws, as Enter does), a drag turns it as the held
    /// keys do, a double click puts it back to its default as Backspace.
    Control(usize, phosphor_app::state::mixer_view::MixControl),
    /// A strip's header: the cursor onto that strip, as h/l walk.
    Strip(usize),
    /// A scroll cue: the strips a page on, to the right when true, as H/L.
    Scroll(bool),
    /// The room under the strips: the wheel scrolls them along.
    Room,
}

/// The playground's places, by the key each one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    /// A circle: launched, as Enter launches the one under the cursor.
    Circle(usize),
    /// A circle's name under it: the cursor put there, as h/j/k/l walk.
    Name(usize),
    /// A circle's cue mark: heard in the headphones, as `e`.
    CircleCue(usize),
    /// The circle after the last: `a`.
    Add,
    /// A deck's cue switch: `1` and `2`.
    DeckCue(phosphor_app::playground::decks::Deck),
    /// A deck's stop: `x` on its circle.
    DeckStop(phosphor_app::playground::decks::Deck),
    /// The crossfader: dragged, or clicked to a place, as h/l move it.
    Crossfader,
    /// The automatic mix: `m`.
    Mix,
    /// The launch quantum: `q`.
    Quantum,
    /// The mix's length: `]`.
    MixLength,
    /// Where the cue goes: Space G.
    CueRoute,
    /// A row of the add list, as j/k to it — Enter on a double click.
    AddRow(usize),
    /// A circle's place in its chain: its link held for its transition, as
    /// `t`.
    Link(usize),
    /// Grid mode's strip of the recording's start: beat one put where the
    /// click is, as h/l walk it there.
    Strip,
    /// The REC light: the set's recording stopped and kept, as `b`.
    Rec,
    /// A circle's port, where its wire leaves: a drag from it to another
    /// circle links them, as `L` and Enter; a click is `L`.
    Port(usize),
    /// The canvas under the circles: the wheel scrolls it.
    Canvas,
    /// The fx strip under the circles: the fx panel takes the keys, as Tab.
    Fx,
    /// One effect on the fx strip: the panel takes the keys and opens it.
    FxSlot(usize),
}

/// The keyboards a click can play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyRoom {
    /// The note names down the piano roll's left side.
    Roll,
    /// The sampler's band of pads.
    Pads,
    /// The chordulator's keyboard.
    Chords,
    /// The keys under the CS-80's face, where a key held and dragged up
    /// presses it harder.
    Face,
}

/// Which end of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Right,
}

/// A part of the loop brace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BracePart {
    Start,
    End,
    Body,
}

/// A control by the cursor that picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    /// The instrument's control `n` on the `[inst]` tab: panel or face.
    Inst(usize),
    /// The instrument's control `n` in the narrow `[synth]` column.
    Strip(usize),
    /// The bank row over the program control `n` on the `[inst]` tab —
    /// panel or face — and in the narrow column: the same control, turned
    /// a bank at a time (`NavState::on_bank_row`).
    Bank(usize),
    StripBank(usize),
    /// Row `n` of the open effect's panel or face: an audio effect's, a
    /// MIDI effect's.
    Fx(usize),
    /// Knob `n` of the EQ's face.
    EqKnob(usize),
    /// Band `n` of the EQ: its chip, its number on the curve.
    EqBand(usize),
    /// Control `n` of the EQ band held on its panel — shape, frequency,
    /// gain, Q, slope, switch — on the line under the chips.
    EqHeld(usize),
    /// Row `n` of the LFO panel.
    Lfo(usize),
    /// Knob `n` of the sampler's pad panel, in the order j/k walk them.
    Pad(usize),
    /// Knob `n` of one of the step grid's two panels: the step's or the
    /// pattern's.
    Seq(SeqBand, usize),
    /// Chip `n` of the wavetable synth's source strip, over its panel.
    Chip(usize),
    /// The send into the return in this slot, a row of the rack's sends
    /// block.
    Send(phosphor_core::fx::ReturnSlot),
}

impl Control {
    /// Whether a double click types a value into it — where the keys can
    /// type one: an instrument's control on its tab, an audio effect's
    /// knob, a sampled loop's tempo. A MIDI effect's knobs, the strip, the
    /// LFO and the rest of the pads' and the step grid's knobs only turn.
    pub(crate) fn types(self, nav: &NavState) -> bool {
        match self {
            Self::Inst(_) | Self::Bank(_) | Self::EqKnob(_) | Self::EqHeld(_) | Self::Send(_) => true,
            Self::Fx(_) => nav.clip_view.fx.midi_slot.is_none(),
            Self::Pad(knob) => knob == phosphor_app::sampler::knobs::PadKnob::BPM_SLOT,
            Self::Strip(_) | Self::StripBank(_) | Self::EqBand(_) | Self::Lfo(_) | Self::Seq(..) | Self::Chip(_) => false,
        }
    }
}

/// A list a click walks, by the keys that walk it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum List {
    /// The `[synth]` column's index of the panel's sections.
    Sections,
    /// The `[trk fx]` rack: MIDI effects, effects, LFOs.
    Rack,
    /// The devices along the top of a device's page, as `{` `}` walk.
    Devices,
    /// The add-fx menu.
    FxMenu,
    /// The preset list.
    Presets,
    /// The file picker, and the save picker.
    Files,
    /// Saved versions, Space+U.
    Versions,
    /// The undo history, Space+Z.
    History,
    /// The installed plugins.
    Plugins,
    /// The add browser's families, its list, its patches.
    Families,
    Items,
    Patches,
    /// The practice room's drills.
    Drills,
}

impl Target {
    /// Whether hovering draws a ring on it at `rect`: a cell or a clip a
    /// click acts on — not a cover, a pane or a whole row, which only catch
    /// a click and would underline half the screen.
    fn rings(self, rect: Rect) -> bool {
        match self {
            Self::Cover
            | Self::Dismiss
            | Self::Sheet
            | Self::Pane(_)
            | Self::Ruler
            | Self::Strip(_)
            | Self::RollRow { .. }
            | Self::LaneRow { .. }
            | Self::Envelope(_)
            | Self::Overview
            | Self::Mixer(MixHit::Room) => false,
            Self::Mixer(_) => true,
            Self::Track(_, TrackElement::Clip(_)) | Self::ClipEdge(..) | Self::PianoKey(..) | Self::Control(_) => true,
            Self::Playground(Spot::Circle(_) | Spot::Add) => true,
            _ => rect.height == 1,
        }
    }

    /// What a place drawn as a whole stands for at the cell `x`: a row of
    /// the piano roll or of its lane is the cell under the pointer, at that
    /// cell's rect. Everything else is what it was drawn as.
    fn at_cell(self, rect: Rect, x: u16) -> (Rect, Target) {
        let (first, cols) = match self {
            Self::RollRow { first, cols, .. } | Self::LaneRow { first, cols, .. } => (first, cols),
            _ => return (rect, self),
        };
        // The roll's own mapping, so a click lands on the column drawn
        // under it at every zoom.
        let window = phosphor_app::state::RollWindow { first: usize::from(first), cols: usize::from(cols.max(1)), cells: usize::from(rect.width.max(1)) };
        let col = window.col_at(usize::from(x - rect.x));
        let (x0, x1) = window.span(col).unwrap_or((0, 1));
        let cell = Rect { x: rect.x + x0 as u16, width: (x1 - x0) as u16, ..rect };
        let col = col as u16;
        match self {
            Self::LaneRow { value, .. } => (cell, Self::LaneCell { col, value }),
            Self::RollRow { pitch, .. } => (cell, Self::RollCell { col, pitch }),
            _ => (rect, self),
        }
    }
}

/// The frame's clickable places, in draw order.
pub(crate) struct HitMap {
    spots: Vec<(Rect, Target)>,
    /// What the pointer rested on when the last frame was drawn, for the
    /// hint bar's line about it; `None` until the mouse moves, and again
    /// after a key.
    hover: Option<(Rect, Target)>,
}

impl Default for HitMap {
    fn default() -> Self {
        // A busy screen registers a few hundred places. Past this the list
        // grows once and keeps the room, since a frame only clears it.
        Self { spots: Vec::with_capacity(512), hover: None }
    }
}

impl HitMap {
    /// Forget the last frame's places, keeping the room they took.
    pub(crate) fn clear(&mut self) {
        self.spots.clear();
    }

    /// `target` was drawn at `rect`, over everything registered before it.
    pub(crate) fn add(&mut self, rect: Rect, target: Target) {
        if rect.width > 0 && rect.height > 0 {
            self.spots.push((rect, target));
        }
    }

    /// `target` drawn as line `line` of a block of lines starting at the
    /// top of `area`, across its width: a list's row, where a paragraph
    /// put it. Nothing for a line past the bottom.
    pub(crate) fn line(&mut self, area: Rect, line: usize, target: Target) {
        if let Ok(line) = u16::try_from(line) {
            if line < area.height {
                self.add(Rect { y: area.y + line, height: 1, ..area }, target);
            }
        }
    }

    /// Lay `target` over the whole screen but its last row: an overlay's
    /// cover. The hint bar stays above every overlay, so its keys — the
    /// way out among them — can always be clicked.
    pub(crate) fn cover(&mut self, screen: Rect, target: Target) {
        self.add(Rect { height: screen.height.saturating_sub(1), ..screen }, target);
    }

    /// The topmost place under the cell at `x`, `y`. A walk down the list
    /// from the top, once per click or per frame the pointer moved — a few
    /// hundred rectangles at most, and nowhere near the audio thread.
    pub(crate) fn at(&self, x: u16, y: u16) -> Option<(Rect, Target)> {
        self.at_where(x, y, |_| true)
    }

    /// The topmost place under `x`, `y` that `wanted` picks — what lies
    /// under a note being dragged, say, rather than the note itself.
    pub(crate) fn at_where(&self, x: u16, y: u16, wanted: impl Fn(Target) -> bool) -> Option<(Rect, Target)> {
        self.spots
            .iter()
            .rev()
            .find(|(r, t)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom() && wanted(*t))
            .map(|&(r, t)| t.at_cell(r, x))
    }

    /// The place `wanted` picks nearest `x`, `y` up or down, read at the
    /// point pulled inside it: a drag that strays above or below a strip,
    /// or off its end, still reads the strip at its edge.
    pub(crate) fn nearest(&self, x: u16, y: u16, wanted: impl Fn(Target) -> bool) -> Option<(Rect, Target)> {
        self.nearest_drawn(y, wanted).map(|(r, t)| t.at_cell(r, x.clamp(r.x, r.right() - 1)))
    }

    /// The place `wanted` picks nearest row `y`, up or down, as it was
    /// drawn — a whole roll row, not the cell under the pointer.
    pub(crate) fn nearest_drawn(&self, y: u16, wanted: impl Fn(Target) -> bool) -> Option<(Rect, Target)> {
        let off = |r: &Rect| if y < r.y { r.y - y } else { y.saturating_sub(r.bottom() - 1) };
        self.spots.iter().rev().filter(|(_, t)| wanted(*t)).min_by_key(|(r, _)| off(r)).copied()
    }

    /// Where `target` was drawn last — the topmost place it took.
    pub(crate) fn find(&self, target: Target) -> Option<Rect> {
        self.spots.iter().rev().find(|(_, t)| *t == target).map(|(r, _)| *r)
    }

    /// The tallest place `target` took: a track's whole row, rather than
    /// the letter and name in its header that answer the same.
    pub(crate) fn tallest(&self, target: Target) -> Option<Rect> {
        self.spots.iter().filter(|(_, t)| *t == target).map(|(r, _)| *r).max_by_key(|r| r.height)
    }

    /// What the pointer rests on, when it is a thing a click acts on — the
    /// thing the ring and the hint bar's line are about.
    pub(crate) fn hovered(&self) -> Option<(Rect, Target)> {
        self.hover.filter(|(r, t)| t.rings(*r))
    }

    /// After a frame: what the pointer at `at` rests on now, ringed in the
    /// buffer just drawn. The ring is an underline along the thing's top
    /// row — dim enough never to be taken for the cursor.
    pub(crate) fn settle(&mut self, buf: &mut Buffer, at: Option<(u16, u16)>) {
        self.hover = at.and_then(|(x, y)| self.at(x, y));
        if let Some((rect, target)) = self.hovered() {
            // A clip's handle, and a note's, sits inside the clip's tint or
            // the note's colour, where an underline is hard to see: it is
            // lit whole instead, so the pointer shows which edge it holds.
            let handle = matches!(target, Target::ClipEdge(..) | Target::NoteStart(_) | Target::NoteEnd(_));
            let ring = if handle { Modifier::REVERSED } else { Modifier::UNDERLINED };
            let area = rect.intersection(buf.area);
            for x in area.left()..area.right() {
                if let Some(cell) = buf.cell_mut((x, area.y)) {
                    cell.modifier.insert(ring);
                }
            }
        }
    }
}

/// The keys a hint's label names, each with where it sits in the label
/// (`offset`, `width` in cells): `enter` is one key across the word, `jk`
/// is `j` then `k`, `H/L` is `H` and `L`, `u/^R` is `u` and Ctrl+R. A
/// label that names a range or a family of keys — `1-9`, `letter` — names
/// none, and is not clickable.
pub(crate) fn hint_keys(label: &str, mut each: impl FnMut(u16, u16, KeyCode, KeyModifiers)) {
    if let Some(code) = named_key(label) {
        return each(0, label.chars().count() as u16, code, KeyModifiers::NONE);
    }
    if label.contains('/') {
        let mut offset = 0;
        for part in label.split('/') {
            let width = part.chars().count() as u16;
            if let Some((code, mods)) = one_key(part) {
                each(offset, width, code, mods);
            }
            offset += width + 1;
        }
        return;
    }
    if let Some((code, mods)) = one_key(label) {
        return each(0, label.chars().count() as u16, code, mods);
    }
    // A pair written together — jk, hl, [], ↑↓ — is two keys, a cell each.
    let count = label.chars().count();
    if count == 2 && label.chars().all(|c| one_key(c.encode_utf8(&mut [0; 4])).is_some()) {
        for (i, c) in label.chars().enumerate() {
            if let Some((code, mods)) = one_key(c.encode_utf8(&mut [0; 4])) {
                each(i as u16, 1, code, mods);
            }
        }
    }
}

/// A box's own line of keys and their words, drawn from the left of
/// `line`: each key a button for itself where it sits, as the hint bar's
/// are — so a card or a picker can be answered where the eye already is.
pub(crate) fn footer_keys(hits: &mut HitMap, line: Rect, pairs: &[(&str, &str)]) {
    let mut x = line.x;
    for (key, words) in pairs {
        hint_keys(key, |offset, width, code, mods| {
            hits.add(Rect::new(x.saturating_add(offset), line.y, width, 1).intersection(line), Target::Key(code, mods));
        });
        x = x.saturating_add((key.chars().count() + words.chars().count()) as u16);
    }
}

/// A key written as a word.
fn named_key(word: &str) -> Option<KeyCode> {
    Some(match word {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "spc" => KeyCode::Char(' '),
        "\u{232b}" => KeyCode::Backspace,
        _ => return None,
    })
}

/// A single key: a printable character, an arrow, or `^x` for Ctrl+x.
fn one_key(text: &str) -> Option<(KeyCode, KeyModifiers)> {
    if let Some(code) = named_key(text) {
        return Some((code, KeyModifiers::NONE));
    }
    let mut chars = text.chars();
    let (first, second) = (chars.next()?, chars.next());
    if chars.next().is_some() {
        return None;
    }
    match (first, second) {
        ('^', Some(c)) => Some((KeyCode::Char(c.to_ascii_lowercase()), KeyModifiers::CONTROL)),
        ('\u{2191}', None) => Some((KeyCode::Up, KeyModifiers::NONE)),
        ('\u{2193}', None) => Some((KeyCode::Down, KeyModifiers::NONE)),
        ('\u{2190}', None) => Some((KeyCode::Left, KeyModifiers::NONE)),
        ('\u{2192}', None) => Some((KeyCode::Right, KeyModifiers::NONE)),
        // A capital is typed with Shift, and the terminal says so.
        (c, None) if c.is_ascii_uppercase() => Some((KeyCode::Char(c), KeyModifiers::SHIFT)),
        (c, None) if c.is_ascii_graphic() => Some((KeyCode::Char(c), KeyModifiers::NONE)),
        _ => None,
    }
}

/// The hint bar's line about what the pointer rests on: the thing, what a
/// click does, and the key that does the same — the key is the lesson.
/// `None` where the thing says itself: a hint, a menu row, a cover.
pub(crate) fn tip(target: Target, nav: &NavState) -> Option<String> {
    let d = "\u{00b7}";
    let select = |what: &str, double: &str, key: &str| format!("{what} {d} click selects {d} dbl-click {double} {d} key {key}");
    let toggle = |what: &str, key: &str| format!("{what} {d} click toggles {d} key {key}");
    let turn = |what: &str| format!("{what} {d} drag turns {d} dbl-click holds {d} key enter");
    Some(match target {
        Target::CurvePlot => format!("LFO shape {d} click picks a point or adds one {d} drag moves it {d} drag a line bends it {d} right-click deletes"),
        Target::TablePlot => format!("table frame {d} click draws {d} drag draws a line {d} u takes a drag back"),
        Target::Cover
        | Target::Dismiss
        | Target::Sheet
        | Target::Pane(_)
        | Target::Key(..)
        | Target::MenuRow(_)
        | Target::ContextRow(_)
        | Target::SideRow(_)
        | Target::PickRow(_) => {
            return None;
        }
        Target::Control(_) | Target::Row(..) | Target::RowKey(..) | Target::Page(_) | Target::Answer(_) | Target::Drawbar { .. } => {
            return super::hit_tips::tip(target, nav);
        }
        // The waveform is a whole panel, not a thing to ring: its own row
        // of keys says what moves the markers.
        Target::Ruler | Target::RollRow { .. } | Target::LaneRow { .. } | Target::Wave => return None,
        Target::MasterReading => format!("loudness {d} click measures again from now {d} key enter"),
        Target::Track(track, TrackElement::Clip(_)) | Target::ClipEdge(track, ..) if nav.razor.on => {
            return razor_tip(track, nav);
        }
        Target::LaneCell { value, .. } => format!("{value} {d} click sets it {d} drag draws a line {d} key kj"),
        Target::RollCell { .. } => format!("empty {d} click draws a note {d} ctrl+drag selects {d} n"),
        Target::Overview => format!("whole clip {d} click goes there {d} drag an end zooms {d} z/Z"),
        Target::RollClip(false) => format!("previous clip on the track {d} click opens it {d} key ("),
        Target::RollClip(true) => format!("next clip on the track {d} click opens it {d} key )"),
        Target::Note(i) => {
            let name = nav.active_clip().and_then(|c| c.notes.get(i)).map_or(String::new(), |n| note_name(n.note));
            format!("{name} {d} drag moves {d} right-click deletes {d} d")
        }
        Target::NoteEnd(_) => format!("note end {d} drag stretches it {d} key H/L held"),
        Target::NoteStart(_) => format!("note start {d} drag trims it {d} key h/l held"),
        Target::PianoKey(KeyRoom::Pads, note) => format!("pad {} {d} click plays and selects it", note_name(note)),
        Target::PianoKey(KeyRoom::Face, note) => format!("{} {d} click plays it {d} drag a key up for after touch", note_name(note)),
        Target::PianoKey(_, note) => format!("{} {d} click plays it", note_name(note)),
        Target::Ribbon => format!("ribbon {d} drag the ribbon to bend {d} lets go: back at once"),
        Target::Triangle(index) => super::tonnetz_panel::tip(nav, index)?,
        Target::PadTriangle(notes) => super::tonnetz_panel::pad_tip(nav, notes)?,
        Target::GridKey(key) => super::tonnetz_panel::grid_tip(nav, key)?,
        Target::Step(_, step) => format!("step {} {d} click toggles {d} drag paints {d} n", step + 1),
        Target::SeqLane(_) => format!("lane {d} click selects it {d} key [ ]"),
        Target::Envelope(_) => format!("automation {d} click adds a point {d} drag moves or ramps {d} right-click deletes"),
        Target::EnvelopeHead(_) => format!("automation lane {d} click selects {d} dbl-click picks {d} key c"),
        Target::ClipEdge(_, _, Edge::Left) => format!("clip start {d} drag trims it {d} key ctrl+h/l held"),
        Target::ClipEdge(_, _, Edge::Right) => format!("clip end {d} drag stretches it {d} key H/L held"),
        Target::Brace(BracePart::Start) => format!("loop start {d} drag moves it {d} key h/l"),
        Target::Brace(BracePart::End) => format!("loop end {d} drag moves it {d} key H/L"),
        Target::Brace(BracePart::Body) => format!("loop {d} drag slides it {d} key j/k"),
        Target::Strip(row) => format!("{} {d} click moves here {d} dbl-click a {d} right-click menu", row.label()),
        Target::Section(i) => {
            // Cut to leave the line its 60 columns, however long the name.
            let name = nav.tempo.sections().get(i).map_or("section", |p| &*p.name);
            let name = phosphor_app::state::elide_right(name, 30);
            format!("{name} {d} click jumps there {d} key ' {}", (i + 1) % 10)
        }
        Target::Tab(tab) => {
            let label = match tab {
                ViewTab::Side(t) => t.label(),
                ViewTab::Main(t) => t.label(),
            };
            format!("{label} tab {d} click opens {d} key tab")
        }
        Target::PlayStop => format!("play/stop {d} click plays or stops {d} key spc spc"),
        Target::Razor => format!("razor {d} click cuts clips {d} again stops {d} key t"),
        Target::Playground(spot) => return super::playground::tip(spot, nav),
        Target::Mixer(place) => return super::mixer::tip(place, nav),
        Target::Action(SpaceAction::Playground) => format!("playground {d} launch loops, mix decks {d} key spc x"),
        Target::Action(SpaceAction::Mixer) => format!("mixer {d} every strip side by side {d} key spc 4"),
        // The buttons say what they are; the line teaches their key.
        Target::Press(KeyCode::Char(' '), _) => format!("menu {d} every action and the help {d} key spc"),
        Target::Press(KeyCode::Char('u'), _) => format!("undo {d} takes back the last change {d} key u"),
        Target::Press(KeyCode::Char('r'), _) => format!("redo {d} puts back what undo took {d} key ^R"),
        Target::Press(..) => return None,
        Target::Action(SpaceAction::AddInstrument) => format!("add a track {d} instruments, kits, audio {d} key spc a"),
        Target::Action(SpaceAction::ToggleSnap) => format!("snap off {d} clips move freely {d} click snaps {d} key #"),
        Target::Action(SpaceAction::LaneGrid) => {
            let grid = phosphor_app::state::lane_grid::grid_words(nav.lane_grid);
            format!("grid {grid} {d} click for the list {d} key `")
        }
        Target::Action(SpaceAction::ReenableAutomation) => {
            format!("automation overridden {d} click plays every lane again {d} key spc R")
        }
        Target::Action(_) => return None,
        Target::Transport(el) => match el {
            TransportElement::Bpm => turn("tempo"),
            TransportElement::Key => select("song key", "holds it", "enter"),
            TransportElement::Loop => format!("loop brace {d} click edits it {d} key spc l"),
            TransportElement::Keep => format!("keep {d} click keeps what you played {d} key spc K"),
            TransportElement::Record => toggle("record", "enter"),
            TransportElement::Metronome => toggle("metronome", "enter"),
            TransportElement::CountIn => format!("count-in {d} click steps it, right-click back {d} key spc C"),
            TransportElement::RecordMode => toggle("take mode", "enter"),
        },
        Target::Track(track, el) => {
            let name = nav.tracks.get(track).map_or("", |t| t.name.as_str());
            match el {
                TrackElement::Label => format!("{name} {d} click selects {d} key enter"),
                TrackElement::Clip(i) => format!("clip {} {d} drag moves, any track {d} ctrl copies {d} dbl opens", i + 1),
                TrackElement::Mute => toggle("mute", "m"),
                TrackElement::Solo => toggle("solo", "s"),
                TrackElement::RecordArm => toggle("arm", "r"),
                TrackElement::Fx => select("effects", "opens them", "enter"),
                TrackElement::Volume => turn("fader"),
                TrackElement::Pan => turn("pan"),
                TrackElement::SendA | TrackElement::SendB => {
                    let place = usize::from(el == TrackElement::SendB);
                    match nav.return_at_place(place) {
                        Some(slot) => {
                            let amount = nav.tracks.get(track).map_or(0.0, |t| t.send(slot));
                            format!(
                                "{} {} {d} drag turns {d} dbl-click types",
                                nav.send_label(slot),
                                phosphor_app::sends::words(amount)
                            )
                        }
                        None => format!("no return here {d} spc a adds one"),
                    }
                }
                TrackElement::Input => select("input", "steps it", "enter"),
                TrackElement::Follow => select("chord follow", "steps it", "enter"),
                TrackElement::MoreSends => format!("sends past B {d} click opens every send {d} key enter"),
                TrackElement::PrePost => toggle("pre/post sends", "enter"),
                TrackElement::Mono => toggle("mono check", "enter"),
            }
        }
    })
}

/// What a click on a clip would do in razor mode: cut it where the line
/// under the pointer stands — or, said ahead, why it would not.
fn razor_tip(track: usize, nav: &NavState) -> Option<String> {
    let (_, at) = nav.razor.hover.filter(|&(t, _)| t == track)?;
    let index = nav.clip_at(track, at)?;
    nav.cut_refusal(track, index, at).or_else(|| {
        let number = nav.tracks[track].clips[index].number;
        let place = phosphor_app::state::position_words(&nav.tempo, at);
        Some(format!("click cuts clip {number} at {place} \u{00b7} key enter"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_of(label: &str) -> Vec<(u16, u16, KeyCode, KeyModifiers)> {
        let mut found = Vec::new();
        hint_keys(label, |o, w, c, m| found.push((o, w, c, m)));
        found
    }

    #[test]
    fn what_is_drawn_last_is_found_first() {
        let mut map = HitMap::default();
        map.add(Rect::new(0, 0, 10, 5), Target::Pane(Pane::Tracks));
        map.add(Rect::new(2, 1, 3, 1), Target::Track(0, TrackElement::Mute));
        assert_eq!(map.at(3, 1).map(|h| h.1), Some(Target::Track(0, TrackElement::Mute)));
        assert_eq!(map.at(6, 1).map(|h| h.1), Some(Target::Pane(Pane::Tracks)));
        assert_eq!(map.at(10, 1), None);
    }

    #[test]
    fn an_overlay_covers_all_but_the_hint_bar() {
        let screen = Rect::new(0, 0, 60, 16);
        let mut map = HitMap::default();
        map.add(Rect::new(0, 15, 5, 1), Target::Key(KeyCode::Esc, KeyModifiers::NONE));
        map.add(Rect::new(0, 3, 60, 3), Target::Track(0, TrackElement::Label));
        map.cover(screen, Target::Dismiss);
        map.add(Rect::new(4, 10, 20, 1), Target::MenuRow(2));
        assert_eq!(map.at(1, 4).map(|h| h.1), Some(Target::Dismiss));
        assert_eq!(map.at(5, 10).map(|h| h.1), Some(Target::MenuRow(2)));
        assert_eq!(map.at(1, 15).map(|h| h.1), Some(Target::Key(KeyCode::Esc, KeyModifiers::NONE)));
    }

    #[test]
    fn clearing_keeps_the_room() {
        let mut map = HitMap::default();
        let room = map.spots.capacity();
        for i in 0..300 {
            map.add(Rect::new(0, 0, 1, 1), Target::MenuRow(i));
        }
        map.clear();
        assert!(map.at(0, 0).is_none());
        assert_eq!(map.spots.capacity(), room);
    }

    #[test]
    fn a_hint_names_its_keys_where_they_sit() {
        let none = KeyModifiers::NONE;
        assert_eq!(keys_of("enter"), vec![(0, 5, KeyCode::Enter, none)]);
        assert_eq!(keys_of("jk"), vec![(0, 1, KeyCode::Char('j'), none), (1, 1, KeyCode::Char('k'), none)]);
        assert_eq!(
            keys_of("H/L"),
            vec![(0, 1, KeyCode::Char('H'), KeyModifiers::SHIFT), (2, 1, KeyCode::Char('L'), KeyModifiers::SHIFT)]
        );
        assert_eq!(keys_of("u/^R"), vec![(0, 1, KeyCode::Char('u'), none), (2, 2, KeyCode::Char('r'), KeyModifiers::CONTROL)]);
        assert_eq!(keys_of("\u{2191}\u{2193}"), vec![(0, 1, KeyCode::Up, none), (1, 1, KeyCode::Down, none)]);
        assert_eq!(keys_of("d"), vec![(0, 1, KeyCode::Char('d'), none)]);
        assert_eq!(keys_of("^k"), vec![(0, 2, KeyCode::Char('k'), KeyModifiers::CONTROL)]);
        assert!(keys_of("1-9").is_empty());
        assert!(keys_of("letter").is_empty());
    }
}
