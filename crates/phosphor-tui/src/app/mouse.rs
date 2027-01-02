//! The mouse, for those who would rather click.
//!
//! Nothing here is new behaviour. The frame's hit map (`ui::hit`) says what
//! is under the pointer; a click on it does what the keys for it do, through
//! the functions those keys call — or through the keys themselves, pressed
//! as typed. Click a track and it is selected as Enter selects it; click a
//! hint on the bottom bar and its key is pressed. So undo, the frozen-track
//! questions and every mode's own rules come along unchanged.
//!
//! A double click is Enter on what was clicked. The wheel moves through
//! what is under it — tracks, the piano roll, a list — and turns a value
//! only when it is the control the keys are already on (see
//! `mouse_controls`); lists are walked as the arrows walk them
//! (`mouse_lists`).
//!
//! The keys and the mouse work together, freely mixed: a click moves the
//! same cursor the keys move, so the keys carry on from what was clicked.
//! A click outside the mode the keys are in leaves it as its key out does
//! and then acts; a held control is let go of first (see `mouse_modes`).

use std::time::{Duration, Instant};

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{HitMap, KeyRoom, Target, ViewTab};

/// Two clicks on one thing within this long are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What the bar says when the mouse comes on: how to select text, which a
/// terminal gives up while a program reads its mouse.
const ON_WORDS: &str = concat!("mouse on \u{00b7} ", phosphor_app::select_drag!(), " selects text \u{00b7} spc+M: off");

/// The same in a window, which has no text of its own to select.
fn on_words() -> &'static str {
    if crate::console::in_window() {
        "mouse on \u{00b7} spc+M: off"
    } else {
        ON_WORDS
    }
}

/// The mouse's state in the app: whether the terminal reports it, the map
/// of the last frame, and where the pointer is.
#[derive(Default)]
pub(crate) struct Mouse {
    /// Whether the terminal is reporting the mouse.
    pub(crate) on: bool,
    /// The clickable places of the frame on the screen.
    pub(crate) hits: HitMap,
    /// Where the pointer is, once it has moved. A key forgets it, so a
    /// pointer left resting on the screen rings nothing.
    pub(crate) at: Option<(u16, u16)>,
    /// The last click, for telling a double one.
    pub(crate) last: Option<(Instant, Target)>,
    /// When the last press was, on anything: a question that has just
    /// come up does not take the second half of a double click as its
    /// answer.
    pressed: Option<Instant>,
    /// A click read after a key had changed the screen, held for the next
    /// pass — after the frame that shows what it lands on. See `drain`.
    pub(crate) waiting: Option<Event>,
    /// What a press is holding while it drags — see [`super::mouse_drag`].
    pub(crate) grab: Option<super::mouse_drag::Grab>,
    /// The wheel's last notch and whether its run turns a control — see
    /// [`App::wheel_turns`].
    pub(crate) wheel_run: Option<(Instant, bool)>,
    /// A clip, its edge or a fade handle was pressed: the lanes hold still
    /// under the pointer, rather than turning to show the whole clip the
    /// press selected, until the next key — what the hand took stays under
    /// it.
    pub(crate) hold_view: bool,
    /// The terminal keeps its right-clicks to itself (iTerm2 as it comes
    /// does — see `phosphor_app::right_click`): the first press of the run
    /// says where its setting is, and that `?` opens the menu anyway.
    pub(crate) right_click_tip: bool,
    /// The control a device's right-click menu is about, for its "type a
    /// value" — the menu itself names no control (see `panel_menu`).
    pub(crate) menu_for: Option<Target>,
}

impl Mouse {
    /// A move, a drag or a button let go is only where the pointer is now
    /// (a click is the press): answers whether `event` was one, so a flood
    /// of them costs a store each. A held grab is told where the pointer
    /// went, and that it was let go — a move with no button down is a
    /// release a terminal did not report.
    pub(crate) fn follow(&mut self, event: &MouseEvent) -> bool {
        let moved = matches!(event.kind, MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_));
        // A release goes no further than here (a press, in `handle_mouse`).
        if matches!(event.kind, MouseEventKind::Up(_)) {
            log_press(event);
        }
        if moved {
            self.at = Some((event.column, event.row));
            if let Some(grab) = self.grab.as_mut() {
                grab.at = (event.column, event.row);
                grab.released |= !matches!(event.kind, MouseEventKind::Drag(_));
            }
        }
        moved
    }
}

/// A press or a release in the debug log as the terminal sent it, never
/// the flood of moves: the trace that tells a click the terminal kept for
/// itself from one Phosphor read and did nothing with.
fn log_press(event: &MouseEvent) {
    crate::debug_log::log("MOUSE", &format!("{:?} at {},{} {:?}", event.kind, event.column, event.row, event.modifiers));
}

/// Whether a left click held with `modifiers` is the right-click: Ctrl
/// alone on a Mac, where Ctrl+click is the right-click everywhere and the
/// terminal cannot see Cmd. Elsewhere Ctrl+click adds a clip to the
/// selection, as it always has.
pub(crate) fn ctrl_click_is_right_click(modifiers: KeyModifiers) -> bool {
    cfg!(target_os = "macos") && modifiers.contains(KeyModifiers::CONTROL) && !modifiers.intersects(KeyModifiers::ALT | KeyModifiers::SHIFT)
}

/// Which way the wheel turned, a trackpad's sideways swipe included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wheel {
    Up,
    Down,
    Left,
    Right,
}

impl App {
    /// At launch: the mouse on unless the player turned it off (Space M,
    /// kept in config.json) or this run was started with `--no-mouse`.
    /// The first run with it on says how text is still selected.
    pub(crate) fn start_mouse(&mut self, allowed: bool) {
        let kept = phosphor_app::config::read("mouse").and_then(|v| v.as_bool());
        self.mouse.on = allowed && kept.unwrap_or(true);
        if self.mouse.on && kept.is_none() {
            self.flash(on_words());
            phosphor_app::config::write("mouse", true.into());
        }
        // Asked even with the mouse kept off, so Space M turning it on
        // later in the run still hears where the right-clicks go.
        // A window hears every right-click itself, whatever the terminal
        // it was started from keeps.
        self.mouse.right_click_tip =
            allowed && !crate::console::in_window() && phosphor_app::right_click::iterm_keeps_right_click();
        crate::debug_log::log("MOUSE", &format!("on={} terminal keeps right-clicks={}", self.mouse.on, self.mouse.right_click_tip));
    }

    /// After the run's first press, while the terminal keeps its
    /// right-clicks: where its setting is and that `?` opens the menu —
    /// said then, when the hand is on the mouse, rather than at launch
    /// where it goes unread. Not over what the press itself said; the next
    /// press tries again. A right-click that arrives after all (the tick
    /// was ticked mid-run), or the menu opened with `?`, says it is known.
    fn right_click_tip(&mut self, event: &MouseEvent, said: Option<Instant>) {
        if !self.mouse.right_click_tip || !matches!(event.kind, MouseEventKind::Down(_)) {
            return;
        }
        if event.kind == MouseEventKind::Down(MouseButton::Right) {
            self.mouse.right_click_tip = false;
            return;
        }
        if self.status_message.as_ref().map(|(_, at)| *at) != said {
            return;
        }
        use phosphor_app::right_click::{ITERM_WORDS, ITERM_WORDS_SHORT};
        let room = usize::from(self.screen_w.saturating_sub(super::audio_import::MODE_TAG));
        self.flash(if ITERM_WORDS.chars().count() <= room { ITERM_WORDS } else { ITERM_WORDS_SHORT });
        self.mouse.right_click_tip = false;
    }

    /// Space M: the mouse on or off, remembered for the next run.
    pub(crate) fn toggle_mouse(&mut self) {
        self.mouse.on = !self.mouse.on;
        self.mouse.at = None;
        crate::console::capture_mouse(self.mouse.on);
        if !cfg!(test) {
            phosphor_app::config::write("mouse", self.mouse.on.into());
        }
        self.flash(if self.mouse.on { on_words() } else { "mouse off \u{00b7} spc+M turns it back on" });
    }

    /// One mouse event, from `handle_event`.
    pub(crate) fn handle_mouse(&mut self, event: MouseEvent) {
        if matches!(event.kind, MouseEventKind::Down(_)) {
            log_press(&event);
        }
        let said = self.status_message.as_ref().map(|(_, at)| *at);
        self.mouse_event(event);
        self.right_click_tip(&event, said);
    }

    /// The event itself, from [`App::handle_mouse`].
    fn mouse_event(&mut self, event: MouseEvent) {
        if self.mouse.follow(&event) {
            // The main loop settles a drag once a pass; an event handed in
            // on its own is settled on its own.
            self.settle_grab();
            // The right-click menu's cursor follows the pointer.
            match self.mouse.hits.at(event.column, event.row) {
                Some((_, Target::ContextRow(line))) => self.point_context_line(line),
                // So does the sidechain source picker's, and a lane's.
                Some((_, Target::SideRow(line))) => self.point_side_line(line),
                Some((_, Target::PickRow(line))) => self.point_pick_line(line),
                Some((_, Target::SourceRow(line))) => self.point_source_line(line),
                _ => {}
            }
            return;
        }
        // A press or the wheel: whatever was held is put down first.
        self.let_go();
        let Some((_, target)) = self.mouse.hits.at(event.column, event.row) else { return };
        self.mouse.at = Some((event.column, event.row));
        let sideways = event.modifiers.contains(KeyModifiers::SHIFT);
        match event.kind {
            MouseEventKind::Down(button) => {
                let now = Instant::now();
                // On a Mac a Ctrl+click is the right-click: on what has a
                // menu it opens the menu, never half a double click.
                let menus = self.has_menu(target) || (target == Target::Dismiss && self.nav.context_menu.is_some());
                let ctrl_menu = button == MouseButton::Left && ctrl_click_is_right_click(event.modifiers) && menus;
                let left = button == MouseButton::Left && !ctrl_menu;
                let double = left && self.mouse.last.is_some_and(|(at, was)| was == target && now - at < DOUBLE_CLICK);
                let hasty = self.mouse.pressed.is_some_and(|at| now - at < DOUBLE_CLICK);
                // A third click starts again rather than being a second
                // double.
                if left {
                    self.mouse.last = (!double).then_some((now, target));
                }
                self.mouse.pressed = Some(now);
                // A question's answer wants a click of its own, not the
                // second half of the double click that asked it.
                if self.answers(target) && hasty {
                    return;
                }
                // The right button deletes a note or clears a step in the
                // editors; on the lanes, the track headers and the bar
                // numbers it opens the menu of what is under it (see
                // `context_menu`), and with the menu up it moves it to
                // what it lands on. The middle button is kept for pasting
                // on Linux. A press that does nothing leaves every mode be.
                let right = button == MouseButton::Right;
                let deletes = matches!(
                    target,
                    Target::Note(_)
                        | Target::NoteStart(_)
                        | Target::NoteEnd(_)
                        | Target::RollCell { .. }
                        | Target::Step(..)
                        | Target::CurvePlot
                        | Target::Envelope(_)
                );
                // A Ctrl+click on what a drag can carry — a clip, a box on
                // the lanes — waits for the button: let go where it was
                // pressed it is the menu, dragged it is still the copy.
                let ctrl_waits = ctrl_menu && !self.nav.razor.on && self.carries(target, event.column);
                if (right && !deletes) || (ctrl_menu && !ctrl_waits) {
                    if !self.right_click_menu(target, (event.column, event.row)) && !Self::reaches_through(target) {
                        // Said, so a right-click never seems lost. No
                        // pointer to the lanes: an editor or the mixer may
                        // fill the screen.
                        self.flash("no menu here");
                    }
                    return;
                }
                if !left && !ctrl_waits && !(right && deletes) {
                    return;
                }
                // Razor mode has the lanes — see `razor`.
                if left && self.razor_press(target, &event) {
                    return;
                }
                // The mode the keys are in makes way — see `mouse_modes`.
                if self.make_way(target, right) {
                    return;
                }
                // What a drag can follow is its editor's; the rest is a
                // click.
                if !self.press_editor(target, &event, double) && left {
                    self.click(target, double);
                }
                if let Some(grab) = self.mouse.grab.as_mut().filter(|_| ctrl_waits) {
                    grab.menu = true;
                }
            }
            // With Ctrl or Alt over the roll — or plain over its overview
            // strip — the wheel zooms, up closer, as every editor's does.
            // Terminals that keep Ctrl+wheel for their own font size still
            // pass the strip's plain wheel.
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                if !sideways
                    && (event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) || target == Target::Overview)
                    && self.wheel_zooms_roll(target, event.column, event.kind == MouseEventKind::ScrollUp) => {}
            MouseEventKind::ScrollUp => self.wheel(target, if sideways { Wheel::Left } else { Wheel::Up }),
            MouseEventKind::ScrollDown => self.wheel(target, if sideways { Wheel::Right } else { Wheel::Down }),
            MouseEventKind::ScrollLeft => self.wheel(target, Wheel::Left),
            MouseEventKind::ScrollRight => self.wheel(target, Wheel::Right),
            _ => {}
        }
    }

    /// Whether a press on `target` at column `x` takes hold of something a
    /// drag carries on the lanes: a clip, or the corner of a box.
    fn carries(&self, target: Target, x: u16) -> bool {
        match target {
            Target::Track(_, TrackElement::Clip(_)) | Target::ClipEdge(..) => true,
            Target::Track(_, TrackElement::Label) => self.lane_tick_within(x).is_some(),
            _ => false,
        }
    }

    /// A click on `target`; `double` when it is the second of two.
    pub(super) fn click(&mut self, target: Target, double: bool) {
        match target {
            // The curve's plot and the table's frame are all press and drag
            // (`mouse_curve`, `mouse_table`).
            Target::Cover | Target::Sheet | Target::CurvePlot | Target::TablePlot => {}
            Target::Dismiss => self.press_code(KeyCode::Esc, KeyModifiers::NONE),
            Target::MasterReading => self.reset_master_reading(),
            Target::Key(code, modifiers) => self.press_typed(code, modifiers),
            Target::TabKey(tab, key) => {
                if self.reach_tab(ViewTab::Main(tab)) {
                    self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
                }
            }
            Target::Press(code, modifiers) => self.press_code(code, modifiers),
            Target::Action(action) => self.handle_space_action(action),
            Target::Pane(pane) => {
                self.reach(pane);
            }
            Target::Tab(tab) => self.open_tab(tab),
            Target::Transport(element) => self.click_transport(element, double),
            Target::PlayStop => self.handle_space_action(SpaceAction::PlayPause),
            Target::SongStrip => self.click_song_strip(),
            // The ruler on that row at the playhead, as Space T and j/k
            // reach it.
            Target::RulerField(row) => {
                let here = self.engine.transport.position_ticks();
                self.ruler_on(row, here);
            }
            Target::Track(track, element) => self.click_track(track, element, double),
            Target::MenuRow(row) => {
                self.nav.space_menu.cursor = row;
                self.press_code(KeyCode::Enter, KeyModifiers::NONE);
            }
            Target::ContextRow(line) => self.run_context_line(line),
            Target::SideRow(line) => self.choose_side_line(Some(line)),
            Target::PickRow(line) => self.choose_pick_line(Some(line)),
            Target::SourceRow(line) => self.choose_source_line(Some(line)),
            Target::EnvelopeHead(track) => self.click_lane_head(track, double),
            // The curve is all press and drag (`mouse_envelope`).
            Target::Envelope(_) => {}
            // A take's lane is press and drag too (`takes`); its name
            // plays it whole.
            Target::TakeLane(..) => {}
            Target::TakeHead(track, take) => self.click_take_head(track, take),
            Target::Control(control) => self.click_control(control, double),
            Target::Handle(handle) => self.click_handle(handle, double),
            // An arrow beside a value: the control picked, then a step, as
            // h or l — held first where the keys must hold it. A quick
            // second click is a second step, not a double click.
            Target::Nudge(control, up) => {
                self.click_control(control, false);
                self.turn(Target::Control(control), if up { 1 } else { -1 }, false);
            }
            Target::Row(list, row) => self.click_row(list, row, double),
            Target::RowKey(list, row, key) => self.click_row_key(list, row, key),
            Target::Page(page) => self.click_page(page),
            Target::Answer(key) => self.press_code(KeyCode::Char(key), KeyModifiers::NONE),
            // The ✂ beside the bar numbers: `t` on the lanes.
            Target::Razor => {
                if self.reach(Pane::Tracks) {
                    self.toggle_razor();
                }
            }
            Target::Playground(spot) => self.click_playground(spot, double),
            Target::Mixer(place) => self.click_mixer(place, double),
            Target::RollClip(next) => {
                if self.take_roll_for(false) {
                    self.step_roll_clip(if next { 1 } else { -1 });
                }
            }
            // The ruler's strip, and the bar numbers under it while it is
            // up: its cursor to the bar clicked (see `ruler_mouse`).
            // The strip is answered on the press (`press_strip`).
            Target::Strip(_) | Target::RollHeader { .. } | Target::ZoneRule { .. } => {}
            // A column's number over the roll: the column cursor there, as
            // typing the number does.
            Target::RollColumn(col) => {
                if self.take_roll_for(false) {
                    let roll = &mut self.nav.clip_view.piano_roll;
                    roll.column = usize::from(col).min(roll.column_count.saturating_sub(1));
                }
            }
            Target::Ruler if self.nav.ruler.open => self.click_strip(self.nav.ruler.row, false),
            // A drawbar is pulled on the press (`press_drawbar`); a double
            // click let go there types the set, as Enter does.
            Target::Drawbar { .. } if double && !self.clip_view_edit_refused() => self.ask_control_value(),
            Target::Drawbar { .. } => {}
            // A fade handle's double click: its fades mode (`mouse_fades`).
            Target::FadeHandle(_, clip, edge) if double => self.open_fades_at(clip, edge),
            // A gain tag's: back to 0 dB, as Backspace in the clip's view.
            Target::ClipGain(_, clip) if double => self.reset_clip_gain(clip),
            Target::ClipGain(..) => {}
            // The editors' places, answered on the press — see
            // `App::press_editor`.
            Target::RollRow { .. }
            | Target::RollCell { .. }
            | Target::LaneRow { .. }
            | Target::LaneCell { .. }
            | Target::Note(_)
            | Target::NoteStart(_)
            | Target::NoteEnd(_)
            | Target::PitchNote(_)
            | Target::PianoKey(..)
            | Target::Ribbon
            | Target::Triangle(_)
            | Target::PadTriangle(_)
            | Target::GridKey(_)
            | Target::Step(..)
            | Target::SeqLane(_)
            | Target::SeqStep(_)
            | Target::ClipEdge(..)
            | Target::FadeHandle(..)
            | Target::Ruler
            | Target::Brace(_)
            | Target::Section(_)
            | Target::Overview
            | Target::Wave => {}
        }
    }

    /// The wheel over `target`: through the list or the view under it, as
    /// the keys that move through it would.
    fn wheel(&mut self, target: Target, wheel: Wheel) {
        let down = matches!(wheel, Wheel::Down | Wheel::Right);
        let sideways = matches!(wheel, Wheel::Left | Wheel::Right);
        match target {
            // A menu, its search, a help card, the what's-new card: the
            // arrows, which every one of them walks — j and k would type
            // into a search.
            Target::Sheet
            | Target::MenuRow(_)
            | Target::ContextRow(_)
            | Target::SideRow(_)
            | Target::PickRow(_)
            | Target::SourceRow(_)
                if !sideways =>
            {
                self.press_code(if down { KeyCode::Down } else { KeyCode::Up }, KeyModifiers::NONE);
            }
            Target::Playground(spot) => self.wheel_playground(spot, down, sideways),
            _ if self.mode_has_the_keys() => {}
            // The ruler over the lanes zooms them about the bar under the
            // pointer, as z and Z do about the cursor; sideways, along the
            // song as the lanes scroll.
            Target::Ruler | Target::Brace(_) | Target::Section(_) | Target::Strip(_) if !sideways => {
                if let Some(at) = self.mouse.at.and_then(|(x, _)| self.lane_tick(x)) {
                    self.zoom_lanes_about(!down, at);
                }
            }
            Target::Ruler | Target::Brace(_) | Target::Section(_) | Target::Strip(_) => {
                self.nav.timeline.scroll_halves(if down { 1 } else { -1 });
            }
            // The lane under the notes: that column a step, as k and j.
            Target::LaneCell { col, .. } if !sideways => self.lane_key_at(col, if down { 'j' } else { 'k' }),
            Target::Drawbar { param, .. } if !sideways => self.wheel_drawbar(param, down),
            // The song's key, once picked: its tonic a semitone a notch, as
            // h/l step it held.
            Target::Transport(TransportElement::Key) if !sideways && self.is_picked(target) => self.wheel_song_key(!down),
            // A control the keys are on turns with it; see `wheel_turns`.
            _ if !sideways && self.wheel_turns(target, !down) => {}
            Target::Mixer(_) => self.wheel_mixer(down),
            Target::Row(list, _) if !sideways => self.wheel_list(list, down),
            // Along the song, as [ and ] move the lanes' window.
            Target::Track(..) | Target::Envelope(_) | Target::EnvelopeHead(_) | Target::TakeLane(..) | Target::TakeHead(..)
                if sideways =>
            {
                self.nav.timeline.scroll_halves(if down { 1 } else { -1 });
            }
            Target::Track(..) | Target::Envelope(_) | Target::EnvelopeHead(_) | Target::TakeLane(..) | Target::TakeHead(..) => {
                self.wheel_tracks(down);
            }
            Target::Tab(ViewTab::Main(ClipTab::PianoRoll))
            | Target::RollCell { .. }
            | Target::Note(_)
            | Target::NoteStart(_)
            | Target::NoteEnd(_)
            | Target::PianoKey(KeyRoom::Roll, _)
            | Target::Overview => self.wheel_roll(wheel),
            _ => {}
        }
    }

    /// The wheel over the tracks: the cursor down the rows, as j and k move
    /// it — or, with a track selected, where j and k are spoken for, on to
    /// the next track as a controller's track buttons step.
    fn wheel_tracks(&mut self, down: bool) {
        if self.nav.focused_pane == Pane::Tracks && !self.nav.track_selected {
            if down { self.nav.move_down() } else { self.nav.move_up() }
        } else {
            self.step_selected_track(if down { 1 } else { -1 });
        }
    }

    /// The wheel over the piano roll: up and down the notes, as j and k
    /// move while just looking — not while those keys mean something else:
    /// notes highlighted (they move them), a column or a row held, the
    /// automation lane up. Sideways — a trackpad's swipe, a tilt wheel,
    /// Shift and the wheel — it scrolls the window along the clip, the
    /// cursor coming along, an eighth of the window a notch: the view
    /// moves, as a scroll bar moves it, rather than the cursor a column.
    fn wheel_roll(&mut self, wheel: Wheel) {
        if self.nav.clip_view_is_audio() {
            return;
        }
        if matches!(wheel, Wheel::Left | Wheel::Right) {
            return self.wheel_roll_along(wheel == Wheel::Right);
        }
        let roll = &mut self.nav.clip_view.piano_roll;
        let browsing = roll.focus == PianoRollFocus::Navigation
            && !roll.edit_mode
            && !roll.automation_focus
            && !roll.highlight_locked
            && !roll.has_highlights();
        if !browsing {
            return;
        }
        match wheel {
            Wheel::Up => roll.move_up(),
            Wheel::Down => roll.move_down(),
            Wheel::Left | Wheel::Right => {}
        }
    }

    /// Whether a click on `target` answers the question up: its buttons,
    /// or its keys on the hint bar. Such a click wants a press of its own,
    /// never the second half of the double click that asked.
    fn answers(&self, target: Target) -> bool {
        match target {
            Target::Answer(_) => true,
            Target::Key(KeyCode::Char(c), _) => self.nav.confirm_modal.open && matches!(c, 'y' | 'Y' | 'n' | 'N'),
            _ => false,
        }
    }

    /// Whether a mode has the keys that the wheel's turns would press —
    /// the ruler's cursor, the brace, edit mode's note cursor, a search,
    /// source mode, a learn. A scroll is no reason to leave one, so there
    /// the wheel moves only what it moves without a key.
    fn mode_has_the_keys(&self) -> bool {
        let nav = &self.nav;
        nav.midi_learn.armed.is_some()
            || nav.control_search.is_some()
            || nav.ruler.open
            || nav.loop_editor.active
            || (nav.focused_pane == Pane::ClipView && nav.clip_view.piano_roll.edit_mode)
            || self.in_sampler_source()
    }

    /// Focus `pane` as Space and its number do, unless it has the focus
    /// already. Answers whether it has it now: the clip view refuses a
    /// track with none.
    pub(super) fn reach(&mut self, pane: Pane) -> bool {
        // The clip view's place is the fx panel's while it has the keys:
        // its rack and its effect's panel are reached where they are.
        if pane == Pane::ClipView && self.nav.chain_borrowed() {
            return true;
        }
        // A pane is on the song's screen: the playground or the mixer over
        // it goes.
        self.nav.leave_rooms();
        if self.nav.focused_pane != pane {
            let letter = char::from(b'0' + pane.number());
            if let Some(action) = self.nav.space_menu_handle(letter) {
                self.handle_space_action(action);
            }
        }
        self.nav.focused_pane == pane
    }

    /// A clip-view tab: Tab round to it, as the keys get there — a held
    /// control already let go of by the click. Not to an effect's panel
    /// unless one is open: only a slot in the chain opens it.
    pub(super) fn open_tab(&mut self, tab: ViewTab) {
        let track = self.nav.current_track();
        let fx = &self.nav.clip_view.fx;
        let reachable = match tab {
            ViewTab::Main(ClipTab::Fx) => fx.slot.is_some() || fx.midi_slot.is_some(),
            ViewTab::Main(ClipTab::Sequencer) => track.is_some_and(|t| t.sequencer.is_some()),
            ViewTab::Main(ClipTab::Pads) => track.is_some_and(|t| t.sampler.is_some()),
            ViewTab::Main(ClipTab::Strip) => self.nav.strip_view(),
            _ => true,
        };
        if !self.reach(Pane::ClipView) {
            return;
        }
        let place = |nav: &NavState| (nav.clip_view.focus, nav.clip_view.fx_panel_tab, nav.clip_view.clip_tab);
        // The longest way round the tabs is seven presses.
        for _ in 0..8 {
            let cv = &self.nav.clip_view;
            let there = match tab {
                ViewTab::Side(t) => cv.focus == ClipViewFocus::FxPanel && cv.fx_panel_tab == t,
                ViewTab::Main(t) => cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == t,
            };
            if there || !reachable {
                return;
            }
            let before = place(&self.nav);
            self.press_code(KeyCode::Tab, KeyModifiers::NONE);
            if place(&self.nav) == before {
                return;
            }
        }
    }

    /// A transport cell: the cursor put on it, letting go of another held
    /// first as Esc does. A switch is pressed as Enter presses it; the tempo
    /// and the key, which Enter holds for h/l, wait for a double click, so
    /// a stray click never arms a change of tempo.
    fn click_transport(&mut self, element: TransportElement, double: bool) {
        if !self.reach(Pane::Transport) {
            return;
        }
        let ui = &self.nav.transport_ui;
        if ui.editing && ui.element != element {
            self.press_code(KeyCode::Esc, KeyModifiers::NONE);
            if self.nav.transport_ui.editing {
                return;
            }
        }
        self.nav.transport_ui.element = element;
        let holds = matches!(element, TransportElement::Bpm | TransportElement::Key);
        if !holds || double {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
    }

    /// A cell of a track's row or one of its clips: the cursor put there,
    /// the track selected as Enter selects it. Mute, solo and arm switch as
    /// their letters switch them; a double click is Enter on the cell — a
    /// clip opens, a fader holds.
    pub(super) fn click_track(&mut self, track: usize, element: TrackElement, double: bool) {
        let exists = self.nav.tracks.get(track).is_some_and(|t| match element {
            TrackElement::Clip(i) => i < t.clips.len(),
            _ => true,
        });
        if !exists {
            return;
        }
        self.point_at(track, element);
        let letter = match element {
            TrackElement::Mute => Some('m'),
            TrackElement::Solo => Some('s'),
            TrackElement::RecordArm => Some('r'),
            _ => None,
        };
        // A double click on the lane past the header, where no clip is,
        // makes one there, as a GUI's arranger does. The row under a clip
        // is still that clip's: a double click there opens it.
        let on_lane = || self.mouse.at.and_then(|(x, _)| self.lane_tick_within(x));
        let clip_at = |app: &Self, tick: i64| {
            let clips = &app.nav.tracks[track].clips;
            clips.iter().position(|c| (c.start_tick..c.start_tick + c.length_ticks).contains(&tick))
        };
        match letter {
            Some(letter) => self.press_code(KeyCode::Char(letter), KeyModifiers::NONE),
            None if double && element == TrackElement::Label => match on_lane() {
                Some(tick) => match clip_at(self, tick) {
                    Some(clip) => self.click_track(track, TrackElement::Clip(clip), true),
                    None => self.make_clip_on_lane(track, tick),
                },
                None => self.press_code(KeyCode::Enter, KeyModifiers::NONE),
            },
            // A switch the row has no letter for throws on a click, as the
            // letters' cells do.
            None if matches!(element, TrackElement::PrePost | TrackElement::Mono | TrackElement::MoreSends) => {
                self.press_code(KeyCode::Enter, KeyModifiers::NONE);
            }
            // One rule across the header, the mixer's: a double click puts
            // a level, a pan or a send back where a new track has it — 0 dB,
            // the centre, off. Typing a value stays on Enter.
            None if double && element == TrackElement::Volume => self.reset_level(track),
            None if double && element == TrackElement::Pan => self.centre_pan(track),
            None if double && matches!(element, TrackElement::SendA | TrackElement::SendB) => {
                if let Some(phosphor_app::midi_learn::Mix::Send(slot)) = self.mix_of(element) {
                    self.set_send(track, slot, 0.0);
                }
            }
            None if double => self.press_code(KeyCode::Enter, KeyModifiers::NONE),
            None => {}
        }
    }

    /// The tracks pane's cursor on `element` of `track`, the track
    /// selected: the place h and l walk to, reached in one go. Moving off a
    /// held cell lets go of it, as Esc does.
    pub(super) fn point_at(&mut self, track: usize, element: TrackElement) {
        let here = self.nav.focused_pane == Pane::Tracks && self.nav.track_selected && self.nav.track_cursor == track;
        if !here {
            self.select_track(track);
            // A click on the row is a click in the tracks pane, and the keys
            // stay there: selecting a sampler or a sequencer track opens its
            // pads or its grid below with the keys, as Enter does, which
            // sent the next `j` into the pad map from a click on the name.
            // (Set rather than `focus_pane`, which would deselect the track
            // it just selected.)
            self.nav.focused_pane = Pane::Tracks;
        }
        if self.nav.track_element != element {
            self.nav.element_locked = false;
            self.nav.track_element = element;
            // The clip view follows the cursor onto a clip, as h and l
            // keep it following.
            if let TrackElement::Clip(clip) = element {
                self.nav.open_clip_view(track, clip);
            }
        }
    }
}
