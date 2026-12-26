//! A beat made with the mouse alone, start to finish, the way a newcomer
//! who never touches a key would make it: the what's-new card put away,
//! drums and a synth added with `+ add`, steps and notes clicked in, a clip
//! made on an empty lane, play and stop, the loop switched on, a recording
//! armed and played from the clickable keyboard, the tempo dragged, a mute,
//! a solo and a fader, undo, and the song saved — at the usual size and at
//! the smallest. Every step is a mouse event where the frame drew its
//! target, through the real render and hit map; only the song's name is
//! typed, as every GUI types it.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::add_browser::{Family, Item, Pick};
use phosphor_app::state::{ClipTab, InstrumentType, TrackElement, TransportElement, SPACE_ACTIONS};
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::{frame_at, mouse};
use crate::test_support::type_line;
use crate::test_whats_new::tests::{entry, with_isolated_home};
use crate::ui::hit::{KeyRoom, List, Target, ViewTab};

/// The app on a screen of a given size, driven by the mouse alone.
struct Walk {
    app: App,
    w: u16,
    h: u16,
}

impl Walk {
    fn frame(&mut self) {
        frame_at(&mut self.app, self.w, self.h);
    }

    /// A moment later: a message on the bottom bar has faded, and the
    /// hints are back to click.
    fn later(&mut self) {
        self.app.status_message = None;
        self.frame();
    }

    /// Where the last frame put something `wanted` picks, if it is on the
    /// screen: the first cell of it, top to bottom and left to right.
    fn find(&self, wanted: impl Fn(Target) -> bool) -> Option<(u16, u16)> {
        (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .find(|&(x, y)| self.app.mouse.hits.at(x, y).is_some_and(|(_, t)| wanted(t)))
    }

    fn spot(&self, target: Target) -> (u16, u16) {
        let (w, h) = (self.w, self.h);
        self.find(|t| t == target).unwrap_or_else(|| {
            panic!("{target:?} is not on the {w}x{h} screen:\n{}", crate::test_support::screen(&self.app, w, h))
        })
    }

    fn event(&mut self, kind: MouseEventKind, at: (u16, u16)) {
        mouse(&mut self.app, kind, at, KeyModifiers::NONE);
    }

    fn click_at(&mut self, at: (u16, u16)) {
        self.event(MouseEventKind::Down(MouseButton::Left), at);
        self.event(MouseEventKind::Up(MouseButton::Left), at);
        self.frame();
    }

    fn click(&mut self, target: Target) {
        // A hint is reached by moving the pointer down to the bar, which
        // puts the hints back where the line about the last thing pointed
        // at was — on the frame after the one that sees the pointer there.
        if matches!(target, Target::Key(..)) {
            self.event(MouseEventKind::Moved, (0, self.h - 1));
            self.frame();
            self.frame();
        }
        let at = self.spot(target);
        self.click_at(at);
    }

    /// Two clicks as a terminal reports them, with no frame between.
    fn double_at(&mut self, at: (u16, u16)) {
        for _ in 0..2 {
            self.event(MouseEventKind::Down(MouseButton::Left), at);
            self.event(MouseEventKind::Up(MouseButton::Left), at);
        }
        self.frame();
    }

    fn double(&mut self, target: Target) {
        let at = self.spot(target);
        self.double_at(at);
    }

    /// Press on `target`, drag `cells` to the right, let go.
    fn drag_right(&mut self, target: Target, cells: u16) {
        let (x, y) = self.spot(target);
        self.event(MouseEventKind::Down(MouseButton::Left), (x, y));
        let end = (x + cells).min(self.w - 1);
        for to in x + 1..=end {
            self.event(MouseEventKind::Drag(MouseButton::Left), (to, y));
        }
        self.event(MouseEventKind::Up(MouseButton::Left), (end, y));
        self.frame();
    }

    /// The `menu` button, then the row of the Space menu `key` names,
    /// wheeled into view on a screen too short to show every row.
    fn menu(&mut self, key: &str) {
        self.click(Target::Press(KeyCode::Char(' '), KeyModifiers::NONE));
        assert!(self.app.nav.space_menu.open, "the menu button did not open the menu");
        let row = SPACE_ACTIONS.iter().position(|(k, _, _)| *k == key).expect("no such menu row");
        for _ in 0..SPACE_ACTIONS.len() {
            if self.find(|t| t == Target::MenuRow(row)).is_some() {
                break;
            }
            let at = self.find(|t| matches!(t, Target::MenuRow(_))).expect("the menu has no rows");
            self.event(MouseEventKind::ScrollDown, at);
            self.frame();
        }
        self.click(Target::MenuRow(row));
    }

    /// `+ add`, a family, and a double click on the row `pick` builds.
    fn add(&mut self, family: Family, wanted: impl Fn(Pick) -> bool) {
        self.click(Target::Action(phosphor_app::state::SpaceAction::AddInstrument));
        assert!(self.app.nav.instrument_modal.open, "+ add did not open the add browser");
        let modal = &self.app.nav.instrument_modal;
        let at = modal.families().iter().position(|&f| f == family).expect("no such family");
        self.click(Target::Row(List::Families, at));
        let modal = &self.app.nav.instrument_modal;
        let items = modal.items(self.app.nav.add_plugins());
        let row = items.iter().position(|i| matches!(i, Item::Pick(p) if wanted(*p))).expect("nothing like that");
        self.double(Target::Row(List::Items, row));
        assert!(!self.app.nav.instrument_modal.open, "the double click did not add it");
    }

    /// A transport cell, from the top bar when it is drawn there, else
    /// from the menu.
    fn transport(&mut self, element: TransportElement, menu_key: &str) {
        match self.find(|t| t == Target::Transport(element)) {
            Some(at) => self.click_at(at),
            None => self.menu(menu_key),
        }
    }

    fn track(&self) -> &crate::state::TrackState {
        self.app.nav.current_track().expect("a track is selected")
    }
}

fn walk(w: u16, h: u16, folder: &std::path::Path) {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.browse_sessions = Some(folder.to_path_buf());
    app.nav.whats_new.show(vec![entry("9.9.9", "Something new", "A card to put away.")], "9.9.9");
    let mut walk = Walk { app, w, h };
    walk.frame();

    // The card: a click off it puts it away.
    let off = walk.find(|t| t == Target::Dismiss).expect("nothing off the card to click");
    walk.click_at(off);
    assert!(!walk.app.nav.whats_new.open, "a click off the card left it up at {w}x{h}");

    // Drums: a step sequencer, and a beat clicked into its grid.
    walk.add(Family::Tracks, |p| matches!(p, Pick::Sound { instrument: InstrumentType::Sequencer, .. }));
    let drums = walk.app.nav.track_cursor;
    assert!(walk.track().sequencer.is_some(), "no step sequencer at {w}x{h}");
    for (lane, step) in [(0, 0), (0, 4), (0, 8), (0, 12), (1, 4), (1, 12), (2, 2), (2, 6), (2, 10)] {
        walk.click(Target::Step(lane, step));
    }
    let pattern = walk.track().sequencer.as_deref().map(|s| *s.pattern()).expect("the sequencer");
    let on = |lane: usize| (0..16).filter(|&s| pattern.lanes[lane].steps[s].on).collect::<Vec<_>>();
    assert_eq!((on(0), on(1), on(2)), (vec![0, 4, 8, 12], vec![4, 12], vec![2, 6, 10]), "at {w}x{h}");

    // Play and stop.
    walk.click(Target::PlayStop);
    assert!(walk.app.engine.transport.is_playing(), "play did not play at {w}x{h}");
    walk.click(Target::PlayStop);
    assert!(!walk.app.engine.transport.is_playing(), "play did not stop at {w}x{h}");

    // A bass: a synth, and notes clicked into the piano roll — the first
    // one makes its clip.
    walk.add(Family::Synths, |p| matches!(p, Pick::Sound { instrument: InstrumentType::Synth, .. }));
    let bass = walk.app.nav.track_cursor;
    assert_ne!(bass, drums);
    // The drums' grid left the clip view on another tab: [piano] is a click.
    walk.click(Target::Tab(ViewTab::Main(ClipTab::PianoRoll)));
    for col in [0, 3, 6] {
        let Some(at) = walk.find(|t| matches!(t, Target::RollCell { col: c, .. } if c == col)) else {
            panic!("no roll cell at {w}x{h}:\n{}", crate::test_support::screen(&walk.app, w, h));
        };
        walk.click_at(at);
    }
    assert_eq!(walk.track().clips.len(), 1, "the first note made no clip at {w}x{h}");
    assert_eq!(walk.track().clips[0].notes.len(), 3, "at {w}x{h}");

    // A second clip, from a double click on the lane past the first.
    let first_end = walk.track().clips[0].start_tick + walk.track().clips[0].length_ticks;
    let ruler = walk.app.mouse.hits.find(Target::Ruler).expect("the bar numbers");
    let lane = walk.find(|t| t == Target::Track(bass, TrackElement::Label)).map(|(_, y)| y).expect("the bass's row");
    let past = (ruler.x..ruler.right())
        .find(|&x| {
            let free = walk.app.mouse.hits.at(x, lane).is_some_and(|(_, t)| t == Target::Track(bass, TrackElement::Label));
            free && walk.app.lane_tick_within(x).is_some_and(|tick| tick >= first_end)
        })
        .expect("an empty stretch of the bass's lane");
    walk.double_at((past, lane));
    assert_eq!(walk.track().clips.len(), 2, "a double click on an empty lane made no clip at {w}x{h}");
    assert!(walk.track().clips[1].start_tick >= first_end);

    // The loop: its cell or the menu's row, then the bar's enter turns it on.
    walk.transport(TransportElement::Loop, "spc+l");
    assert!(walk.app.nav.loop_editor.active, "the loop brace did not come up at {w}x{h}");
    walk.later();
    walk.click(Target::Key(KeyCode::Enter, KeyModifiers::NONE));
    assert!(walk.app.nav.loop_editor.enabled, "enter on the bar did not loop at {w}x{h}");
    walk.click(Target::Key(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!walk.app.nav.loop_editor.active);

    // Record: the new track came armed; rec, play, and the keyboard down
    // the piano roll's side is heard by the recorder.
    assert!(walk.track().armed, "a new track should come armed");
    walk.transport(TransportElement::Record, "spc+r");
    walk.click(Target::PlayStop);
    assert!(walk.app.recorder_takes_notes(), "rec and play did not record at {w}x{h}");
    let key = walk.find(|t| matches!(t, Target::PianoKey(KeyRoom::Roll, _))).expect("the roll's keys");
    let Some((_, Target::PianoKey(_, note))) = walk.app.mouse.hits.at(key.0, key.1) else { unreachable!() };
    walk.event(MouseEventKind::Down(MouseButton::Left), key);
    assert!(walk.app.nav.live_keys.holds(note), "the clicked key did not play at {w}x{h}");
    walk.event(MouseEventKind::Up(MouseButton::Left), key);
    assert!(!walk.app.nav.live_keys.holds(note), "the key went on sounding");
    walk.click(Target::PlayStop);
    walk.transport(TransportElement::Record, "spc+r");
    assert!(!walk.app.engine.transport.is_recording(), "rec did not switch off at {w}x{h}");

    // The tempo, dragged.
    let bpm = walk.app.nav.tempo_bpm;
    walk.drag_right(Target::Transport(TransportElement::Bpm), 4);
    assert!(walk.app.nav.tempo_bpm > bpm, "a drag on bpm did not raise it at {w}x{h}");

    // Mute and solo, and the drums' fader, dragged and then undone.
    walk.click(Target::Track(bass, TrackElement::Mute));
    assert!(walk.app.nav.tracks[bass].muted);
    walk.click(Target::Track(bass, TrackElement::Mute));
    walk.click(Target::Track(bass, TrackElement::Solo));
    assert!(walk.app.nav.tracks[bass].soloed);
    walk.click(Target::Track(bass, TrackElement::Solo));
    let volume = walk.app.nav.tracks[bass].volume;
    walk.drag_right(Target::Track(bass, TrackElement::Volume), 3);
    assert!(walk.app.nav.tracks[bass].volume > volume, "the fader did not drag at {w}x{h}");
    let undo = Target::Press(KeyCode::Char('u'), KeyModifiers::NONE);
    if walk.find(|t| t == undo).is_some() {
        walk.click(undo);
    } else {
        // Narrow: the menu's undo history, and its own u.
        walk.menu("spc+z");
        walk.click(Target::Key(KeyCode::Char('u'), KeyModifiers::NONE));
        walk.later();
        walk.click(Target::Key(KeyCode::Esc, KeyModifiers::NONE));
    }
    assert_eq!(walk.app.nav.tracks[bass].volume, volume, "undo did not take the fader back at {w}x{h}");

    // Save: the menu's row, a name typed, and the picker's enter clicked.
    walk.menu("spc+s");
    assert!(walk.app.nav.file_picker.open, "save opened no picker at {w}x{h}");
    type_line(&mut walk.app, "first beat");
    walk.frame();
    walk.click(Target::Key(KeyCode::Enter, KeyModifiers::NONE));
    assert!(!walk.app.nav.file_picker.open, "the picker's enter did not save at {w}x{h}");
    assert!(folder.join("first beat.phos").exists(), "no song saved at {w}x{h}");

    // Export: the menu's row opens the panel, and its esc closes it.
    walk.menu("spc+b");
    assert!(walk.app.nav.export.open, "export opened no panel at {w}x{h}");
    walk.click(Target::Key(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!walk.app.nav.export.open);
}

#[test]
fn a_beat_from_first_launch_to_a_saved_song_with_only_the_mouse() {
    with_isolated_home("click-a-beat", || {
        for (w, h) in [(120, 40), (60, 16)] {
            let folder = std::env::temp_dir().join(format!("phosphor-click-a-beat-{}-{w}x{h}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            walk(w, h, &folder);
            let _ = std::fs::remove_dir_all(&folder);
        }
    });
}

/// The menu, the undo buttons and `+ add` are on the screen at every size,
/// and each is its key: the same state after the click as after the key.
#[test]
fn the_buttons_are_their_keys_at_every_size() {
    for (w, h) in [(60, 16), (80, 24), (100, 16), (120, 40), (160, 45)] {
        let mut walk = Walk { app: App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false), w, h };
        walk.frame();
        walk.click(Target::Press(KeyCode::Char(' '), KeyModifiers::NONE));
        assert!(walk.app.nav.space_menu.open, "menu at {w}x{h}");
        let off = walk.find(|t| t == Target::Dismiss).expect("nothing off the menu");
        walk.click_at(off);
        assert!(!walk.app.nav.space_menu.open, "a click off the menu kept it up at {w}x{h}");
        walk.click(Target::Action(phosphor_app::state::SpaceAction::AddInstrument));
        assert!(walk.app.nav.instrument_modal.open, "+ add at {w}x{h}");
        walk.click(Target::Key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!walk.app.nav.instrument_modal.open, "the add browser's esc at {w}x{h}");
        let undo = walk.find(|t| t == Target::Press(KeyCode::Char('u'), KeyModifiers::NONE));
        assert_eq!(undo.is_some(), w >= 100, "undo's place at {w}x{h}");
    }

    // Undo and redo do what u and Ctrl+R do.
    let mut walk = Walk { app: App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false), w: 120, h: 40 };
    walk.app.create_instrument_track(InstrumentType::Synth);
    walk.frame();
    let track = walk.app.nav.track_cursor;
    walk.click(Target::Track(track, TrackElement::Mute));
    assert!(walk.app.nav.tracks[track].muted);
    walk.click(Target::Press(KeyCode::Char('u'), KeyModifiers::NONE));
    assert!(!walk.app.nav.tracks[track].muted, "undo did not undo");
    walk.click(Target::Press(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(walk.app.nav.tracks[track].muted, "redo did not redo");
}

/// A take recorded over bar 1 with a clip already at bar 8 lands as clip 1,
/// numbered by where it sits, and the engine is handed the track again in
/// that order, so what plays is what the screen shows.
#[test]
fn a_take_before_a_clip_is_numbered_by_its_place_and_the_engine_follows() {
    use phosphor_core::clip::{ClipSnapshot, NoteSnapshot};
    use phosphor_core::mixer::MixerCommand;
    let bar = 4 * phosphor_core::transport::Transport::PPQ;
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let track = app.nav.track_cursor;
    app.make_clip_on_lane(track, 7 * bar);
    let _ = app.drain_mixer_commands();
    let mixer = app.nav.tracks[track].mixer_id.expect("an instrument track");
    let notes = vec![NoteSnapshot::new(60, 100, 0, bar / 4)];
    let take = ClipSnapshot { track_id: mixer, clip_index: 1, start_tick: 0, length_ticks: bar, event_count: 2, notes, controls: Vec::new(), played: true };
    app.receive_take(take, true);

    let clips = &app.nav.tracks[track].clips;
    let shown: Vec<_> = clips.iter().map(|c| (c.number, c.start_tick, c.notes.len())).collect();
    assert_eq!(shown, [(1, 0, 1), (2, 7 * bar, 0)], "the take before the clip is not clip 1");
    let created: Vec<i64> = app
        .drain_mixer_commands()
        .into_iter()
        .filter_map(|c| match c {
            MixerCommand::CreateClip { start_tick, .. } => Some(start_tick),
            _ => None,
        })
        .collect();
    assert_eq!(created, [0, 7 * bar], "the engine's copy is not in the screen's order");
}

/// A double click on an empty lane makes a clip from the bar clicked,
/// shortened to the next clip and refused where there is no room, on a
/// group, a bus or an audio track — and one undo takes it away.
#[test]
fn a_double_click_on_an_empty_lane_makes_a_clip_there() {
    let mut walk = Walk { app: App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false), w: 120, h: 40 };
    walk.app.create_instrument_track(InstrumentType::Synth);
    walk.frame();
    let track = walk.app.nav.track_cursor;
    let bar = 4 * phosphor_core::transport::Transport::PPQ;
    walk.app.make_clip_on_lane(track, 5 * bar + 100);
    let clip = &walk.app.nav.tracks[track].clips[0];
    assert_eq!((clip.start_tick, clip.length_ticks), (5 * bar, 4 * bar), "from the bar clicked, four bars");
    walk.app.make_clip_on_lane(track, 3 * bar);
    let clip = &walk.app.nav.tracks[track].clips[0];
    assert_eq!((clip.start_tick, clip.length_ticks), (3 * bar, 2 * bar), "shortened to the next clip");
    let numbers: Vec<_> = walk.app.nav.tracks[track].clips.iter().map(|c| c.number).collect();
    assert_eq!(numbers, [1, 2], "clips are numbered by where they sit in the song");
    assert_eq!(walk.app.nav.track_element, TrackElement::Clip(0), "the new clip is not the one selected");
    walk.app.make_clip_on_lane(track, 6 * bar);
    assert_eq!(walk.app.nav.tracks[track].clips.len(), 2, "a clip on a clip");
    crate::test_support::press(&mut walk.app, KeyCode::Char('u'));
    assert_eq!(walk.app.nav.tracks[track].clips.len(), 1, "one u did not take the clip back");

    // The row under a clip is the clip's: a double click there opens it.
    // It is the clip's own target now, the underline a press takes hold of.
    walk.frame();
    let row = walk.find(|t| t == Target::Track(track, TrackElement::Label)).map(|(_, y)| y).expect("the row");
    let ruler = walk.app.mouse.hits.find(Target::Ruler).expect("the bar numbers");
    let under = (ruler.x..ruler.right())
        .find(|&x| walk.app.lane_tick_within(x).is_some_and(|t| (5 * bar..9 * bar).contains(&t)))
        .expect("a column over the clip");
    let bottom = (row..row + 3)
        .rev()
        .find(|&y| walk.app.mouse.hits.at(under, y).is_some_and(|(_, t)| t == Target::Track(track, TrackElement::Clip(0))))
        .expect("the row under the clip");
    walk.double_at((under, bottom));
    assert_eq!(walk.app.nav.tracks[track].clips.len(), 1, "a double click under a clip made another");
    assert_eq!(walk.app.nav.track_element, TrackElement::Clip(0), "it did not open the clip over it");

    walk.app.create_audio_track();
    let audio = walk.app.nav.track_cursor;
    walk.app.make_clip_on_lane(audio, 0);
    assert!(walk.app.nav.tracks[audio].clips.is_empty(), "an audio track took an empty MIDI clip");
    let bus = walk.app.nav.tracks.iter().position(crate::state::TrackState::is_bus).expect("a bus");
    walk.app.make_clip_on_lane(bus, 0);
    assert!(walk.app.nav.tracks[bus].clips.is_empty(), "a bus took a clip");
}
