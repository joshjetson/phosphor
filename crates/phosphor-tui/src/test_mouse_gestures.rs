//! The mouse's later gestures: the sampler's markers and cuts dragged, Esc
//! calling a drag off, a clip copied by a Ctrl or Alt drag, and the pads'
//! and the step grid's knobs. Each does what its keys do — the same state,
//! one undo step — and Esc leaves everything exactly as the press found it.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use phosphor_app::sampler::knobs::PadKnob;
use phosphor_app::sampler::trim::NudgeUnit;
use phosphor_app::sampler::SamplerState;
use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane, SeqBand, TrackElement};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::test_mouse::{click, double_click, frame, mouse, spot};
use crate::test_mouse_edit::{beats_along, cell, clip, drag, find, freeze, grid_app, lanes_app, notes, roll_app, steps};
use crate::test_support::press;
use crate::ui::hit::{Control, Target};
use crate::ui::{wave_column, wave_frame};

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;

// ── The sampler ──

/// A sampler track with `data` on C4 at 48 kHz, its pads tab in front.
fn pads_app(data: Vec<f32>) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Sampler);
    let track = app.nav.track_cursor;
    let pad = SamplerState::pad_of_note(60).unwrap();
    let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: 48_000.0 });
    let sampler = app.nav.tracks[track].sampler.as_deref_mut().unwrap();
    sampler.add_wav_layer(pad, "a.wav".into(), pcm).unwrap();
    sampler.cursor = pad;
    app.nav.clip_view_visible = true;
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::Pads;
    frame(&mut app);
    app
}

fn sampler(app: &App) -> &SamplerState {
    app.nav.current_track().unwrap().sampler.as_deref().unwrap()
}

/// The layer under the cursor's start and end.
fn region(app: &App) -> (u64, u64) {
    let layer = &sampler(app).edited().unwrap().layers[0];
    (layer.start_frame, layer.end_frame)
}

/// The trim strip open on a recording a millisecond a column, the unit
/// at a millisecond: one column of a drag is one press of h or l.
pub(crate) fn trim_app() -> App {
    let mut app = pads_app(vec![0.5; 4_800]);
    press(&mut app, KeyCode::Char('t'));
    frame(&mut app);
    let width = usize::from(app.mouse.hits.find(Target::Wave).expect("no waveform").width);
    let frames = width * 48;
    let track = app.nav.track_cursor;
    let layer = &mut app.nav.tracks[track].sampler.as_deref_mut().unwrap().edited_mut().unwrap().layers[0];
    // All above zero: no crossing for the snap to find.
    layer.pcm = Some(Arc::new(SamplePcm { data: vec![0.5; frames], channels: 1, sample_rate: 48_000.0 }));
    (layer.start_frame, layer.end_frame) = (0, frames as u64);
    app.nav.clip_view.sampler.trim.as_mut().unwrap().unit = NudgeUnit::OneMs;
    frame(&mut app);
    app
}

/// The waveform's column `column`, on its top row.
fn wave_at(app: &App, column: u16) -> (u16, u16) {
    let rect = app.mouse.hits.find(Target::Wave).unwrap();
    (rect.x + column, rect.y)
}

fn wave_width(app: &App) -> u16 {
    app.mouse.hits.find(Target::Wave).unwrap().width
}

/// Press at `from`, drag to `to`, and keep the button down.
fn hold(app: &mut App, from: (u16, u16), to: (u16, u16), modifiers: KeyModifiers) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), from, modifiers);
    mouse(app, MouseEventKind::Drag(MouseButton::Left), to, modifiers);
}

#[test]
fn dragging_a_trim_marker_is_its_keys_a_column_a_press() {
    let mut dragged = trim_app();
    let from = wave_at(&dragged, 0);
    drag(&mut dragged, MouseButton::Left, from, &[(from.0 + 5, from.1)], KeyModifiers::NONE);
    let mut keyed = trim_app();
    for _ in 0..5 {
        press(&mut keyed, KeyCode::Char('l'));
    }
    assert_eq!(region(&dragged), (5 * 48, region(&dragged).1));
    assert_eq!(region(&dragged), region(&keyed));
    assert_eq!(steps(&dragged), 1, "the drag was more than one step");

    // The end, from its own marker in the last column.
    let mut dragged = trim_app();
    let last = wave_width(&dragged) - 1;
    let from = wave_at(&dragged, last);
    drag(&mut dragged, MouseButton::Left, from, &[(from.0 - 3, from.1)], KeyModifiers::NONE);
    let mut keyed = trim_app();
    for _ in 0..3 {
        press(&mut keyed, KeyCode::Char('H'));
    }
    assert_eq!(region(&dragged), region(&keyed));
    assert_eq!(steps(&dragged), 1);
    press(&mut dragged, KeyCode::Char('u'));
    assert_eq!(region(&dragged), region(&trim_app()));
}

#[test]
fn a_press_away_from_the_markers_brings_the_nearer_one() {
    let mut app = trim_app();
    let at = wave_at(&app, 10);
    drag(&mut app, MouseButton::Left, at, &[], KeyModifiers::NONE);
    assert_eq!(region(&app).0, 10 * 48, "the start did not come to the press");
    let width = u64::from(wave_width(&app));
    assert_eq!(region(&app).1, width * 48, "the end moved too");
    assert!(app.nav.clip_view.sampler.trim.is_some(), "the strip closed");
}

#[test]
fn esc_calls_a_trim_drag_off() {
    let mut app = trim_app();
    let before = region(&app);
    let from = wave_at(&app, 0);
    hold(&mut app, from, (from.0 + 7, from.1), KeyModifiers::NONE);
    assert_eq!(region(&app).0, 7 * 48);
    press(&mut app, KeyCode::Esc);
    assert_eq!(region(&app), before, "esc kept the drag");
    assert_eq!(steps(&app), 0);
    assert!(!app.nav.undo_stack.can_redo(), "the cancelled drag can be redone");
    assert!(app.nav.clip_view.sampler.trim.is_some(), "esc closed the strip as well");
    assert_eq!(app.live_status(), Some("drag cancelled \u{00b7} nothing changed"));
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (from.0 + 9, from.1), KeyModifiers::NONE);
    assert_eq!(region(&app), before, "the button coming up moved it after all");
}

/// Four hits a quarter second apart, each a 1 kHz tone dying away, in a
/// second at 48 kHz: four cuts. The unit at a single sample, where a cut
/// lands exactly where it is put, with no snap.
fn chop_app() -> App {
    let data = (0..48_000)
        .map(|i: usize| {
            let t = (i % 12_000) as f32 / 48_000.0;
            0.8 * (std::f32::consts::TAU * 1_000.0 * t).sin() * (-t / 0.05).exp()
        })
        .collect();
    let mut app = pads_app(data);
    press(&mut app, KeyCode::Char('c'));
    app.nav.sampler_chop.as_deref_mut().expect("the chop screen did not open").unit = NudgeUnit::Sample;
    frame(&mut app);
    app
}

fn cuts(app: &App) -> Vec<phosphor_app::sampler::chop::markers::Marker> {
    app.nav.chop_here().unwrap().plan.cuts().to_vec()
}

fn cut_column(app: &App, cut: usize) -> u16 {
    let frames = app.nav.chop_here().unwrap().plan.pcm().frames();
    let width = usize::from(wave_width(app));
    wave_column(cuts(app)[cut].frame, frames, width) as u16
}

#[test]
fn dragging_a_cut_moves_it_and_esc_puts_it_back() {
    let mut app = chop_app();
    assert!(cuts(&app).len() >= 3, "{:?}", cuts(&app));
    let column = cut_column(&app, 1);
    let from = wave_at(&app, column);
    drag(&mut app, MouseButton::Left, from, &[(from.0 + 3, from.1)], KeyModifiers::NONE);
    let frames = app.nav.chop_here().unwrap().plan.pcm().frames();
    let width = usize::from(wave_width(&app));
    let cut = cuts(&app)[1];
    assert_eq!(cut.frame, wave_frame(usize::from(column) + 3, frames, width));
    assert!(cut.pinned, "a moved cut was not pinned");
    assert_eq!(app.nav.chop_here().unwrap().plan.selected, 1, "its slice is not the one under the cursor");

    // Called off: every cut as it was, pinned or not, and the cursor on
    // the slice and the row it was on.
    let mut app = chop_app();
    press(&mut app, KeyCode::Char('j'));
    let before = cuts(&app);
    let cursor = |app: &App| app.nav.chop_here().map(|c| (c.plan.selected, c.row));
    let was = cursor(&app);
    let from = wave_at(&app, cut_column(&app, 2));
    hold(&mut app, from, (from.0 - 4, from.1), KeyModifiers::NONE);
    assert_ne!(cuts(&app), before);
    assert_ne!(cursor(&app), was, "the press did not pick the cut");
    press(&mut app, KeyCode::Esc);
    assert_eq!(cuts(&app), before, "esc kept the drag");
    assert_eq!(cursor(&app), was, "esc left the cursor on the cut");
    assert!(app.nav.chop_here().is_some(), "esc threw the chop away as well");
}

#[test]
fn a_click_between_cuts_picks_that_slice() {
    let mut app = chop_app();
    let between = (cut_column(&app, 2) + cut_column(&app, 3)) / 2;
    let at = wave_at(&app, between);
    drag(&mut app, MouseButton::Left, at, &[], KeyModifiers::NONE);
    let chop = app.nav.chop_here().unwrap();
    assert_eq!(chop.plan.selected, 2);
    assert_eq!(chop.current(), phosphor_app::sampler::chop::controls::ChopRow::Cuts);
    assert_eq!(cuts(&app), cuts(&chop_app()), "a click moved a cut");
}

// ── Esc in the other editors ──

#[test]
fn esc_takes_back_a_note_drawn_and_stretched() {
    let mut app = roll_app(&[(60, 0, PPQ / 2)]);
    let before = notes(&app);
    let from = cell(&app, 3, 64);
    hold(&mut app, from, (from.0 + 4, from.1), KeyModifiers::NONE);
    assert_ne!(notes(&app), before, "the press drew nothing");
    press(&mut app, KeyCode::Esc);
    assert_eq!(notes(&app), before, "the drawn note stayed");
    assert_eq!(steps(&app), 0);
    assert!(!app.nav.undo_stack.can_redo());
}

#[test]
fn esc_puts_a_dragged_clip_back_and_lets_it_go() {
    let mut app = lanes_app();
    let track = app.nav.track_cursor;
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 8);
    hold(&mut app, from, (to, from.1), KeyModifiers::NONE);
    // The clip waits as an outline goes: nothing lands before the drop.
    assert_eq!(clip(&app), (2 * BAR, BAR));
    assert_eq!(app.mouse.grab.as_ref().and_then(|g| g.landing), Some((track, 4 * BAR)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(clip(&app), (2 * BAR, BAR));
    assert!(!app.nav.element_locked, "the clip is still held");
    assert_eq!(steps(&app), 0);
    assert!(!app.nav.undo_stack.can_redo());
}

/// A take recorded while the button is down — a loop pass landing — is
/// never thrown away by Esc. A clip carried has changed nothing before
/// its drop, so Esc calls the drag off and the take stays.
#[test]
fn esc_keeps_a_drag_a_take_landed_in() {
    let mut app = lanes_app();
    let track = app.nav.track_cursor;
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 4);
    hold(&mut app, from, (to, from.1), KeyModifiers::NONE);
    let before = app.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx: track });
    let mut take = app.nav.tracks[track].clips[0].clone();
    (take.start_tick, take.number) = (8 * BAR, 2);
    app.nav.tracks[track].clips.push(take);
    app.nav.commit_undo_take(before);
    press(&mut app, KeyCode::Esc);
    assert!(app.mouse.grab.is_none(), "the drag is still held");
    assert_eq!(clips(&app), vec![(2 * BAR, BAR), (8 * BAR, BAR)], "the take was lost, or the drag landed");
    assert_eq!(app.live_status(), Some("drag cancelled \u{00b7} nothing changed"));
    assert!(app.nav.undo_stack.top_is_take(), "the take is not on the stack");
}

#[test]
fn another_key_mid_drag_keeps_it() {
    let mut app = lanes_app();
    let track = app.nav.track_cursor;
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 4);
    hold(&mut app, from, (to, from.1), KeyModifiers::NONE);
    press(&mut app, KeyCode::Char('j'));
    // j on a selected track moves to the next track now; the clip it put
    // down stays on its own.
    let c = &app.nav.tracks[track].clips[0];
    assert_eq!((c.start_tick, c.length_ticks), (3 * BAR, BAR));
    assert_eq!(steps(&app), 1);
}

// ── A clip copied by dragging ──

fn clips(app: &App) -> Vec<(i64, i64)> {
    let mut all: Vec<_> = app.nav.current_track().unwrap().clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect();
    all.sort_unstable();
    all
}

/// Ctrl (or Alt) and the clip dragged `beats` along its lane.
fn copy_drag(app: &mut App, beats: i64, modifiers: KeyModifiers) {
    let track = app.nav.track_cursor;
    let from = find(app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(app, from.0, beats);
    drag(app, MouseButton::Left, from, &[(to, from.1)], modifiers);
}

/// The clip held and `key` pressed on it, as the keys copy it.
fn keyed_copy(app: &mut App, key: char) {
    press(app, KeyCode::Enter);
    app.nav.track_element = TrackElement::Clip(0);
    press(app, KeyCode::Enter);
    press(app, KeyCode::Char(key));
}

#[test]
fn a_ctrl_drag_drops_a_copy_as_d_lays_one() {
    let mut dragged = lanes_app();
    copy_drag(&mut dragged, 4, KeyModifiers::CONTROL);
    let mut keyed = lanes_app();
    keyed_copy(&mut keyed, 'd');
    assert_eq!(clips(&dragged), vec![(2 * BAR, BAR), (3 * BAR, BAR)]);
    assert_eq!(clips(&dragged), clips(&keyed));
    let copy = &dragged.nav.current_track().unwrap().clips[1];
    assert_eq!(copy.notes, dragged.nav.current_track().unwrap().clips[0].notes, "the copy lost its notes");
    assert_eq!(steps(&dragged), 1);
    assert!(dragged.yanked_clips.is_empty(), "the copy took the y/p clipboard");
    press(&mut dragged, KeyCode::Char('u'));
    assert_eq!(clips(&dragged), vec![(2 * BAR, BAR)]);

    // Alt, where the terminal sends it, and further along.
    let mut dragged = lanes_app();
    copy_drag(&mut dragged, 12, KeyModifiers::ALT);
    assert_eq!(clips(&dragged), vec![(2 * BAR, BAR), (5 * BAR, BAR)]);
}

#[test]
fn a_copy_drag_lands_and_is_refused_where_a_paste_does() {
    // Another clip in the way is no refusal for either: the copy wins
    // there, the clip it covers going, the same for the drag and for d.
    let with_neighbour = || {
        let mut app = lanes_app();
        let track = app.nav.track_cursor;
        let mut next = app.nav.tracks[track].clips[0].clone();
        (next.start_tick, next.number) = (3 * BAR, 2);
        // Music of its own, so the copy laid over it is a change.
        next.notes.clear();
        app.nav.tracks[track].clips.push(next);
        frame(&mut app);
        app
    };
    let mut dragged = with_neighbour();
    copy_drag(&mut dragged, 4, KeyModifiers::CONTROL);
    let mut keyed = with_neighbour();
    keyed_copy(&mut keyed, 'd');
    assert_eq!(clips(&dragged), vec![(2 * BAR, BAR), (3 * BAR, BAR)]);
    assert_eq!(clips(&dragged), clips(&keyed));
    assert_eq!(dragged.live_status(), Some("clip copied to beat 13 \u{b7} replaced a clip"));
    assert_eq!(keyed.live_status(), Some("clip duplicated \u{b7} replaced a clip"));
    assert_eq!((steps(&dragged), steps(&keyed)), (1, 1));

    // Frozen: the question p asks.
    let mut dragged = lanes_app();
    freeze(&mut dragged);
    copy_drag(&mut dragged, 8, KeyModifiers::CONTROL);
    let mut keyed = lanes_app();
    freeze(&mut keyed);
    press(&mut keyed, KeyCode::Enter);
    keyed.nav.track_element = TrackElement::Clip(0);
    press(&mut keyed, KeyCode::Char('p'));
    assert!(dragged.nav.confirm_modal.open, "a frozen track took a copy without asking");
    assert_eq!(dragged.nav.confirm_modal.message, keyed.nav.confirm_modal.message);
    assert_eq!(clips(&dragged), vec![(2 * BAR, BAR)]);
}

#[test]
fn a_copy_shows_where_it_will_land_and_esc_drops_nothing() {
    let mut app = lanes_app();
    let track = app.nav.track_cursor;
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 8);
    hold(&mut app, from, (to, from.1), KeyModifiers::CONTROL);
    let ghost = app.mouse.grab.as_ref().and_then(|g| g.ghost).expect("no outline while copying");
    let drawn = app.mouse.hits.find(Target::Track(track, TrackElement::Clip(0))).unwrap();
    assert_eq!((ghost.y, ghost.height), (drawn.y, drawn.height));
    assert!(ghost.x >= to.saturating_sub(1) && ghost.x <= to + 1, "the outline is at {} not {to}", ghost.x);
    assert_eq!(clips(&app), vec![(2 * BAR, BAR)], "the copy landed before the drop");
    press(&mut app, KeyCode::Esc);
    assert!(app.mouse.grab.is_none());
    assert_eq!(clips(&app), vec![(2 * BAR, BAR)]);
    assert_eq!(steps(&app), 0);

    // The lanes turning the page under the drag hide the outline, never
    // the copy: the drop still lands where the drag took it.
    let mut app = lanes_app();
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    let to = beats_along(&app, from.0, 8);
    hold(&mut app, from, (to, from.1), KeyModifiers::CONTROL);
    app.nav.timeline.first_bar = 40;
    frame(&mut app);
    app.refresh_copy_ghost();
    assert!(app.mouse.grab.as_ref().is_some_and(|g| g.ghost.is_none()), "an outline over a clip that is not on screen");
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, from.1), KeyModifiers::CONTROL);
    assert_eq!(clips(&app), vec![(2 * BAR, BAR), (4 * BAR, BAR)]);

    // A Ctrl+click that never moves lays nothing and says nothing of it.
    // (Let go on the very cell pressed: a column off is a drag, and lands.)
    let mut app = lanes_app();
    let from = find(&app, |t| t == Target::Track(track, TrackElement::Clip(0)));
    drag(&mut app, MouseButton::Left, from, &[from], KeyModifiers::CONTROL);
    assert_eq!(clips(&app), vec![(2 * BAR, BAR)]);
    assert_eq!(steps(&app), 0);
}

// ── The pads' and the step grid's knobs ──

/// The pads' panel, its knob `knob` picked and held, `l` pressed `turns`
/// times, and let go — the keys' way.
fn keyed_pad(knob: usize, turns: usize) -> App {
    let mut app = pads_app(vec![0.5; 4_800]);
    for _ in 0..knob {
        press(&mut app, KeyCode::Char('j'));
    }
    press(&mut app, KeyCode::Enter);
    for _ in 0..turns {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Esc);
    app
}

/// Press `target`, drag it `up` rows, and let go.
fn drag_up(app: &mut App, target: Target, up: u16) {
    let from = spot(app, target);
    drag(app, MouseButton::Left, from, &[(from.0, from.1 - up)], KeyModifiers::NONE);
}

#[test]
fn a_pad_knob_is_picked_as_j_and_dragged_as_enter_l() {
    let mut clicked = pads_app(vec![0.5; 4_800]);
    click(&mut clicked, Target::Control(Control::Pad(2)));
    assert_eq!(clicked.nav.clip_view.sampler.knob, 2);
    assert!(!clicked.nav.clip_view.sampler.locked);

    let mut dragged = pads_app(vec![0.5; 4_800]);
    drag_up(&mut dragged, Target::Control(Control::Pad(2)), 2);
    let keyed = keyed_pad(2, 2);
    // A layer is equal to another only over the very same audio, and each
    // app here loaded its own: the audio is left out of the comparison.
    let settings = |app: &App| {
        let mut state = sampler(app).clone();
        state.pads.iter_mut().flat_map(|p| &mut p.layers).for_each(|l| l.pcm = None);
        state
    };
    assert_ne!(settings(&dragged), settings(&pads_app(vec![0.5; 4_800])), "the drag turned nothing");
    assert_eq!(settings(&dragged), settings(&keyed));
    assert!(!dragged.nav.clip_view.sampler.locked, "the drag left the knob held");
    assert_eq!(steps(&dragged), 1);
}

#[test]
fn a_double_click_on_a_loops_bpm_holds_it_to_type() {
    let mut app = pads_app(vec![0.5; 4_800]);
    double_click(&mut app, Target::Control(Control::Pad(PadKnob::BPM_SLOT)));
    assert_eq!(app.nav.clip_view.sampler.knob, PadKnob::BPM_SLOT);
    assert!(app.nav.clip_view.sampler.locked, "the double click did not hold the tempo");
}

#[test]
fn a_step_grid_knob_is_picked_and_dragged_as_its_keys() {
    let mut clicked = grid_app();
    click(&mut clicked, Target::Control(Control::Seq(SeqBand::Pattern, 1)));
    let view = &clicked.nav.clip_view.sequencer;
    assert_eq!((view.band, view.knob, view.locked), (SeqBand::Pattern, 1, false));

    let mut dragged = grid_app();
    drag_up(&mut dragged, Target::Control(Control::Seq(SeqBand::Pattern, 1)), 2);
    let mut keyed = grid_app();
    keyed.nav.clip_view.sequencer.band = SeqBand::Pattern;
    keyed.nav.clip_view.sequencer.knob = 1;
    press(&mut keyed, KeyCode::Enter);
    press(&mut keyed, KeyCode::Char('l'));
    press(&mut keyed, KeyCode::Char('l'));
    press(&mut keyed, KeyCode::Esc);
    let seq = |app: &App| app.nav.current_track().unwrap().sequencer.as_deref().unwrap().clone();
    assert_ne!(seq(&dragged), seq(&grid_app()), "the drag turned nothing");
    assert_eq!(seq(&dragged), seq(&keyed));
    assert!(!dragged.nav.clip_view.sequencer.locked);
    assert_eq!(steps(&dragged), 1);
}
