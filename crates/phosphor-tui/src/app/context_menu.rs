//! App methods: the right-click menu — opened by the right button (on a
//! Mac, a Ctrl+click too) on a clip, a selection, an empty stretch of
//! lane, a track's header or the bar numbers, or by `?` for what the keys'
//! cursor is on — and its items run.
//!
//! Every item is a key the lanes already have, and runs as that key: the
//! cursor is put where the key wants it (on the clip, the clip held for
//! the keys a held clip has, the track's name, the track's row) and the
//! key is pressed down the road every key takes, so its rules, its
//! questions, its words and its undo step are the key's own. Only the
//! items about the pointer's place — split here, paste here, a new clip
//! here — have no key that knows a place; they call the function the
//! razor's click, `p` and a double click call, given that place. The menu
//! itself is `phosphor_app::state::context_menu`; it is drawn by
//! `ui::context_menu`.

use super::*;
use crate::state::clip_place::{clipless, kind_refusal};
use crate::state::context_menu::{ContextMenu, Line, MenuAction, Scope, Standing};
use crate::state::TrackElement;
use crate::ui::hit::{MixHit, Spot as Place, Target};
use phosphor_app::state::mixer_view::MixControl;

/// A key as the menu presses it.
pub(crate) type Key = (KeyCode, KeyModifiers);

const fn ch(c: char) -> Key {
    (KeyCode::Char(c), KeyModifiers::NONE)
}

const ENTER: Key = (KeyCode::Enter, KeyModifiers::NONE);
const ESC: Key = (KeyCode::Esc, KeyModifiers::NONE);

/// Where an item's key wants the tracks pane's cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    /// On the clip, selected.
    Clip,
    /// On the clip, held with Enter — let go again after.
    Held,
    /// On one of the track's cells, selected: its name, mostly.
    Cell(TrackElement),
    /// On the track's row, the track not selected.
    Row,
    /// The mixer's cursor on the strip, on the control the menu is about.
    Mixer,
}

/// The keys an item of `scope`'s menu presses, and where the cursor has to
/// be for them.
pub(crate) fn keys_of(action: MenuAction, scope: Scope) -> Option<(Spot, Vec<Key>)> {
    let on_clip = |c: char| (Spot::Clip, vec![ch(c)]);
    let held = |c: char| (Spot::Held, vec![ch(c)]);
    let on_label = |c: char| (Spot::Cell(TrackElement::Label), vec![ch(c)]);
    let in_mixer = |key: Key| (Spot::Mixer, vec![key]);
    Some(match action {
        // The mixer's strip: its own keys, its cursor on the strip and the
        // control right-clicked.
        MenuAction::Mute if scope == Scope::Mixer => in_mixer(ch('m')),
        MenuAction::Solo if scope == Scope::Mixer => in_mixer(ch('s')),
        MenuAction::Arm if scope == Scope::Mixer => in_mixer(ch('r')),
        MenuAction::Rename if scope == Scope::Mixer => in_mixer(ch('n')),
        MenuAction::ResetControl => in_mixer((KeyCode::Backspace, KeyModifiers::NONE)),
        MenuAction::EqIn => in_mixer(ch('e')),
        MenuAction::CopyEq => in_mixer(ch('y')),
        MenuAction::PasteEq => in_mixer(ch('p')),
        MenuAction::Cut => (Spot::Clip, vec![(KeyCode::Char('x'), KeyModifiers::CONTROL)]),
        MenuAction::Copy => on_clip('y'),
        MenuAction::PasteAfter => on_clip('p'),
        MenuAction::Duplicate => on_clip('d'),
        MenuAction::Join => on_clip('g'),
        MenuAction::JoinNext => held('g'),
        MenuAction::Chop => on_clip('C'),
        MenuAction::Pattern => on_clip('"'),
        MenuAction::LinkedCopy => held('D'),
        MenuAction::SplitAtPlayhead => on_clip('S'),
        MenuAction::Loop => held('o'),
        MenuAction::Unlink => held('c'),
        MenuAction::Fades => held('f'),
        MenuAction::FadeToPlayhead => held('F'),
        MenuAction::Open => (Spot::Clip, vec![ch(' '), ch('3')]),
        // Space D deletes what the cursor is on: the clips, or the track
        // from its name.
        MenuAction::Delete if matches!(scope, Scope::Track | Scope::Return) => {
            (Spot::Cell(TrackElement::Label), vec![ch(' '), ch('d')])
        }
        MenuAction::Delete => (Spot::Clip, vec![ch(' '), ch('d')]),
        MenuAction::Rename => on_label('n'),
        MenuAction::DuplicateTrack => on_label('D'),
        MenuAction::Mute => on_label('m'),
        MenuAction::Solo => on_label('s'),
        MenuAction::Arm => on_label('r'),
        MenuAction::Freeze => (Spot::Row, vec![ch('F')]),
        MenuAction::Bounce => (Spot::Row, vec![ch('b')]),
        MenuAction::BounceInPlace => (Spot::Row, vec![ch('B')]),
        MenuAction::Group => (Spot::Row, vec![ch('g')]),
        MenuAction::Ungroup => (Spot::Row, vec![ch('G')]),
        MenuAction::Fold => (Spot::Row, vec![ch('f')]),
        // Enter on the header's `fx` cell opens the rack; Space 3 would only
        // focus the clip view, which on a track of notes is the roll.
        MenuAction::Effects => (Spot::Cell(TrackElement::Fx), vec![ENTER]),
        MenuAction::AddReturn => on_label('a'),
        MenuAction::PreFader => (Spot::Cell(TrackElement::PrePost), vec![ENTER]),
        MenuAction::Mono => (Spot::Cell(TrackElement::Mono), vec![ENTER]),
        MenuAction::LowCut
        | MenuAction::OpenMixer
        | MenuAction::SplitHere
        | MenuAction::Snap
        | MenuAction::Grid
        | MenuAction::SetGrid(_)
        | MenuAction::PasteHere
        | MenuAction::NewClip
        | MenuAction::LoopBar
        | MenuAction::PasteSection
        | MenuAction::LoopKey(_)
        | MenuAction::AddSection
        | MenuAction::SongEnd
        | MenuAction::RulerKey(_)
        | MenuAction::TakeKey(_)
        | MenuAction::NextBank
        | MenuAction::PrevBank
        | MenuAction::NextPatch
        | MenuAction::PrevPatch
        | MenuAction::PickBank
        | MenuAction::SoundKey(_)
        | MenuAction::ZoomIn
        | MenuAction::ZoomOut
        | MenuAction::WholeClip
        | MenuAction::GoToBar
        | MenuAction::GoToPlayhead
        | MenuAction::PrevClip
        | MenuAction::NextClip
        | MenuAction::NoteKey(_)
        | MenuAction::NoteCard(_)
        | MenuAction::NoteTool(_)
        | MenuAction::RackKey(_)
        | MenuAction::PanelKey(_)
        | MenuAction::TypeValue
        | MenuAction::LaneKey(_) => return None,
    })
}

impl App {
    /// Whether a right-click on `target` opens a menu: a clip, a lane, a
    /// track's header, the bar numbers, an instrument's program control —
    /// or is answered without one: the lane under the notes and the
    /// playground's chips take a right-click as a key (`d`, a step back).
    pub(super) fn has_menu(&self, target: Target) -> bool {
        matches!(
            target,
            Target::Track(..)
                | Target::ClipEdge(..)
                | Target::FadeHandle(..)
                | Target::ClipGain(..)
                | Target::Ruler
                | Target::Strip(_)
                | Target::Brace(_)
                | Target::Section(_)
                | Target::Overview
                | Target::RollCell { .. }
                | Target::TakeLane(..)
                | Target::TakeHead(..)
                | Target::Playground(Place::Quantum | Place::MixLength)
                | Target::LaneCell { .. }
                | Target::Mixer(MixHit::Control(..) | MixHit::Strip(_))
        )
            || self.device_menu_scope(target).is_some()
            || self.program_menu_control(target).is_some()
            || self.routed_knob(target).is_some()
            || self.is_side_source(target)
    }

    /// A right-click: the menu for what is under it. With the menu up, one
    /// on the menu leaves it be; one anywhere else moves it there — the
    /// menu of what it lands on, as every desktop moves a menu to the next
    /// right-click — or, where nothing has one, puts it away. Answers
    /// whether the press was the menu's.
    pub(super) fn right_click_menu(&mut self, target: Target, at: (u16, u16)) -> bool {
        if self.nav.context_menu.is_some() {
            if matches!(target, Target::ContextRow(_) | Target::Cover) {
                return true;
            }
            self.nav.context_menu = None;
            // The menu's cover lies over the whole frame; what it hides
            // there is what was right-clicked.
            let under = self.mouse.hits.at_where(at.0, at.1, |t| t != Target::Dismiss).map(|(_, t)| t);
            if let Some(under) = under.filter(|&t| self.has_menu(t)) {
                self.right_click_menu(under, at);
            }
            return true;
        }
        // The sidechain's source picker is the source row's menu: a
        // right-click on the row opens it, one on it leaves it be, one
        // anywhere else puts it away.
        if self.nav.side_picker.is_some() {
            if !matches!(target, Target::SideRow(_) | Target::Cover) {
                self.nav.side_picker = None;
            }
            return true;
        }
        // So is a lane's control picker, for a right-click.
        if self.nav.automation.picker.is_some() {
            if !matches!(target, Target::PickRow(_) | Target::Cover) {
                self.nav.automation.picker = None;
            }
            return true;
        }
        if self.is_side_source(target) {
            if let Target::Control(control) = target {
                self.click_control(control, false);
            }
            self.open_side_picker();
            return true;
        }
        if let Some(control) = self.program_menu_control(target) {
            self.open_program_menu(control, at);
            return true;
        }
        if let Some(knob) = self.routed_knob(target) {
            self.open_knob_routings(knob);
            return true;
        }
        // A device's control, a rack's slot, an automation lane's header —
        // see `panel_menu`.
        if let Some(scope) = self.device_menu_scope(target) {
            return self.open_device_menu(scope, target, at);
        }
        // The count-in's cell has no menu: a right-click steps it back, as
        // a click steps it on, through four choices a menu would only list.
        if target == Target::Transport(TransportElement::CountIn) {
            if self.reach(Pane::Transport) {
                self.nav.transport_ui.element = TransportElement::CountIn;
                self.step_count_in(false);
            }
            return true;
        }
        match target {
            // The lane under the notes: that column back to its default,
            // as d does there.
            Target::LaneCell { col, .. } => {
                self.lane_key_at(col, 'd');
                return true;
            }
            // The playground's launch and mix chips: a click steps them
            // on, a right-click back, as `Q` and `[` do.
            Target::Playground(Place::Quantum) => {
                self.step_launch_quantum(false);
                return true;
            }
            Target::Playground(Place::MixLength) => {
                self.step_mix_length(false);
                return true;
            }
            _ => {}
        }
        // A take's row: the take lanes' own keys, about that take.
        if let Target::TakeLane(track, take) | Target::TakeHead(track, take) = target {
            return self.open_take_menu(track, take, at);
        }
        // The punch's cell the same way: four steps, back a step.
        if target == Target::Transport(TransportElement::Punch) {
            if self.reach(Pane::Transport) {
                self.nav.transport_ui.element = TransportElement::Punch;
                self.step_punch(false);
            }
            return true;
        }
        let (track, clip) = match target {
            Target::Track(t, TrackElement::Clip(c))
            | Target::ClipEdge(t, c, _)
            | Target::FadeHandle(t, c, _)
            | Target::ClipGain(t, c) => (t, Some(c)),
            Target::Track(t, _) => (t, None),
            Target::Ruler | Target::Brace(_) | Target::Section(_) => return self.open_ruler_menu(target, at),
            Target::Strip(row) => return self.open_strip_menu(row, at),
            Target::Mixer(MixHit::Control(row, control)) => return self.open_mixer_menu(row, Some(control), at),
            Target::Mixer(MixHit::Strip(row)) => return self.open_mixer_menu(row, None, at),
            Target::Overview => {
                self.open_roll_menu(at);
                return true;
            }
            Target::RollCell { .. } => {
                self.open_notes_menu(Some(at));
                return true;
            }
            _ => return false,
        };
        if self.nav.tracks.get(track).is_none() || self.make_way(target, false) {
            return true;
        }
        if self.nav.razor.on {
            self.leave_razor();
        }
        self.release_held_clip();
        let tick = self.lane_tick_within(at.0);
        match clip {
            Some(c) => {
                // A clip already among several selected keeps them; any
                // other is selected alone, as every arranger does.
                let selection = self.nav.selected_clips();
                let keep = selection.len() > 1 && selection.contains(&(track, c));
                if !keep {
                    self.nav.clip_marks.clear();
                }
                self.point_at(track, TrackElement::Clip(c));
                if keep {
                    self.nav.mark_clips(&selection);
                }
                self.open_clip_menu(at, tick);
            }
            None => {
                self.nav.clip_marks.clear();
                let scope = if tick.is_some() { Scope::Lane } else { Scope::Track };
                // A header within a run of tracks selected with Shift+J/K
                // keeps the run, so its group groups them all; any other
                // is that track alone.
                if !(scope == Scope::Track && self.in_track_run(track)) {
                    self.nav.track_anchor = None;
                    self.point_at(track, TrackElement::Label);
                }
                self.open_track_menu(scope, track, at, tick);
            }
        }
        true
    }

    /// `?` — or Shift+F10, or the Menu key, or Space `?` — on the tracks
    /// pane: the menu for what the cursor is on, opened beside it. From
    /// another pane, Space `?` is about the clip open in the clip view.
    pub(crate) fn open_menu_here(&mut self) {
        // Whoever opens it with the keys needs no word about right-clicks.
        self.mouse.right_click_tip = false;
        let viewed = (self.nav.focused_pane != Pane::Tracks).then_some(self.nav.clip_view_target).flatten();
        if !self.reach(Pane::Tracks) {
            return;
        }
        self.release_held_clip();
        if let Some((t, c)) = viewed.filter(|&(t, c)| self.nav.tracks.get(t).is_some_and(|t| c < t.clips.len())) {
            self.point_at(t, TrackElement::Clip(c));
        }
        let track = self.nav.track_cursor;
        if self.nav.tracks.get(track).is_none() {
            return;
        }
        if let Some((t, c)) = self.nav.cursor_clip() {
            let at = self.mouse.hits.find(Target::Track(t, TrackElement::Clip(c))).map(|r| (r.x, r.y));
            self.open_clip_menu(at.unwrap_or_else(|| self.row_spot(t)), None);
        } else {
            let at = self.row_spot(track);
            self.open_track_menu(Scope::Track, track, at, None);
        }
    }

    /// A held clip let go of, as Esc lets go, before the menu takes the
    /// keys: its items put the cursor where each wants it.
    pub(super) fn release_held_clip(&mut self) {
        if self.nav.element_locked {
            self.end_clip_ride();
            self.nav.element_locked = false;
        }
    }

    /// Whether `track` is in a run of tracks selected with Shift+J/K.
    fn in_track_run(&self, track: usize) -> bool {
        let nav = &self.nav;
        nav.track_anchor.is_some() && !nav.track_selected && {
            let (first, last) = nav.track_selection();
            (first..=last).contains(&track)
        }
    }

    /// Where track `track`'s row starts on the screen, for a menu opened
    /// from the keys.
    fn row_spot(&self, track: usize) -> (u16, u16) {
        self.mouse.hits.tallest(Target::Track(track, TrackElement::Label)).map_or((0, 0), |r| (r.x, r.y))
    }

    /// The clip menu — or the menu of several clips — for the selection,
    /// the clip under the cursor first; `tick` the place right-clicked.
    fn open_clip_menu(&mut self, at: (u16, u16), tick: Option<i64>) {
        let Some((track, clip)) = self.nav.cursor_clip() else { return };
        let count = self.nav.selected_clips().len();
        let c = &self.nav.tracks[track].clips[clip];
        let (number, audio, looped) = (c.number, c.audio.is_some(), c.loop_ticks.is_some());
        let (scope, title) = if count > 1 { (Scope::Clips, format!("{count} clips")) } else { (Scope::Clip, format!("clip {number}")) };
        let empty = self.yanked_clips.is_empty();
        let linked = !self.nav.link_copies(track, clip).is_empty();
        let splits = tick.is_some_and(|t| self.nav.cut_refusal(track, clip, self.razor_line(t)).is_none());
        let last = clip + 1 >= self.nav.tracks[track].clips.len();
        let standing = self.standing(scope, |action| match action {
            MenuAction::PasteAfter => (empty, None),
            MenuAction::LinkedCopy => (audio, None),
            MenuAction::Loop => (audio, Some(looped)),
            MenuAction::Unlink => (!linked, None),
            MenuAction::SplitHere => (!splits, None),
            MenuAction::JoinNext => (last, None),
            // Fades are an audio clip's; a pattern is notes'. The chop
            // takes either: a clip of notes is played through its
            // instrument and cut where each chord was heard, as `C` does.
            MenuAction::Fades | MenuAction::FadeToPlayhead => (!audio, None),
            MenuAction::Pattern => (audio, None),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(scope, title, track, at, standing);
        menu.clip = self.nav.clip_name(track, clip);
        menu.tick = tick;
        self.nav.context_menu = Some(menu);
    }

    /// A track's menu, or the menu of an empty stretch of its lane at
    /// `tick`.
    fn open_track_menu(&mut self, scope: Scope, track: usize, at: (u16, u16), tick: Option<i64>) {
        let t = &self.nav.tracks[track];
        let (first, last) = self.nav.track_selection();
        let title = if self.in_track_run(track) && last > first {
            format!("{} tracks", last - first + 1)
        } else {
            phosphor_app::state::elide_right(&t.name, 20)
        };
        let names = t.is_live() || t.is_group() || t.return_slot().is_some();
        let (holds, full) = (clipless(t).or_else(|| kind_refusal(t, false)).is_none(), self.nav.free_return_slot().is_none());
        let (muted, soloed, armed, pre, mono) = (t.muted, t.soloed, t.armed, t.pre_fader, self.nav.master.mono);
        // A return's and the master's are menus of their own: no arm,
        // freeze or group, which a strip that records nothing cannot take.
        // Its lane, which holds no clips, opens the same one.
        let scope = match scope {
            Scope::Track | Scope::Lane if t.is_master() => Scope::Master,
            Scope::Track | Scope::Lane if t.is_bus() => Scope::Return,
            scope => scope,
        };
        let title = if t.is_bus() { self.nav.strip_name(track) } else { title };
        let empty = self.yanked_clips.is_empty();
        let group = t.is_group();
        let standing = self.standing(scope, |action| match action {
            MenuAction::PasteHere => (empty, None),
            MenuAction::NewClip => (!holds, None),
            MenuAction::Ungroup | MenuAction::Fold => (!group, None),
            MenuAction::Rename => (!names, None),
            MenuAction::AddReturn => (full, None),
            MenuAction::Mute => (false, Some(muted)),
            MenuAction::Solo => (false, Some(soloed)),
            MenuAction::Arm => (false, Some(armed)),
            MenuAction::PreFader => (false, Some(pre)),
            MenuAction::Mono => (false, Some(mono)),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(scope, title, track, at, standing);
        menu.tick = tick;
        self.nav.context_menu = Some(menu);
    }

    /// A mixer strip's menu, about `control` on strip `row` (or the strip's
    /// header): the cursor goes there first, so the menu and the keys after
    /// it agree. Answers that the press was the menu's.
    fn open_mixer_menu(&mut self, row: usize, control: Option<MixControl>, at: (u16, u16)) -> bool {
        self.point_mixer(row, control);
        let Some(t) = self.nav.tracks.get(row) else { return true };
        let returns = self.nav.return_count();
        let has = |c: MixControl| t.has_mix_control(c, returns);
        let here = self.nav.mix_control();
        let (eq, muted, soloed, armed) = (t.eq, t.muted, t.soloed, t.armed);
        let pasted = self.nav.mixer.clipboard.is_none();
        let standing = self.standing(Scope::Mixer, |action| match action {
            MenuAction::ResetControl => (here.is_switch(), None),
            MenuAction::EqIn => (!has(MixControl::EqIn), Some(eq.on)),
            MenuAction::LowCut => (!has(MixControl::LowCut), Some(eq.low_cut)),
            MenuAction::CopyEq => (!has(MixControl::EqIn), None),
            MenuAction::PasteEq => (pasted || !has(MixControl::EqIn), None),
            MenuAction::Mute => (false, Some(muted)),
            MenuAction::Solo => (!has(MixControl::Solo), Some(soloed)),
            MenuAction::Arm => (!has(MixControl::Arm), Some(armed)),
            _ => (false, None),
        });
        let title = format!("{} {}", self.nav.row_tag(row), self.nav.strip_name(row));
        self.nav.context_menu = Some(ContextMenu::new(Scope::Mixer, title, row, at, standing));
        true
    }

    /// A take's row right-clicked: the take lanes' cursor on that take, at
    /// the tick under the pointer on its lane, and the take's menu there.
    /// Only on the comp the lanes are open on.
    fn open_take_menu(&mut self, track: usize, take: usize, at: (u16, u16)) -> bool {
        if self.nav.track_cursor != track || take >= self.nav.take_rows(track) {
            return false;
        }
        self.nav.take_lanes.row = take;
        let tick = self.lane_tick_within(at.0).map(|t| self.razor_line(t));
        let clips = &self.nav.tracks[track].clips;
        let comp = self.nav.take_comp(track);
        let (lo, hi) = comp.map_or((0, 0), |c| (c.start(clips), c.end(clips)));
        let (from, to) = (self.nav.loop_editor.start_ticks(), self.nav.loop_editor.end_ticks());
        let brace_off = to <= lo || from >= hi;
        let standing = self.standing(Scope::Take, |action| match action {
            MenuAction::TakeKey('t') => (brace_off, None),
            MenuAction::TakeKey('\n') => (tick.is_none(), None),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(Scope::Take, format!("take {}", take + 1), track, at, standing);
        menu.tick = tick.map(|t| t.clamp(lo, hi));
        self.nav.context_menu = Some(menu);
        true
    }

    /// Each line of `scope`'s menu as `of` stands it — dim, and a switch
    /// on or off — and the song's own: snap on or off, the grid set, the
    /// mark on the grid in use in the grid list.
    pub(super) fn standing(&self, scope: Scope, of: impl Fn(MenuAction) -> (bool, Option<bool>)) -> Vec<Standing> {
        let on_off = |on: bool| Some(if on { "on" } else { "off" });
        let grid = self.nav.lane_grid;
        scope
            .lines()
            .iter()
            .map(|line| match line {
                Line::Item { action: MenuAction::Snap, .. } => Standing { dim: false, state: on_off(self.nav.clip_snap) },
                Line::Item { action: MenuAction::Grid, .. } => {
                    Standing { dim: false, state: Some(crate::state::lane_grid::grid_words(grid)) }
                }
                Line::Item { action: MenuAction::SetGrid(g), .. } => {
                    Standing { dim: false, state: (*g == grid).then_some("\u{25cf}") }
                }
                Line::Item { action, .. } => {
                    let (dim, on) = of(*action);
                    Standing { dim, state: on.and_then(on_off) }
                }
                Line::Rule => Standing::default(),
            })
            .collect()
    }

    /// The grid list over the menu, or from Space `` ` ``, at `at`, its
    /// cursor on the grid in use.
    fn open_grid_menu(&mut self, track: usize, at: (u16, u16)) {
        let standing = self.standing(Scope::Grid, |_| (false, None));
        let mut menu = ContextMenu::new(Scope::Grid, "grid".into(), track, at, standing);
        let current = crate::state::lane_grid::LANE_GRIDS.iter().position(|&g| g == self.nav.lane_grid);
        menu.cursor = current.unwrap_or(0);
        self.nav.context_menu = Some(menu);
    }

    /// Space `` ` ``: the grid list beside the tracks pane's cursor.
    pub(crate) fn open_grid_menu_here(&mut self) {
        if !self.reach(Pane::Tracks) {
            return;
        }
        let track = self.nav.track_cursor;
        let at = match self.nav.cursor_clip() {
            Some((t, c)) => self.mouse.hits.find(Target::Track(t, TrackElement::Clip(c))).map_or_else(|| self.row_spot(t), |r| (r.x, r.y)),
            None => self.row_spot(track),
        };
        self.open_grid_menu(track, at);
    }

    /// A key while the menu is up: it has them all. j/k and the arrows
    /// walk it, Enter runs the item, an item's own letter runs it, Esc,
    /// `?` and the menu keys put it away. Answers whether the menu was up.
    pub(crate) fn context_menu_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let Some(menu) = self.nav.context_menu.as_mut() else { return false };
        // Ctrl with Alt is AltGr on a European keyboard typing a letter —
        // `#` and `` ` `` among them — not a Ctrl chord.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Menu => self.nav.context_menu = None,
            KeyCode::F(10) if key.modifiers.contains(KeyModifiers::SHIFT) => self.nav.context_menu = None,
            KeyCode::Char('j') | KeyCode::Down => menu.step(true),
            KeyCode::Char('k') | KeyCode::Up => menu.step(false),
            KeyCode::Enter => {
                let line = menu.cursor;
                self.run_context_line(line);
            }
            KeyCode::Char('x') if ctrl => {
                if let Some(line) = menu.lines().iter().position(|l| matches!(l, Line::Item { key: "^X", .. })) {
                    self.run_context_line(line);
                }
            }
            KeyCode::Char(c) if !ctrl => {
                if let Some(line) = menu.by_letter(c) {
                    self.run_context_line(line);
                }
            }
            _ => {}
        }
        true
    }

    /// The pointer resting on line `line` of the menu: the cursor there.
    pub(super) fn point_context_line(&mut self, line: usize) {
        if let Some(menu) = self.nav.context_menu.as_mut() {
            menu.point(line);
        }
    }

    /// Line `line` of the menu chosen — Enter, its letter, a click: the
    /// menu put away, and the item run as its key.
    pub(crate) fn run_context_line(&mut self, line: usize) {
        let Some(menu) = self.nav.context_menu.take() else { return };
        let Some(action) = menu.item(line) else {
            self.nav.context_menu = Some(menu);
            return;
        };
        // A dim item chosen all the same runs its key, which says why in
        // its own words — but for the few whose key, refused here, does
        // something else: those say why instead.
        if let Some(words) = Self::dim_words(action).filter(|_| !menu.runs(line)) {
            return self.flash(words);
        }
        let clip = menu.clip.and_then(|name| self.nav.named_clip(name));
        let track = clip.map_or(menu.track, |(t, _)| t);
        match action {
            MenuAction::Snap => self.toggle_clip_snap(),
            // The list of grids, where the menu was; a grid of it is what
            // `` ` `` sets on the lanes.
            MenuAction::Grid => self.open_grid_menu(track, menu.at),
            MenuAction::SetGrid(grid) => self.set_lane_grid(grid),
            // The razor's cut at the pointer's line — or, opened from the
            // keys with no pointer, the razor itself, `t`, to aim it.
            MenuAction::SplitHere => match (clip, menu.tick) {
                (Some((t, c)), Some(tick)) => {
                    let at = self.razor_line(tick);
                    self.cut_clip(t, c, at);
                }
                _ => {
                    if let Some((t, c)) = clip {
                        self.point_at(t, TrackElement::Clip(c));
                    }
                    self.press_code(KeyCode::Char('t'), KeyModifiers::NONE);
                }
            },
            // `p` on the track's name pastes at the playhead; here, at the
            // place right-clicked, on the grid as the playhead's paste is.
            MenuAction::PasteHere => {
                let tick = menu.tick.unwrap_or_else(|| self.engine.transport.position_ticks());
                let at = self.grid_place(tick).max(0);
                self.paste_at(track, at);
            }
            // A double click's new clip, at the place right-clicked.
            MenuAction::NewClip => {
                if let Some(tick) = menu.tick {
                    self.make_clip_on_lane(track, tick);
                }
            }
            // The take lanes' row right-clicked, its key pressed at the tick.
            MenuAction::TakeKey(key) => {
                if let Some(tick) = menu.tick {
                    self.nav.take_lanes.cursor = tick;
                }
                let code = if key == '\n' { KeyCode::Enter } else { KeyCode::Char(key) };
                self.press_code(code, KeyModifiers::NONE);
            }
            // The bar numbers', the brace's and the ruler's rows' — see
            // `ruler_menu`.
            MenuAction::LoopBar
            | MenuAction::PasteSection
            | MenuAction::LoopKey(_)
            | MenuAction::RulerKey(_)
            | MenuAction::AddSection
            | MenuAction::SongEnd => self.run_ruler_item(action, &menu),
            MenuAction::NextBank | MenuAction::PrevBank | MenuAction::NextPatch | MenuAction::PrevPatch | MenuAction::PickBank => {
                self.run_program_item(action);
            }
            // The panel's own key, on the panel the menu was opened over.
            MenuAction::SoundKey(key) => {
                self.sound_keys(crossterm::event::KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
            }
            MenuAction::ZoomIn
            | MenuAction::ZoomOut
            | MenuAction::WholeClip
            | MenuAction::GoToBar
            | MenuAction::GoToPlayhead
            | MenuAction::PrevClip
            | MenuAction::NextClip => self.run_roll_item(action),
            MenuAction::NoteKey(_) | MenuAction::NoteCard(_) | MenuAction::NoteTool(_) => self.run_notes_item(action),
            // A device's control's, a rack slot's, a lane's — see `panel_menu`.
            MenuAction::RackKey(_) | MenuAction::PanelKey(_) | MenuAction::TypeValue | MenuAction::LaneKey(_) => {
                self.run_device_item(action, &menu);
            }
            MenuAction::OpenMixer if !self.nav.mixer.open => self.handle_space_action(SpaceAction::Mixer),
            MenuAction::OpenMixer => {}
            MenuAction::LowCut => {
                self.point_mixer(track, None);
                self.throw_mix_switch(phosphor_app::state::mixer_view::MixControl::LowCut);
            }
            _ => self.run_as_keys(action, menu.scope, track, clip),
        }
    }

    /// Why a dim item does not run, for an item whose key would do
    /// something else where the item is dim: `c` on a clip that is not a
    /// linked copy prints its pattern, `{` and `}` with no notes
    /// highlighted move the roll's cursor an octave.
    fn dim_words(action: MenuAction) -> Option<&'static str> {
        match action {
            MenuAction::Unlink => Some("that clip is not a linked copy \u{00b7} nothing to unlink"),
            MenuAction::NoteKey('{' | '}') => Some("highlight notes first \u{00b7} the octave moves them"),
            _ => None,
        }
    }

    /// An item run as its key: the cursor where the key wants it, the key
    /// pressed, and a clip held for it let go again after.
    fn run_as_keys(&mut self, action: MenuAction, scope: Scope, track: usize, clip: Option<(usize, usize)>) {
        let Some((spot, keys)) = keys_of(action, scope) else { return };
        match spot {
            Spot::Clip | Spot::Held => {
                let Some((t, c)) = clip else { return self.flash("that clip has gone \u{b7} right-click again") };
                self.point_at(t, TrackElement::Clip(c));
                if matches!(spot, Spot::Held) {
                    self.press_code(ENTER.0, ENTER.1);
                }
            }
            Spot::Cell(cell) => {
                self.nav.track_anchor = None;
                self.point_at(track, cell);
            }
            // A run of tracks selected keeps its rows, for `g` to group
            // them all; else the track's own row.
            Spot::Row if self.in_track_run(track) => {}
            Spot::Row => {
                self.nav.track_anchor = None;
                self.point_at(track, TrackElement::Label);
                self.nav.track_selected = false;
            }
            Spot::Mixer => self.point_mixer(track, None),
        }
        for (code, modifiers) in keys {
            self.press_code(code, modifiers);
        }
        // The fades mode the menu opened stays open, its clip held: the
        // menu was the way in, the keys or the handles are the rest.
        if matches!(spot, Spot::Held) && self.nav.element_locked && !self.nav.question_is_up() && self.nav.fade_mode.is_none() {
            self.press_code(ESC.0, ESC.1);
        }
    }
}
