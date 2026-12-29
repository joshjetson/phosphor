//! A clip dragged from one track to another: moved, or copied with Ctrl,
//! to the track and the beat under the pointer; refused where a paste is
//! refused; one undo step; called off by Esc; the rows scrolled when it is
//! held past them; and heard on its new track at once, nothing left
//! sounding on the old one.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::Rect;

use phosphor_app::state::{InstrumentType, Pane, TrackElement};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::mixer::{clip_snapshot_channel, Mixer};
use phosphor_core::transport::Transport;
use phosphor_core::engine::VuLevels;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::Clip;
use crate::test_clip_drag::{along, event, moved};
use crate::test_mouse::frame_at;
use crate::test_support::{press, press_ctrl};
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;
const BIG: (u16, u16) = (120, 40);
const SMALL: (u16, u16) = (60, 16);

/// Two synth tracks and an audio track, the first holding a one-bar clip
/// at bar 3, on a screen of `size` with the tracks pane focused.
struct Song {
    app: App,
    size: (u16, u16),
    a: usize,
    b: usize,
    audio: usize,
}

impl Song {
    fn new(size: (u16, u16)) -> Self {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        app.create_audio_track();
        let synths: Vec<usize> = (0..app.nav.tracks.len()).filter(|&i| app.nav.tracks[i].instrument_type.is_some()).collect();
        let audio = app.nav.tracks.iter().position(|t| t.is_audio()).expect("an audio track");
        let (a, b) = (synths[0], synths[1]);
        let notes = vec![NoteSnapshot::new(60, 100, 0, PPQ), NoteSnapshot::new(64, 100, 2 * PPQ, PPQ)];
        app.place_clip(a, Clip::of_notes(2 * BAR, BAR, notes));
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = a;
        app.nav.track_selected = false;
        app.nav.track_scroll = 0;
        let mut song = Self { app, size, a, b, audio };
        song.frame();
        song
    }

    fn frame(&mut self) {
        frame_at(&mut self.app, self.size.0, self.size.1);
    }

    /// The row a track is drawn in, header and lane.
    fn row(&self, track: usize) -> Rect {
        self.app.mouse.hits.tallest(Target::Track(track, TrackElement::Label)).unwrap_or_else(|| panic!("track {track} is not on the screen"))
    }

    /// A cell on the top row of a track's first clip, a few in from its start.
    fn on_clip(&self, track: usize) -> (u16, u16) {
        let rect = self.app.mouse.hits.find(Target::Track(track, TrackElement::Clip(0))).expect("the clip is not on the screen");
        (rect.x + 2, rect.y)
    }

    /// The clips of a track, as (start, length).
    fn clips(&self, track: usize) -> Vec<(i64, i64)> {
        self.app.nav.tracks[track].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect()
    }

    fn steps(&self) -> usize {
        self.app.nav.undo_stack.done().len()
    }

    fn status(&self) -> String {
        self.app.live_status().unwrap_or_default().to_string()
    }

    /// Press at `from` and drag cell by cell to `to`, the button held.
    fn hold(&mut self, from: (u16, u16), to: (u16, u16), modifiers: KeyModifiers) {
        event(&mut self.app, MouseEventKind::Down(MouseButton::Left), from, modifiers);
        self.drag_to(from, to, modifiers);
    }

    /// The pointer carried on from `from` to `to` with the button held, a
    /// frame drawn after each cell as the main loop draws them.
    fn drag_to(&mut self, from: (u16, u16), to: (u16, u16), modifiers: KeyModifiers) {
        let steps = from.0.abs_diff(to.0).max(from.1.abs_diff(to.1)).max(1);
        let lerp = |a: u16, b: u16, i: u16| (i32::from(a) + (i32::from(b) - i32::from(a)) * i32::from(i) / i32::from(steps)) as u16;
        for i in 1..=steps {
            event(&mut self.app, MouseEventKind::Drag(MouseButton::Left), (lerp(from.0, to.0, i), lerp(from.1, to.1, i)), modifiers);
            self.frame();
        }
    }

    fn release(&mut self, at: (u16, u16), modifiers: KeyModifiers) {
        event(&mut self.app, MouseEventKind::Up(MouseButton::Left), at, modifiers);
        self.frame();
    }

    /// The clip on track `a` carried `beats` along and onto `track`'s top
    /// row, and let go there. Answers the start it should land on.
    fn carry(&mut self, track: usize, beats: i64, modifiers: KeyModifiers) -> i64 {
        let from = self.on_clip(self.a);
        let to = (along(&self.app, from.0, beats), self.row(track).y);
        let start = 2 * BAR + moved(&self.app, from.0, to.0);
        self.hold(from, to, modifiers);
        self.release(to, modifiers);
        start
    }

    /// Make `track` frozen, as F leaves it.
    fn freeze(&mut self, track: usize) {
        self.app.nav.tracks[track].frozen = Some(phosphor_app::freeze::Frozen {
            path: "frozen.wav".into(),
            pcm: None,
            map: Arc::clone(&self.app.nav.tempo),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
    }
}

#[test]
fn a_clip_dragged_onto_another_track_moves_there_in_one_undo_step() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    let notes = song.app.nav.tracks[a].clips[0].notes.clone();
    let start = song.carry(b, 4, KeyModifiers::NONE);
    assert!(song.clips(a).is_empty(), "the clip stayed on its own track");
    assert_eq!(song.clips(b), vec![(start, BAR)]);
    assert_eq!(song.app.nav.tracks[b].clips[0].notes, notes, "the clip lost its notes");
    assert_eq!(song.steps(), 1, "the move is not one undo step");
    assert_eq!((song.app.nav.track_cursor, song.app.nav.track_element), (b, TrackElement::Clip(0)), "the clip is not selected where it landed");
    assert!(song.app.mouse.grab.is_none() && !song.app.nav.element_locked);
    let said = song.status();
    assert!(said.starts_with("clip moved to") && said.chars().count() <= 60, "{said}");

    press(&mut song.app, KeyCode::Char('u'));
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "u did not put the clip back");
    assert!(song.clips(b).is_empty());
    press_ctrl(&mut song.app, 'r');
    assert!(song.clips(a).is_empty());
    assert_eq!(song.clips(b), vec![(start, BAR)], "Ctrl+R did not move it again");
}

#[test]
fn a_ctrl_drag_onto_another_track_drops_a_copy_there() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    let start = song.carry(b, 8, KeyModifiers::CONTROL);
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "the original moved");
    assert_eq!(song.clips(b), vec![(start, BAR)]);
    assert_eq!(song.app.nav.tracks[b].clips[0].notes, song.app.nav.tracks[a].clips[0].notes);
    assert!(song.app.nav.tracks[b].clips[0].link.is_none(), "the copy is linked");
    assert!(song.app.yanked_clips.is_empty(), "the copy took the y/p clipboard");
    assert_eq!(song.steps(), 1);
    assert!(song.status().starts_with("clip copied to"), "{}", song.status());
    press(&mut song.app, KeyCode::Char('u'));
    assert!(song.clips(b).is_empty());
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)]);
}

/// Over a track that will not take the clip, the outline turns red and the
/// bar says why in a paste's words; let go there, nothing changes.
#[test]
fn a_track_that_will_not_take_the_clip_refuses_it_in_a_pastes_words() {
    let refused = |song: &mut Song, track: usize, modifiers: KeyModifiers, words: &str| {
        let a = song.a;
        let from = song.on_clip(a);
        let right = (along(&song.app, from.0, 4), from.1);
        song.hold(from, right, modifiers);
        // A row below the pane's comes in as the edge scroll brings it.
        while song.app.mouse.hits.find(Target::Track(track, TrackElement::Label)).is_none() {
            assert!(song.app.nav.scroll_rows(true), "track {track} never came into view");
            song.frame();
        }
        let to = (right.0, song.row(track).y);
        song.drag_to(right, to, modifiers);
        let grab = song.app.mouse.grab.as_ref().expect("the clip was let go");
        assert!(grab.refused && grab.ghost.is_some(), "no red outline over track {track}");
        assert_eq!(song.status(), words);
        song.release(to, modifiers);
        assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "the refused clip moved");
        assert_eq!(song.app.nav.tracks[track].clips.len(), 0, "track {track} took it");
        assert_eq!(song.steps(), 0);
        assert_eq!(song.status(), words);
        assert!(words.chars().count() <= 60);
    };
    for modifiers in [KeyModifiers::NONE, KeyModifiers::CONTROL] {
        let mut song = Song::new(BIG);
        let audio = song.audio;
        refused(&mut song, audio, modifiers, "notes go on instrument tracks \u{b7} this one plays recordings");
        let bus = song.app.nav.tracks.iter().position(|t| t.is_bus()).unwrap();
        refused(&mut song, bus, modifiers, "clips live on instrument and audio tracks");
        let master = song.app.nav.tracks.iter().rposition(|t| t.is_bus()).unwrap();
        refused(&mut song, master, modifiers, "clips live on instrument and audio tracks");
    }

    // Another clip where it would land is no refusal: the clip moved in
    // wins, the part of the other it covers cut away, as on its own lane.
    let mut song = Song::new(BIG);
    let b = song.b;
    song.app.place_clip(b, Clip::of_notes(2 * BAR, 4 * BAR, Vec::new()));
    song.frame();
    let a = song.a;
    let from = song.on_clip(a);
    let to = (along(&song.app, from.0, 4), song.row(b).y);
    let start = 2 * BAR + moved(&song.app, from.0, to.0);
    song.hold(from, to, KeyModifiers::NONE);
    assert!(!song.app.mouse.grab.as_ref().unwrap().refused, "a clip in the way turned the outline red");
    assert_eq!(song.status(), format!("move to {} synth at beat {} \u{b7} cuts clip 1", song.app.nav.row_tag(b), start / PPQ + 1));
    song.release(to, KeyModifiers::NONE);
    assert!(song.clips(a).is_empty());
    assert_eq!(song.clips(b), vec![(2 * BAR, start - 2 * BAR), (start, BAR), (start + BAR, 5 * BAR - start)]);
    assert_eq!(song.steps(), 1);
    press(&mut song.app, KeyCode::Char('u'));
    assert_eq!((song.clips(a), song.clips(b)), (vec![(2 * BAR, BAR)], vec![(2 * BAR, 4 * BAR)]), "u did not give the cut clip back");

    // A recording onto an instrument track.
    let mut song = Song::new(BIG);
    let (audio, b) = (song.audio, song.b);
    let take = phosphor_app::state::AudioTake { path: "a.wav".into(), pcm: None, skip: 32 };
    song.app.place_clip(audio, Clip::of_audio(2 * BAR, BAR, phosphor_app::state::AudioClip::of_take(take)));
    song.frame();
    let from = song.on_clip(audio);
    let to = (from.0, song.row(b).y);
    song.hold(from, to, KeyModifiers::NONE);
    assert_eq!(song.status(), "recordings go on audio tracks \u{b7} Space A makes one");
    song.release(to, KeyModifiers::NONE);
    assert_eq!(song.clips(audio), vec![(2 * BAR, BAR)]);
    assert!(song.clips(b).is_empty());
}

#[test]
fn a_group_takes_no_clip_dragged_onto_it() {
    let mut song = Song::new(BIG);
    // `g` on the second synth's row makes a group of it, above it.
    song.app.nav.track_cursor = song.b;
    press(&mut song.app, KeyCode::Char('g'));
    let group = song.app.nav.tracks.iter().position(|t| t.is_group()).expect("g made no group");
    song.a = song.app.nav.tracks.iter().position(|t| !t.clips.is_empty()).unwrap();
    song.app.nav.track_cursor = song.a;
    song.app.nav.track_selected = false;
    song.frame();
    let a = song.a;
    let from = song.on_clip(a);
    let to = (from.0, song.row(group).y);
    song.hold(from, to, KeyModifiers::NONE);
    assert_eq!(song.status(), "a group holds no clips \u{00b7} its tracks play the music");
    song.release(to, KeyModifiers::NONE);
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)]);
}

#[test]
fn a_frozen_track_asks_before_it_takes_the_clip() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    song.freeze(b);
    song.carry(b, 4, KeyModifiers::NONE);
    assert!(song.app.nav.confirm_modal.open, "a frozen track took the clip without asking");
    assert!(song.app.nav.confirm_modal.message.contains("is frozen"), "{}", song.app.nav.confirm_modal.message);
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)]);
    assert!(song.clips(b).is_empty());
}

#[test]
fn esc_while_carrying_calls_it_off() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    let from = song.on_clip(a);
    // Along its lane first — the clip waits where it was pressed, its
    // outline on its own lane at the beat under the pointer — then onto B.
    let along_lane = (along(&song.app, from.0, 4), from.1);
    song.hold(from, along_lane, KeyModifiers::NONE);
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "the clip moved before it was let go");
    let landing = song.app.mouse.grab.as_ref().and_then(|g| g.landing);
    assert_eq!(landing, Some((a, 2 * BAR + moved(&song.app, from.0, along_lane.0))), "no outline along its lane");
    let onto = (along_lane.0, song.row(b).y);
    song.drag_to(along_lane, onto, KeyModifiers::NONE);
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "the clip does not wait where it was pressed while carried");
    let row = song.row(b);
    let ghost = song.app.mouse.grab.as_ref().filter(|g| g.landing.is_some_and(|(t, _)| t == b)).and_then(|g| g.ghost);
    assert!(ghost.is_some_and(|r| (r.y, r.height) == (row.y, row.height)), "no outline over the whole of B's lane: {ghost:?}");
    assert!(song.status().starts_with(&format!("move to {} ", song.app.nav.row_tag(b))), "{}", song.status());
    press(&mut song.app, KeyCode::Esc);
    assert!(song.app.mouse.grab.is_none());
    song.release(onto, KeyModifiers::NONE);
    assert_eq!((song.clips(a), song.clips(b)), (vec![(2 * BAR, BAR)], Vec::new()));
    assert_eq!(song.steps(), 0);
    assert!(song.app.nav.undo_stack.undone().is_empty(), "the cancelled drag is on the redo list");
}

/// Along its lane, onto another track and back: the keys move it along
/// its lane again, from where it was pressed, as one step. Along, then
/// onto another track and let go: it lands at the beat under the pointer.
#[test]
fn along_then_across_and_back_again() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    let from = song.on_clip(a);
    let right = (along(&song.app, from.0, 4), from.1);
    let below = (right.0, song.row(b).y);
    let further = (along(&song.app, from.0, 8), from.1);
    song.hold(from, right, KeyModifiers::NONE);
    song.drag_to(right, below, KeyModifiers::NONE);
    song.drag_to(below, further, KeyModifiers::NONE);
    song.release(further, KeyModifiers::NONE);
    assert_eq!(song.clips(a), vec![(2 * BAR + moved(&song.app, from.0, further.0), BAR)]);
    assert!(song.clips(b).is_empty());
    assert_eq!(song.steps(), 1);

    let mut song = Song::new(BIG);
    let from = song.on_clip(a);
    let right = (along(&song.app, from.0, 4), from.1);
    let below = (along(&song.app, from.0, 6), song.row(b).y);
    song.hold(from, right, KeyModifiers::NONE);
    song.drag_to(right, below, KeyModifiers::NONE);
    song.release(below, KeyModifiers::NONE);
    assert!(song.clips(a).is_empty());
    assert_eq!(song.clips(b), vec![(2 * BAR + moved(&song.app, from.0, below.0), BAR)]);
    assert_eq!(song.steps(), 1, "along and across is more than one step");
    press(&mut song.app, KeyCode::Char('u'));
    assert_eq!(song.clips(a), vec![(2 * BAR, BAR)], "u did not put it back where it was pressed");
}

/// Over the track headers the outline keeps the beat it had and follows
/// the row: let go there, the clip lands on that row's track at that beat.
#[test]
fn over_the_headers_the_clip_keeps_its_beat_and_takes_the_row() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    let from = song.on_clip(a);
    let right = (along(&song.app, from.0, 4), from.1);
    song.hold(from, right, KeyModifiers::NONE);
    // Down onto B's lane, then a flick left along its row onto the header
    // in one report, as a fast hand sends it.
    let below = (right.0, song.row(b).y + 1);
    song.drag_to(right, below, KeyModifiers::NONE);
    let start = song.app.mouse.grab.as_ref().and_then(|g| g.landing).map(|(_, start)| start).unwrap();
    let header = (song.row(b).x + 3, below.1);
    event(&mut song.app, MouseEventKind::Drag(MouseButton::Left), header, KeyModifiers::NONE);
    song.frame();
    assert!(song.app.mouse.grab.as_ref().is_some_and(|g| g.landing == Some((b, start))), "the outline lost its beat over the headers");
    song.release(header, KeyModifiers::NONE);
    assert!(song.clips(a).is_empty());
    assert_eq!(song.clips(b), vec![(start, BAR)]);
}

/// The smallest screen shows one track: held under it, the rows scroll a
/// track at a time to bring the next in, and the clip lands there.
#[test]
fn held_past_the_rows_they_scroll_and_it_lands_on_the_track_brought_in() {
    let mut song = Song::new(SMALL);
    let (a, b) = (song.a, song.b);
    let row = song.row(a);
    assert!(song.app.mouse.hits.find(Target::Track(b, TrackElement::Label)).is_none(), "the second track shows already");
    let from = song.on_clip(a);
    let under = (from.0, row.bottom());
    song.hold(from, under, KeyModifiers::NONE);
    // Held there past the wait, the rows move on by one.
    for _ in 0..2 {
        if let Some(grab) = song.app.mouse.grab.as_mut() {
            grab.edge_due = Some(std::time::Instant::now() - std::time::Duration::from_millis(1));
        }
        song.app.settle_grab();
        song.frame();
        song.app.settle_grab();
        if song.app.mouse.hits.find(Target::Track(b, TrackElement::Label)).is_some() {
            break;
        }
    }
    assert!(song.app.nav.track_scroll > 0, "the rows did not scroll");
    // Up onto it and let go, through the main loop's own road: there the
    // pointer's moves are only followed, never handled as a key is.
    let onto = (from.0, song.row(b).y);
    let mouse = |kind, (column, row): (u16, u16)| {
        crossterm::event::Event::Mouse(crossterm::event::MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE })
    };
    let mut queue = (onto.1..under.1)
        .rev()
        .map(|y| mouse(MouseEventKind::Drag(MouseButton::Left), (onto.0, y)))
        .chain([mouse(MouseEventKind::Up(MouseButton::Left), onto)]);
    while song.app.drain_input(song.size, &mut || queue.next()) > 0 {
        song.frame();
    }
    assert!(song.clips(a).is_empty(), "the clip stayed: {}", song.status());
    assert_eq!(song.clips(b).len(), 1, "the clip did not land on the track brought in");
    assert_eq!(song.app.nav.track_cursor, b);

    // A pass over the edge on the way somewhere scrolls nothing.
    let mut song = Song::new(SMALL);
    let from = song.on_clip(a);
    song.hold(from, (from.0, row.bottom()), KeyModifiers::NONE);
    song.app.settle_grab();
    assert_eq!(song.app.nav.track_scroll, 0, "the rows scrolled before the wait was out");
}

/// A linked clip moved to another track keeps its link; a copy dragged
/// from it is a plain clip, as y and p make one.
#[test]
fn a_linked_clip_keeps_its_link_on_another_track() {
    let mut song = Song::new(BIG);
    let (a, b) = (song.a, song.b);
    song.app.nav.track_selected = true;
    song.app.nav.track_element = TrackElement::Clip(0);
    press(&mut song.app, KeyCode::Enter);
    press(&mut song.app, KeyCode::Char('D'));
    press(&mut song.app, KeyCode::Esc);
    song.app.nav.track_selected = false;
    song.frame();
    let link = song.app.nav.tracks[a].clips[0].link;
    assert!(link.is_some() && song.app.nav.tracks[a].clips[1].link == link, "D made no linked copy");
    song.carry(b, 0, KeyModifiers::NONE);
    assert_eq!(song.app.nav.tracks[b].clips[0].link, link, "the moved clip lost its link");
    assert_eq!(song.app.nav.tracks[a].clips[0].link, link);
}

/// Through the engine: a clip playing on one track, moved to another, is
/// heard there from its next note, and the old track falls silent — no
/// note left hanging on it.
#[test]
fn a_moved_clip_plays_on_its_new_track_and_nothing_sticks_on_the_old() {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    app.create_instrument_track(InstrumentType::Synth);
    let synths: Vec<usize> = (0..app.nav.tracks.len()).filter(|&i| app.nav.tracks[i].instrument_type.is_some()).collect();
    let (a, b) = (synths[0], synths[1]);
    // A note on every beat for eight bars, each held most of the beat.
    let notes = (0..32).map(|beat| NoteSnapshot::new(60, 110, beat * PPQ, PPQ * 3 / 4)).collect();
    app.place_clip(a, Clip::of_notes(0, 8 * BAR, notes));
    let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
    let (clip_tx, _clips) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 44_100, 64);
    let transport = app.engine.transport.clone();
    let mut run = |app: &App, seconds: f64| -> (f32, f32) {
        let mut out = vec![0.0f32; 64 * 2];
        let (mut la, mut lb) = (0.0f32, 0.0f32);
        let blocks = (seconds * 44_100.0 / 64.0) as usize;
        for n in 0..blocks {
            mixer.process(&mut out, &[], &transport);
            // The last quarter of the run is what is heard by then.
            if n >= blocks * 3 / 4 {
                la = la.max(app.nav.tracks[a].vu_levels().0);
                lb = lb.max(app.nav.tracks[b].vu_levels().0);
            }
        }
        (la, lb)
    };
    transport.play();
    let (la, lb) = run(&app, 1.0);
    assert!(la > 0.01 && lb < 1e-4, "before the move: a {la}, b {lb}");
    // The one road every clip lands by, as the drop takes it.
    let clip = app.nav.tracks[a].clips[0].clone();
    let landing = phosphor_app::state::clip_place::Landing { track: b, clip };
    assert!(app.land_clips(&[(a, 0)], vec![landing], None, "move clip").is_ok());
    let (_, lb) = run(&app, 1.0);
    assert!(lb > 0.01, "the moved clip is not heard on its new track: {lb}");
    // The old track's last note rings out its release, then nothing.
    let (la, lb) = run(&app, 4.0);
    assert!(la < 1e-5, "a note is left sounding on the track the clip left: {la}");
    assert!(lb > 0.01, "the moved clip stopped playing on its new track: {lb}");
}
