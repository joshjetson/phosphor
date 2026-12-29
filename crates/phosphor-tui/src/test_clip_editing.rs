//! Clips moved, copied, pasted and resized on the lanes, by every road a
//! clip lands by, against the rule all of them share: the clip you move
//! wins, the part of any other clip it lands on is cut away, one undo step
//! puts it all back — and a clip dragged passes over its neighbours to
//! land wherever it is let go, at every zoom and on the smallest screen.

use crossterm::event::{KeyCode, KeyModifiers};

use phosphor_app::state::{InstrumentType, Pane, TrackElement};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::Clip;
use crate::test_clip_drag::drag_on;
use crate::test_mouse::frame_at;
use crate::test_support::{press, press_ctrl, press_shift, press_with};
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;
pub(crate) const BIG: (u16, u16) = (140, 40);
pub(crate) const SMALL: (u16, u16) = (60, 16);

/// Two synth tracks, the tracks pane focused, nothing selected, on a
/// screen of `size`.
pub(crate) struct Lanes {
    pub(crate) app: App,
    pub(crate) size: (u16, u16),
    pub(crate) a: usize,
    pub(crate) b: usize,
}

/// A clip `bars` long from `start`, a note on every beat: whatever part
/// of it is left after a cut still says where in time it came from.
pub(crate) fn beats(start: i64, bars: i64, pitch: u8) -> Clip {
    let notes = (0..bars * 4).map(|b| NoteSnapshot::new(pitch, 100, b * PPQ, PPQ / 2)).collect();
    Clip::of_notes(start, bars * BAR, notes)
}

impl Lanes {
    pub(crate) fn new(size: (u16, u16)) -> Self {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        let synths: Vec<usize> = (0..app.nav.tracks.len()).filter(|&i| app.nav.tracks[i].instrument_type.is_some()).collect();
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = synths[0];
        app.nav.track_selected = false;
        app.nav.track_scroll = 0;
        let mut lanes = Self { app, size, a: synths[0], b: synths[1] };
        lanes.frame();
        lanes
    }

    pub(crate) fn frame(&mut self) {
        frame_at(&mut self.app, self.size.0, self.size.1);
    }

    pub(crate) fn lay(&mut self, track: usize, clip: Clip) {
        self.app.place_clip(track, clip);
        self.frame();
    }

    pub(crate) fn spans(&self, track: usize) -> Vec<(i64, i64)> {
        self.app.nav.tracks[track].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect()
    }

    /// Each clip's span and the song ticks its notes start on.
    pub(crate) fn music(&self, track: usize) -> Vec<((i64, i64), Vec<i64>)> {
        let clips = &self.app.nav.tracks[track].clips;
        clips.iter().map(|c| ((c.start_tick, c.length_ticks), c.notes.iter().map(|n| c.start_tick + n.start_tick).collect())).collect()
    }

    pub(crate) fn steps(&self) -> usize {
        self.app.nav.undo_stack.done().len()
    }

    pub(crate) fn status(&self) -> String {
        self.app.live_status().unwrap_or_default().to_string()
    }

    /// The cursor on clip `clip` of `track`, and Enter: held.
    pub(crate) fn hold(&mut self, track: usize, clip: usize) {
        self.select(track, clip);
        press(&mut self.app, KeyCode::Enter);
        assert!(self.app.nav.element_locked, "the clip would not be held");
    }

    /// The cursor on clip `clip` of `track`, selected but not held.
    pub(crate) fn select(&mut self, track: usize, clip: usize) {
        self.app.nav.track_cursor = track;
        self.app.nav.track_selected = true;
        self.app.nav.element_locked = false;
        self.app.nav.track_element = TrackElement::Clip(clip);
        self.app.nav.open_clip_view(track, clip);
    }

    /// The screen column song tick `tick` is drawn in.
    pub(crate) fn column(&self, tick: i64) -> u16 {
        let ruler = self.app.mouse.hits.find(Target::Ruler).unwrap();
        let view = self.app.nav.timeline.window(&self.app.nav.tempo);
        ruler.x + view.column(tick, usize::from(ruler.width)) as u16
    }

    /// The tick a column starts on.
    pub(crate) fn tick_at(&self, x: u16) -> i64 {
        let ruler = self.app.mouse.hits.find(Target::Ruler).unwrap();
        let view = self.app.nav.timeline.window(&self.app.nav.tempo);
        view.tick_at(usize::from(x - ruler.x), usize::from(ruler.width))
    }

    /// The top row of a track's lane.
    pub(crate) fn row(&self, track: usize) -> u16 {
        self.app.mouse.hits.tallest(Target::Track(track, TrackElement::Label)).expect("the track is not on the screen").y
    }

    /// A press on the top row of clip `clip` of `track`, a cell in from
    /// its start, dragged so the press point goes to the column of `to`.
    pub(crate) fn drag_clip(&mut self, track: usize, clip: usize, to: (usize, i64), modifiers: KeyModifiers) {
        let rect = self.app.mouse.hits.find(Target::Track(track, TrackElement::Clip(clip))).expect("the clip is not on the screen");
        let start = self.app.nav.tracks[track].clips[clip].start_tick;
        let from = (rect.x + 1, rect.y);
        let to = (from.0 + self.column(to.1) - self.column(start), self.row(to.0));
        drag_on(&mut self.app, self.size, from, to, modifiers);
    }
}

// ── The owner's case: past a neighbour ──

/// Where a drag of a clip from `start` by the columns between `from` and
/// `to` lands it: on the grid line nearest.
fn landing(lanes: &Lanes, start: i64, from: u16, to: u16) -> i64 {
    let grid = lanes.app.clip_grid();
    phosphor_app::state::razor::snap(grid, &lanes.app.nav.tempo, start + lanes.tick_at(to) - lanes.tick_at(from))
}

#[test]
fn a_clip_drags_past_its_neighbour_at_every_zoom_and_size() {
    for size in [BIG, SMALL] {
        for zoom in ["", "z", "Z", "ZZ"] {
            let mut lanes = Lanes::new(size);
            let a = lanes.a;
            for key in zoom.chars() {
                press(&mut lanes.app, KeyCode::Char(key));
            }
            // From the song's start, whatever the zoom turned the page to.
            lanes.app.nav.timeline.first_bar = 0;
            lanes.frame();
            lanes.lay(a, beats(0, 1, 60));
            lanes.lay(a, beats(2 * BAR, 1, 64));
            let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
            let from = rect.x;
            let to = from + lanes.column(6 * BAR) - lanes.column(0);
            let want = landing(&lanes, 0, from, to);
            let at = format!("{size:?} zoom {zoom:?}");
            assert!(want >= 3 * BAR, "{at}: the test drag does not reach past the neighbour ({want})");
            drag_on(&mut lanes.app, size, (from, rect.y), (to, rect.y), KeyModifiers::NONE);
            assert_eq!(lanes.spans(a), vec![(2 * BAR, BAR), (want, BAR)], "{at}: the clip did not pass its neighbour");
            assert_eq!(lanes.steps(), 1, "{at}: the drag is not one undo step");
            press(&mut lanes.app, KeyCode::Char('u'));
            assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, BAR)], "{at}: u did not put it back");
        }
    }
}

/// Back the other way too, and onto the neighbour's own bars: the clip
/// dropped there replaces it.
#[test]
fn a_clip_dropped_on_its_neighbour_replaces_it_and_one_undo_gives_it_back() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(4 * BAR, 1, 64));
    lanes.drag_clip(a, 1, (a, 0), KeyModifiers::NONE);
    assert_eq!(lanes.music(a), vec![((0, BAR), vec![0, PPQ, 2 * PPQ, 3 * PPQ])]);
    assert_eq!(lanes.app.nav.tracks[a].clips[0].notes[0].note, 64, "the dropped clip did not win");
    assert!(lanes.status().ends_with("replaced a clip"), "{}", lanes.status());
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (4 * BAR, BAR)]);
}

// ── The same rule on every road ──

/// The track's music after one road has laid a one-bar clip of pitch 72
/// on bar 2 of track A, over a four-bar clip from bar 1.
fn after(road: &str) -> Vec<((i64, i64), Vec<i64>)> {
    let mut lanes = Lanes::new(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(0, 4, 60));
    let x = beats(BAR, 1, 72);
    match road {
        "h" => {
            lanes.lay(a, Clip { start_tick: 6 * BAR, ..x });
            lanes.hold(a, 1);
            for _ in 0..64 {
                if lanes.app.nav.tracks[a].clips.iter().any(|c| c.start_tick == BAR && c.notes[0].note == 72) {
                    break;
                }
                press(&mut lanes.app, KeyCode::Char('h'));
            }
            press(&mut lanes.app, KeyCode::Esc);
        }
        "drop" => {
            lanes.lay(a, Clip { start_tick: 6 * BAR, ..x });
            lanes.drag_clip(a, 1, (a, BAR), KeyModifiers::NONE);
        }
        "across" => {
            lanes.lay(b, x);
            lanes.drag_clip(b, 0, (a, BAR), KeyModifiers::NONE);
        }
        "J" => {
            lanes.lay(b, x);
            lanes.hold(b, 0);
            let key = if a < b { 'K' } else { 'J' };
            press_shift(&mut lanes.app, key);
            press(&mut lanes.app, KeyCode::Esc);
        }
        "P" => {
            lanes.lay(b, x);
            lanes.select(b, 0);
            press(&mut lanes.app, KeyCode::Char('y'));
            lanes.app.nav.track_cursor = a;
            lanes.app.nav.track_element = TrackElement::Label;
            press_shift(&mut lanes.app, 'P');
        }
        "p" => {
            lanes.lay(b, x);
            lanes.select(b, 0);
            press(&mut lanes.app, KeyCode::Char('y'));
            lanes.app.engine.transport.set_position(BAR);
            lanes.app.nav.track_cursor = a;
            lanes.app.nav.track_element = TrackElement::Label;
            press(&mut lanes.app, KeyCode::Char('p'));
        }
        "copy" => {
            lanes.lay(b, x);
            lanes.drag_clip(b, 0, (a, BAR), KeyModifiers::CONTROL);
        }
        _ => unreachable!(),
    }
    assert_eq!(lanes.steps(), 1, "{road}: not one undo step");
    lanes.music(a).into_iter().filter(|((s, _), _)| *s < 4 * BAR).collect()
}

#[test]
fn every_road_a_clip_lands_by_cuts_the_same() {
    let want = vec![
        ((0, BAR), (0..4).map(|b| b * PPQ).collect::<Vec<_>>()),
        ((BAR, BAR), (4..8).map(|b| b * PPQ).collect()),
        ((2 * BAR, 2 * BAR), (8..16).map(|b| b * PPQ).collect()),
    ];
    for road in ["h", "drop", "across", "J", "P", "p", "copy"] {
        assert_eq!(after(road), want, "{road} cut differently");
    }
}

/// `d` lays its copy straight after the clip, over what is there, by the
/// same rule; and selects the copy, so `d` again makes a run.
#[test]
fn duplicate_cuts_by_the_same_rule_and_runs_on() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 72));
    lanes.lay(a, beats(BAR + PPQ, 4, 60));
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('d'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (BAR, BAR), (2 * BAR, 3 * BAR + PPQ)]);
    assert_eq!(lanes.status(), "clip duplicated \u{b7} cut a clip");
    press(&mut lanes.app, KeyCode::Char('d'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (BAR, BAR), (2 * BAR, BAR), (3 * BAR, 2 * BAR + PPQ)]);
}

/// A linked copy is the one clip a landing never cuts: the outline goes
/// red, the bar says how to free it, and the drop changes nothing.
#[test]
fn a_linked_copy_in_the_way_refuses_the_drop() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, Clip { link: Some(4), ..beats(2 * BAR, 1, 64) });
    lanes.lay(a, Clip { link: Some(4), ..beats(6 * BAR, 1, 64) });
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
    let to = rect.x + 1 + lanes.column(2 * BAR) - lanes.column(0);
    crate::test_clip_drag::event(&mut lanes.app, crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    crate::test_clip_drag::event(&mut lanes.app, crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left), (to, rect.y), KeyModifiers::NONE);
    assert!(lanes.app.mouse.grab.as_ref().is_some_and(|g| g.refused), "the outline is not red");
    assert_eq!(lanes.status(), "linked clip 2 is in the way \u{b7} c unlinks it");
    crate::test_clip_drag::event(&mut lanes.app, crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left), (to, rect.y), KeyModifiers::NONE);
    assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, BAR), (6 * BAR, BAR)]);
    assert_eq!(lanes.steps(), 0);
}

// ── The held clip's keys ──

/// A clip moved off the lanes' window by its keys is followed there.
#[test]
fn a_clip_moved_by_its_keys_stays_in_sight() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(14 * BAR, 1, 60));
    lanes.hold(a, 0);
    for _ in 0..16 {
        press(&mut lanes.app, KeyCode::Char('l'));
    }
    let view = lanes.app.nav.timeline.window(&lanes.app.nav.tempo);
    let c = &lanes.app.nav.tracks[a].clips[0];
    assert_eq!(c.start_tick, 18 * BAR);
    assert!(view.shows(c.start_tick, c.start_tick + c.length_ticks) && c.start_tick + c.length_ticks <= view.end_tick(), "the clip went off the lanes");
}

/// h at the song's start says so, rather than doing nothing in silence.
#[test]
fn a_clip_at_the_song_start_says_so() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('h'));
    assert_eq!(lanes.spans(a), vec![(0, BAR)]);
    assert_eq!(lanes.status(), "clip 1 is at the song's start");
}

/// A run of keys belongs to the clip it was pressed on, held once: let
/// go and hold another, and l moves that one — or hold the same one
/// again, and the next l is a step of its own.
#[test]
fn a_run_of_keys_ends_when_the_clip_is_let_go() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(4 * BAR, 1, 64));
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('l'));
    press(&mut lanes.app, KeyCode::Esc);
    lanes.hold(a, 1);
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.spans(a), vec![(PPQ, BAR), (4 * BAR + PPQ, BAR)], "the run carried over to the other clip");
    press_shift(&mut lanes.app, 'L');
    assert_eq!(lanes.spans(a), vec![(PPQ, BAR), (4 * BAR + PPQ, BAR + PPQ)], "the end key stretched the wrong clip");
    assert_eq!(lanes.steps(), 3);

    // The same clip let go and held again: two steps, two u.
    let mut lanes = Lanes::new(BIG);
    lanes.lay(a, beats(0, 1, 60));
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('l'));
    press(&mut lanes.app, KeyCode::Esc);
    press(&mut lanes.app, KeyCode::Enter);
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.spans(a), vec![(2 * PPQ, BAR)]);
    assert_eq!(lanes.steps(), 2, "two holds made one undo step");
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a), vec![(PPQ, BAR)]);
}

/// A take landing on the track while a clip is carried renumbers its
/// clips; the drop still moves the clip that was pressed.
#[test]
fn a_take_landing_mid_drag_never_moves_another_clip() {
    use crossterm::event::{MouseButton, MouseEventKind};
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(4 * BAR, 1, 60));
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
    let from = (rect.x + 1, rect.y);
    let to = (from.0 + lanes.column(8 * BAR) - lanes.column(4 * BAR), from.1);
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
    // A take before it: the pressed clip is clip 2 now.
    let before = lanes.app.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx: a });
    lanes.app.nav.tracks[a].clips.push(beats(0, 1, 48));
    lanes.app.nav.order_track_clips(a);
    lanes.app.nav.commit_undo_take(before);
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
    let pitches: Vec<(i64, u8)> = lanes.app.nav.tracks[a].clips.iter().map(|c| (c.start_tick, c.notes[0].note)).collect();
    assert_eq!(pitches, vec![(0, 48), (8 * BAR, 60)], "the drop moved the take, not the clip pressed");
}

/// Recordings and clips of notes held together go along, not across,
/// and the bar says why.
#[test]
fn mixed_clips_held_together_say_why_they_cannot_go_across() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.app.create_audio_track();
    let audio = lanes.app.nav.tracks.iter().position(|t| t.is_audio()).unwrap();
    let take = phosphor_app::state::AudioTake { path: "a.wav".into(), pcm: None, skip: 0 };
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(audio, Clip::of_audio(0, BAR, phosphor_app::state::AudioClip::of_take(take)));
    lanes.select(a, 0);
    lanes.app.nav.toggle_mark(audio, 0);
    press(&mut lanes.app, KeyCode::Enter);
    press_shift(&mut lanes.app, 'J');
    assert_eq!(lanes.status(), "audio and note clips can't share a track");
    assert_eq!(lanes.spans(a), vec![(0, BAR)]);
}

/// J and K take a held clip to the track below or above, past the rows
/// that cannot hold it, as one undo step for the run; a frozen track asks.
#[test]
fn j_and_k_take_a_held_clip_to_another_track() {
    let mut lanes = Lanes::new(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(2 * BAR, 1, 60));
    lanes.hold(a, 0);
    let (down, up) = if a < b { ('J', 'K') } else { ('K', 'J') };
    press_shift(&mut lanes.app, down);
    assert!(lanes.spans(a).is_empty());
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR)]);
    assert!(lanes.app.nav.element_locked && lanes.app.nav.track_cursor == b, "the clip is not held where it went");
    assert!(lanes.status().starts_with("clip moved to "), "{}", lanes.status());
    assert!(lanes.status().chars().count() <= 60);
    // Nothing below the last synth takes a clip of notes: it stays.
    press_shift(&mut lanes.app, down);
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR)]);
    press_shift(&mut lanes.app, up);
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.spans(a), vec![(2 * BAR + PPQ, BAR)]);
    press(&mut lanes.app, KeyCode::Esc);
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a), vec![(2 * BAR, BAR)], "J, K and l are more than two steps");

    // Onto a frozen track: asked first, nothing moved.
    let mut lanes = Lanes::new(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(2 * BAR, 1, 60));
    lanes.app.nav.tracks[b].frozen = Some(phosphor_app::freeze::Frozen {
        path: "frozen.wav".into(),
        pcm: None,
        map: std::sync::Arc::clone(&lanes.app.nav.tempo),
        chords: None,
        sounds_until: 0.0,
        keys: None,
        keys_changed: false,
    });
    lanes.hold(a, 0);
    press_shift(&mut lanes.app, if a < b { 'J' } else { 'K' });
    assert!(lanes.app.nav.confirm_modal.open, "a frozen track took the clip without asking");
    assert_eq!(lanes.spans(a), vec![(2 * BAR, BAR)]);
    assert!(lanes.spans(b).is_empty());
}

/// Shift and the arrows are J and K too.
#[test]
fn shift_and_the_arrows_move_a_held_clip_across() {
    let mut lanes = Lanes::new(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(2 * BAR, 1, 60));
    lanes.hold(a, 0);
    press_with(&mut lanes.app, if a < b { KeyCode::Down } else { KeyCode::Up }, KeyModifiers::SHIFT);
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR)]);
}

/// A stretch into a neighbour stops once against it, then covers it; the
/// shrink back gives the neighbour back whole. A trim the same from the
/// other side.
#[test]
fn an_edge_grows_into_a_neighbour_after_one_stop_and_gives_it_back() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(BAR + PPQ / 2, 1, 64));
    lanes.hold(a, 0);
    press_shift(&mut lanes.app, 'L');
    assert_eq!(lanes.spans(a), vec![(0, BAR + PPQ / 2), (BAR + PPQ / 2, BAR)], "the end did not stop on the neighbour");
    assert_eq!(lanes.status(), "clip 1 meets clip 2 \u{b7} L again covers it");
    press_shift(&mut lanes.app, 'L');
    assert_eq!(lanes.spans(a), vec![(0, BAR + PPQ), (BAR + PPQ, BAR - PPQ / 2)]);
    press_shift(&mut lanes.app, 'H');
    press_shift(&mut lanes.app, 'H');
    assert_eq!(lanes.spans(a), vec![(0, BAR), (BAR + PPQ / 2, BAR)], "the neighbour was not given back whole");

    let mut lanes = Lanes::new(BIG);
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(2 * BAR, 1, 64));
    lanes.hold(a, 1);
    for _ in 0..5 {
        press_ctrl(&mut lanes.app, 'h');
    }
    assert_eq!(lanes.spans(a), vec![(0, BAR - PPQ), (BAR - PPQ, 2 * BAR + PPQ)]);
    assert_eq!(lanes.music(a)[1].1.first(), Some(&(2 * BAR)), "the music did not keep its place in time");
}

/// Shift+H on a clip already shorter than a step of the grid — a
/// sixteenth left by the razor — never grows it.
#[test]
fn shrinking_a_short_clip_never_grows_it() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, Clip::of_notes(0, PPQ / 4, Vec::new()));
    lanes.hold(a, 0);
    press_shift(&mut lanes.app, 'H');
    assert_eq!(lanes.spans(a), vec![(0, PPQ / 4)], "a shrink grew the clip");
}

/// An edge dragged by the mouse over a neighbour cuts it, and gives it
/// back whole when the pointer comes back — one undo step for the drag.
#[test]
fn an_edge_dragged_over_a_neighbour_gives_it_back_on_the_way_back() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 2, 60));
    lanes.lay(a, beats(2 * BAR, 2, 64));
    let edge = lanes.app.mouse.hits.find(Target::ClipEdge(a, 0, crate::ui::hit::Edge::Right)).expect("no handle");
    let from = (edge.x, edge.y);
    let past = from.0 + lanes.column(3 * BAR) - lanes.column(2 * BAR);
    let ev = |lanes: &mut Lanes, kind, at| crate::test_clip_drag::event(&mut lanes.app, kind, at, KeyModifiers::NONE);
    use crossterm::event::{MouseButton, MouseEventKind};
    ev(&mut lanes, MouseEventKind::Down(MouseButton::Left), from);
    for x in from.0..=past {
        ev(&mut lanes, MouseEventKind::Drag(MouseButton::Left), (x, from.1));
    }
    assert_eq!(lanes.spans(a).len(), 2);
    assert!(lanes.spans(a)[1].0 > 2 * BAR, "the stretch did not cut its neighbour: {:?}", lanes.spans(a));
    for x in (from.0..past).rev() {
        ev(&mut lanes, MouseEventKind::Drag(MouseButton::Left), (x, from.1));
    }
    ev(&mut lanes, MouseEventKind::Up(MouseButton::Left), from);
    assert_eq!(lanes.spans(a)[1], (2 * BAR, 2 * BAR), "the neighbour was chewed");
    assert!(lanes.steps() <= 1);
}

/// Held at the lanes' right end, a dragged clip brings the song past it.
#[test]
fn a_drag_held_at_the_lanes_end_scrolls_the_song() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
    let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
    let end = (ruler.right() - 1, rect.y);
    use crossterm::event::{MouseButton, MouseEventKind};
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE);
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Drag(MouseButton::Left), end, KeyModifiers::NONE);
    for _ in 0..3 {
        if let Some(grab) = lanes.app.mouse.grab.as_mut() {
            grab.edge_due = Some(std::time::Instant::now() - std::time::Duration::from_millis(1));
        }
        lanes.app.settle_grab();
        lanes.frame();
    }
    assert!(lanes.app.nav.timeline.first_bar > 0, "the song did not scroll under the clip");
    // The clock stopped here: no further bar scrolls in however long a busy
    // machine takes to get to the release, which a real 100 ms step did
    // between this settle and the release on a loaded test run.
    if let Some(grab) = lanes.app.mouse.grab.as_mut() {
        grab.edge_due = Some(std::time::Instant::now() + std::time::Duration::from_secs(3600));
    }
    // The outline caught up with the last bar brought in.
    lanes.app.settle_grab();
    let landing = lanes.app.mouse.grab.as_ref().and_then(|g| g.landing).map(|(_, s)| s).unwrap();
    crate::test_clip_drag::event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), end, KeyModifiers::NONE);
    assert_eq!(lanes.spans(a), vec![(landing, BAR)]);
    assert!(landing >= 16 * BAR, "it did not land in the bars brought in: {landing}");
}

// ── What is heard is what is played ──

/// After a run of edits made by the keys and the mouse — covers, cuts,
/// a move across, a paste, a duplicate — an export of the song is what
/// the engine those edits were sent to plays, sample for sample, and no
/// note is left hanging.
#[test]
fn after_the_edits_an_export_is_what_playback_plays() {
    use phosphor_app::render::{self, Progress, Song, Span};
    use phosphor_core::mixer::Mixer;

    let mut lanes = Lanes::new(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(a, beats(0, 4, 60));
    lanes.lay(a, beats(6 * BAR, 1, 67));
    lanes.lay(b, beats(BAR, 2, 55));
    // Moved over the long clip by the mouse, then a held clip across.
    lanes.drag_clip(a, 1, (a, BAR + PPQ), KeyModifiers::NONE);
    lanes.hold(b, 0);
    press_shift(&mut lanes.app, if a < b { 'K' } else { 'J' });
    press(&mut lanes.app, KeyCode::Char('l'));
    press(&mut lanes.app, KeyCode::Esc);
    // Yanked, pasted over, duplicated over.
    lanes.select(a, 0);
    press(&mut lanes.app, KeyCode::Char('y'));
    lanes.app.engine.transport.set_position(5 * BAR);
    lanes.app.nav.track_cursor = b;
    lanes.app.nav.track_element = TrackElement::Label;
    press(&mut lanes.app, KeyCode::Char('p'));
    lanes.select(a, 0);
    press(&mut lanes.app, KeyCode::Char('d'));
    lanes.app.engine.transport.set_position(0);

    let rate = 44_100;
    let commands = lanes.app.drain_mixer_commands();
    let tempo = lanes.app.engine.transport.tempo_bpm();
    let mut live = render::Engine::with_mixer(rate, render::BLOCK, tempo, |rx, vu, takes| Mixer::new(rx, vu, takes, rate, render::BLOCK));
    for command in commands {
        live.send(command);
    }
    while live.queued() > 0 {
        live.block(0, &[]);
    }
    live.transport.play();
    let end = phosphor_app::timeline::song_end(&lanes.app.nav.tracks).expect("the song has an end");
    let last_bar = lanes.app.nav.tempo.prev_bar_line(end);
    let compared = lanes.app.nav.tempo.frames_between(0, last_bar, rate) as usize * 2;
    let mut played = Vec::new();
    while played.len() < compared {
        played.extend_from_slice(live.block(render::BLOCK, &[]));
    }
    played.truncate(compared);
    assert!(played.iter().filter(|s| s.abs() > 0.01).count() > compared / 10, "playback was mostly silence");
    let song = Song::of(&lanes.app.nav);
    let mut exported = Vec::new();
    render::render(&song, Span { start: 0, end, tail: true }, rate, 1, &Progress::default(), |block| {
        exported.extend_from_slice(block);
        Ok(())
    })
    .expect("the export finishes");
    exported.truncate(compared);
    let first_difference = played.iter().zip(&exported).position(|(x, y)| x.to_bits() != y.to_bits());
    assert_eq!(first_difference, None, "the export left playback here");
}

/// On a grid finer than a beat each press of `l` moves the held clip a
/// step, and the bar says where it went: the place to the sixteenth off
/// the beat, where "beat 9" read the same for four presses running.
#[test]
fn a_clip_moved_off_the_beat_says_where_it_went() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(2 * BAR, 1, 60));
    lanes.select(a, 0);
    // auto → bar → 1/2 → beat → 1/8 → 1/16
    for _ in 0..5 {
        press(&mut lanes.app, KeyCode::Char('`'));
    }
    assert!(lanes.status().starts_with("grid 1/16"), "{}", lanes.status());
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.spans(a), vec![(2 * BAR + PPQ / 4, BAR)]);
    assert_eq!(lanes.status(), "clip moved to 3.1.2");
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.status(), "clip moved to 3.1.3");
    press(&mut lanes.app, KeyCode::Char('l'));
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.spans(a), vec![(2 * BAR + PPQ, BAR)]);
    assert_eq!(lanes.status(), "clip moved to beat 10", "a whole beat still reads as one");
}

/// A clip number typed on a track's row and then Enter jumps to that clip
/// at once, and the Enter is not also a press of the cell the cursor was
/// on — the follow cell here, which it used to step on.
#[test]
fn enter_after_a_clip_number_jumps_to_the_clip() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    lanes.lay(a, beats(2 * BAR, 1, 62));
    lanes.select(a, 0);
    lanes.app.nav.track_element = TrackElement::Follow;
    let follow = lanes.app.nav.tracks[a].follow;
    press(&mut lanes.app, KeyCode::Char('2'));
    press(&mut lanes.app, KeyCode::Enter);
    assert_eq!(lanes.app.nav.track_element, TrackElement::Clip(1), "Enter did not take the typed number");
    assert_eq!(lanes.app.nav.tracks[a].follow, follow, "the Enter also stepped the follow cell");
    assert!(!lanes.app.nav.element_locked);
    // The next Enter is an ordinary one: it holds the clip it jumped to.
    press(&mut lanes.app, KeyCode::Enter);
    assert!(lanes.app.nav.element_locked);
}
