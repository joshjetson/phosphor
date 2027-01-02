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
    /// A key written on a clip-view tab's own line — an audio clip's `[ ]`
    /// takes, `j/k` gain: the tab reached as a click reaches it, then the
    /// key pressed there.
    TabKey(ClipTab, char),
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
    /// The time signature, the section or the chord the transport reads at
    /// the playhead: a click opens the ruler (Space T) on that row, its
    /// cursor at the playhead.
    RulerField(phosphor_app::state::ruler::RulerRow),
    /// The song strip in the transport, the whole song across it: a click
    /// puts the playhead on the bar under it, as a click on the bar numbers
    /// does.
    SongStrip,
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
    /// Line `n` of the list of what `sys` records, as `SideRow`.
    SourceRow(usize),
    /// A row of the piano roll's grid as drawn: its pitch, the column at
    /// its left edge and how many columns its width holds (see
    /// `RollWindow`). The map hands out the cell under the pointer instead
    /// — see [`Target::RollCell`].
    RollRow { pitch: u8, first: u16, cols: u16 },
    /// The numbers over the roll's grid, drawn as one row like a pitch
    /// row; the map hands out the column under the pointer instead.
    RollHeader { first: u16, cols: u16 },
    /// A column of the roll's number row: a click puts the column cursor
    /// there, as its number typed does.
    RollColumn(u16),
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
    /// A note of the take editor's take, by its place among the take's
    /// notes: a click picks it, a drag up or down moves it by semitones.
    PitchNote(usize),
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
    /// The sampler's zone rule under its keyboard, drawn from key `lo`: a
    /// press near a zone's end takes hold of that edge and a drag moves it
    /// a key at a time, as h/l and H/L on a held span.
    ZoneRule { lo: u8 },
    /// A step's number on the grid's ruler: a click puts the grid's cursor
    /// on that step, as its number typed does.
    SeqStep(usize),
    /// A clip's first or last column on its lane, by track and clip: the
    /// edge a drag trims or stretches.
    ClipEdge(usize, usize, Edge),
    /// An audio clip's fade handle on its top row, by track and clip: the
    /// fade-in's (`Left`) or the fade-out's (`Right`), at the fade's knee —
    /// or, on a crossfade, the seam. A drag sets the fade's length, or up
    /// and down its shape.
    FadeHandle(usize, usize, Edge),
    /// An audio clip's gain tag on its top row, by track and clip: a drag
    /// up or down turns the gain, a double click puts it back to 0 dB.
    ClipGain(usize, usize),
    /// A track's automation lane, by the track's index: a click adds a
    /// point on the line, a press on a point picks it up and a drag moves
    /// it, a drag from empty lane draws a ramp, a right-click deletes a
    /// point — each the lane's keys' own edit.
    Envelope(usize),
    /// An automation lane's header, by the track's index: a click puts the
    /// cursor on the lane, as j/k walk there; a double click picks the
    /// control it draws, as `c`.
    EnvelopeHead(usize),
    /// A take's lane in a comp's take lanes, by the track's index and the
    /// take's place in the stack: a drag across it is a swipe, the take
    /// playing where it went; a click puts the cursor there.
    TakeLane(usize, usize),
    /// A take lane's name: a click plays that take over the whole comp.
    TakeHead(usize, usize),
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
    /// A handle a picture draws on itself — see [`Handle`].
    Handle(Handle),
    /// An arrow beside a control's value — `◂` or `‹` (`false`), `▸` or
    /// `›` (`true`): a click picks the control and steps it once, as h or
    /// l would.
    Nudge(Control, bool),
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
    /// a row's star (`*`).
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
    /// Band `n` of the EQ: its chip under the curve.
    EqBand(usize),
    /// Control `c` of the EQ's band `n` — shape, frequency, gain, Q,
    /// slope, switch — wherever it is drawn: a number on the readout, and
    /// each way a band's dot on the curve drags. Reached without holding
    /// the band first.
    EqParam(usize, usize),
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
    /// Row `n` of an external synth's settings: port, channel, bank,
    /// program, latency — picked as j/k walk, turned as h/l.
    Ext(usize),
    /// A Dream Synth's bank or patch row, turned as h/l step it; its
    /// "+ layer" row.
    DreamRow(phosphor_app::state::dream_panel::Row),
    /// A cell of a Dream Synth's layer table: layer `n`'s column, picked
    /// as j/k and h/l walk, turned held as Enter holds it.
    DreamCell(usize, phosphor_app::dream::column::Column),
}

impl Control {
    /// Whether a double click types a value into it — where the keys can
    /// type one: an instrument's control on its tab, an audio effect's
    /// knob, a sampled loop's tempo. A MIDI effect's knobs, the strip, the
    /// LFO and the rest of the pads' and the step grid's knobs only turn.
    pub(crate) fn types(self, nav: &NavState) -> bool {
        match self {
            Self::Inst(_) | Self::Bank(_) | Self::EqKnob(_) | Self::EqHeld(_) | Self::EqParam(..) | Self::Send(_) => true,
            Self::Fx(_) => nav.clip_view.fx.midi_slot.is_none(),
            Self::Pad(knob) => knob == phosphor_app::sampler::knobs::PadKnob::BPM_SLOT,
            Self::Strip(_)
            | Self::StripBank(_)
            | Self::EqBand(_)
            | Self::Lfo(_)
            | Self::Seq(..)
            | Self::Chip(_)
            | Self::Ext(_)
            | Self::DreamRow(_)
            | Self::DreamCell(..) => false,
        }
    }
}

mod drawn;
pub(crate) use drawn::{along_rule, handles, rows, spans, stepped_rows, stepper, Handle, Pull};

/// A list a click walks, by the keys that walk it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum List {
    /// The `[synth]` column's index of the panel's sections.
    Sections,
    /// The `[trk fx]` rack: MIDI effects, effects, LFOs.
    Rack,
    /// The devices along the top of a device's page, as `{` `}` walk.
    Devices,
    /// The effects browser's sections, and the open section's rows.
    FxSections,
    FxMenu,
    /// The preset list.
    Presets,
    /// The favourites view, by entry (its group names are not rows).
    Favourites,
    /// The library's list (Space+L).
    Library,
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
    /// The export panel's rows, and a note tool's card's.
    Export,
    Card,
    /// The setup card's (Space G) two tabs, as Tab steps them; its rows,
    /// its device list, its MIDI tab's ports.
    SetupTabs,
    Setup,
    SetupDevices,
    SetupPorts,
    /// The controller map's rows.
    MidiMap,
    /// The sampler's pad list or zone list, each row by the pad it picks.
    Kit,
    /// The chop screen's settings.
    Chop,
    /// The sounds of the pad or zone on the pads tab, as `[` `]` walk them.
    Layers,
    /// The wavetable synth's source list (`a`) and routings list (`A`).
    ModSources,
    Routings,
    /// The progression editor's chords.
    Chords,
    /// An external synth's port list.
    Ports,
    /// The step grid's pattern slots.
    Slots,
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
            | Self::RollHeader { .. }
            | Self::LaneRow { .. }
            | Self::Envelope(_)
            | Self::TakeLane(..)
            | Self::Overview
            | Self::Mixer(MixHit::Room) => false,
            Self::Mixer(_) => true,
            Self::Track(_, TrackElement::Clip(_))
            | Self::ClipEdge(..)
            | Self::FadeHandle(..)
            | Self::ClipGain(..)
            | Self::PianoKey(..)
            | Self::Control(_) => true,
            Self::Playground(Spot::Circle(_) | Spot::Add) => true,
            _ => rect.height == 1,
        }
    }

    /// What a place drawn as a whole stands for at the cell `x`: a row of
    /// the piano roll or of its lane is the cell under the pointer, at that
    /// cell's rect. Everything else is what it was drawn as.
    fn at_cell(self, rect: Rect, x: u16) -> (Rect, Target) {
        let (first, cols) = match self {
            Self::RollRow { first, cols, .. } | Self::LaneRow { first, cols, .. } | Self::RollHeader { first, cols } => (first, cols),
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
            Self::RollHeader { .. } => (cell, Self::RollColumn(col)),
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
    /// How many frames have been drawn: a handle a drag is pulling toward
    /// the pointer is read where the newest frame put it, and not pulled
    /// again until a frame has shown where the last pull left it.
    pub(crate) drawn: u64,
}

impl Default for HitMap {
    fn default() -> Self {
        // A busy screen registers a few hundred places. Past this the list
        // grows once and keeps the room, since a frame only clears it.
        Self { spots: Vec::with_capacity(512), hover: None, drawn: 0 }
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

    /// Every place of the frame, in draw order, for a test to look through.
    #[cfg(test)]
    pub(crate) fn spots(&self) -> impl Iterator<Item = (Rect, Target)> + '_ {
        self.spots.iter().copied()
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
        self.drawn += 1;
        self.hover = at.and_then(|(x, y)| self.at(x, y));
        if let Some((rect, target)) = self.hovered() {
            // A clip's handle, and a note's, sits inside the clip's tint or
            // the note's colour, where an underline is hard to see: it is
            // lit whole instead, so the pointer shows which edge it holds.
            let handle = matches!(
                target,
                Target::ClipEdge(..) | Target::FadeHandle(..) | Target::ClipGain(..) | Target::NoteStart(_) | Target::NoteEnd(_)
            );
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

mod hints;
pub(crate) use hints::{footer_keys, hint_keys};

mod tip;
pub(crate) use tip::tip;

#[cfg(test)]
mod tests;
