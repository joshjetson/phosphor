//! The razor, played: `S` at the playhead, razor mode's keys and its
//! clicks, the refusals, the undo step, the ✂ — and the song a cut leaves,
//! which renders exactly as the song before it and comes back from a save.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::render::{self, Progress, Song, Span};
use phosphor_app::state::razor::{razor_step, snap};
use phosphor_app::state::{AudioClip, AudioTake, Clip, InstrumentType, TrackElement};
use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::test_mouse::{app as two_tracks, click, frame, frame_at, mouse, spot};
use crate::test_support::{press, press_ctrl, screen};
use crate::ui::hit::Target;

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = 4 * BEAT;

/// The first track's eight-bar clip, from bar 2, holding a note on every
/// bar's first beat, one of them — bar 4's — ringing two bars, and a wheel
/// ride; the tracks pane on the first track, nothing selected.
fn riff() -> App {
    let mut app = two_tracks();
    let first = app.nav.track_cursor;
    let clip = &mut app.nav.tracks[first].clips[1];
    clip.notes = (0..8).map(|bar| NoteSnapshot::new(60 + bar as u8, 100, bar * BAR, if bar == 2 { 2 * BAR } else { BEAT })).collect();
    clip.has_content = true;
    clip.controls = vec![ClipEvent::new(BEAT, 0xB0, 1, 40), ClipEvent::new(5 * BAR, 0xB0, 1, 90)];
    app.resync_track_clips_to_audio(first, 2);
    frame(&mut app);
    app
}

/// The song's clips, everything about them.
fn clips(app: &App) -> String {
    format!("{:?}", app.nav.tracks.iter().map(|t| &t.clips).collect::<Vec<_>>())
}

/// Select clip `clip` of the cursor's track by clicking it.
fn select(app: &mut App, clip: usize) {
    click(app, Target::Track(app.nav.track_cursor, TrackElement::Clip(clip)));
}

/// The cell of the lanes a click lands on to cut at `tick`, on the row
/// `row` — read off the lanes as the last frame drew them, through the
/// razor's own grid.
fn cell_for(app: &App, tick: i64, row: u16) -> (u16, u16) {
    let ruler = app.mouse.hits.find(Target::Ruler).expect("no lanes on screen");
    let width = usize::from(ruler.width);
    let map = &app.nav.tempo;
    let view = app.nav.timeline.window(map);
    let step = razor_step(&view, width, map);
    let column = (0..width).find(|&c| snap(step, map, view.tick_at(c, width)) == tick).expect("no cell cuts there");
    (ruler.x + column as u16, row)
}

fn left_click(app: &mut App, at: (u16, u16)) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
    frame(app);
}

/// `S` at the playhead and a click in razor mode at the same place leave
/// the same song, the same selection and one undo step each.
#[test]
fn a_key_split_and_a_click_cut_are_the_same_cut() {
    let at = 3 * BAR + BEAT;
    let mut keys = riff();
    select(&mut keys, 1);
    keys.engine.transport.set_position(at + 30);
    press(&mut keys, KeyCode::Char('S'));

    let mut clicks = riff();
    let first = clicks.nav.track_cursor;
    press(&mut clicks, KeyCode::Char('t'));
    frame(&mut clicks);
    let row = spot(&clicks, Target::Track(first, TrackElement::Clip(1))).1;
    let cell = cell_for(&clicks, at, row);
    left_click(&mut clicks, cell);
    assert!(clicks.nav.razor.on, "the cut left razor mode");

    assert_eq!(clips(&keys), clips(&clicks));
    let track = &keys.nav.tracks[first];
    assert_eq!(track.clips.len(), 3);
    assert_eq!((track.clips[1].start_tick, track.clips[1].length_ticks), (BAR, 2 * BAR + BEAT));
    assert_eq!((track.clips[2].start_tick, track.clips[2].length_ticks), (at, 6 * BAR - BEAT));
    for app in [&keys, &clicks] {
        assert_eq!(app.nav.track_element, TrackElement::Clip(2), "the right half is not selected");
        assert_eq!(app.nav.undo_stack.newest_id(), keys.nav.undo_stack.newest_id());
    }
    assert!(keys.live_status().is_some_and(|s| s == "clip 2 cut at 4.2 \u{b7} right half is clip 3 \u{b7} u undoes"));
}

/// The note ringing across the cut ends there; the one after it moves
/// over whole; the wheel goes by its tick and the right half starts where
/// it was.
#[test]
fn a_note_across_the_cut_ends_there() {
    let mut app = riff();
    select(&mut app, 1);
    app.engine.transport.set_position(4 * BAR);
    press(&mut app, KeyCode::Char('S'));
    let track = &app.nav.tracks[app.nav.track_cursor];
    let (left, right) = (&track.clips[1], &track.clips[2]);
    let ringing = left.notes.iter().find(|n| n.note == 62).unwrap();
    assert_eq!(ringing.end_tick(), 3 * BAR, "the ringing note does not end at the cut");
    assert!(right.notes.iter().all(|n| n.note != 62), "the right half took the ringing note's tail");
    assert_eq!(right.notes[0], NoteSnapshot::new(63, 100, 0, BEAT));
    assert!(right.controls.contains(&ClipEvent::new(0, 0xB0, 1, 40)), "the wheel did not carry over");
    assert!(right.controls.contains(&ClipEvent::new(2 * BAR, 0xB0, 1, 90)));
}

/// A clip that is not the track's last: its right half lands in order
/// between it and the next, and is the one selected and named.
#[test]
fn cutting_a_clip_before_another_selects_its_own_right_half() {
    let mut app = riff();
    let first = app.nav.track_cursor;
    select(&mut app, 0);
    app.engine.transport.set_position(2 * BEAT);
    press(&mut app, KeyCode::Char('S'));
    let clips = &app.nav.tracks[first].clips;
    assert_eq!(clips.iter().map(|c| c.start_tick).collect::<Vec<_>>(), vec![0, 2 * BEAT, BAR]);
    assert_eq!(app.nav.track_element, TrackElement::Clip(1), "the wrong clip is selected");
    let (left, right) = (clips[0].number, clips[1].number);
    let said = format!("clip {left} cut at 1.3 \u{b7} right half is clip {right} \u{b7} u undoes");
    assert_eq!(app.live_status(), Some(said.as_str()));
}

/// One `u` puts the clip back whole, engine included; Ctrl+R cuts again.
#[test]
fn a_cut_is_one_undo_step() {
    let mut app = riff();
    select(&mut app, 1);
    let before = clips(&app);
    app.engine.transport.set_position(5 * BAR);
    press(&mut app, KeyCode::Char('S'));
    let after = clips(&app);
    assert_ne!(before, after);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(clips(&app), before, "u did not put the clip back whole");
    press_ctrl(&mut app, 'r');
    assert_eq!(clips(&app), after, "Ctrl+R did not cut again");
}

/// Every road to a cut refuses in the same words: a linked clip, an edge,
/// and — `S` alone — a playhead outside the clip.
#[test]
fn the_refusals_are_the_same_by_key_and_by_click() {
    let mut app = riff();
    let first = app.nav.track_cursor;
    let id = app.nav.fresh_link_id();
    let copy = Clip { link: Some(id), ..app.nav.tracks[first].clips[1].clone() };
    app.nav.tracks[first].clips[1].link = Some(id);
    app.nav.tracks[first].clips.push(Clip { start_tick: 20 * BAR, number: 3, ..copy });
    frame(&mut app);
    let before = clips(&app);
    let linked = "clip 2 is linked \u{b7} Enter, c makes it its own, then cut";

    select(&mut app, 1);
    app.engine.transport.set_position(4 * BAR);
    press(&mut app, KeyCode::Char('S'));
    assert_eq!(app.live_status(), Some(linked));

    press(&mut app, KeyCode::Char('t'));
    app.nav.razor.tick = 4 * BAR;
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.live_status(), Some(linked));

    frame(&mut app);
    let row = spot(&app, Target::Track(first, TrackElement::Clip(1))).1;
    let cell = cell_for(&app, 4 * BAR, row);
    app.status_message = None;
    left_click(&mut app, cell);
    assert_eq!(app.live_status(), Some(linked));
    assert_eq!(clips(&app), before, "a refused cut changed the song");

    // An edge: the clip's first tick.
    app.nav.tracks[first].clips[1].link = None;
    app.nav.razor.tick = BAR;
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.live_status(), Some("2 is clip 2's edge \u{b7} nothing to cut"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.razor.on);

    // The playhead outside the clip.
    select(&mut app, 1);
    app.engine.transport.set_position(0);
    press(&mut app, KeyCode::Char('S'));
    assert_eq!(app.live_status(), Some("the playhead isn't in clip 2 \u{b7} park it inside, then S"));
}

/// On a frozen track `S`, `Enter` and a click all ask the question a move
/// asks, and cut nothing.
#[test]
fn a_frozen_track_asks_first_every_way() {
    use phosphor_app::freeze::Frozen;
    let mut app = riff();
    let first = app.nav.track_cursor;
    app.nav.tracks[first].frozen =
        Some(Frozen::new(std::path::PathBuf::from("song.samples/freeze/synth.wav"), None, Arc::clone(&app.nav.tempo), None));
    let before = clips(&app);
    let question = |app: &App| app.nav.confirm_modal.open.then(|| app.nav.confirm_modal.message.clone());

    select(&mut app, 1);
    app.engine.transport.set_position(4 * BAR);
    press(&mut app, KeyCode::Char('S'));
    let asked = question(&app).expect("S did not ask");
    press(&mut app, KeyCode::Char('n'));

    press(&mut app, KeyCode::Char('t'));
    assert!(app.nav.razor.on, "t on a frozen track did not turn the razor on");
    app.nav.razor.tick = 4 * BAR;
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app), Some(asked.clone()));
    press(&mut app, KeyCode::Char('n'));

    frame(&mut app);
    let row = spot(&app, Target::Track(first, TrackElement::Clip(1))).1;
    let cell = cell_for(&app, 4 * BAR, row);
    left_click(&mut app, cell);
    assert_eq!(question(&app), Some(asked));
    assert_eq!(clips(&app), before);
}

/// The razor's keys: the line walks the grid, a bar, a track; Enter on
/// nothing says so; Esc leaves. The tag and the hints say where you are,
/// at the usual size and the smallest.
#[test]
fn razor_mode_walks_its_line_and_says_so() {
    let mut app = riff();
    let first = app.nav.track_cursor;
    press(&mut app, KeyCode::Char('t'));
    assert!(app.nav.razor.on);
    for (w, h) in [(120, 40), (60, 16)] {
        let text = screen(&app, w, h);
        assert!(text.contains("-- RAZOR --"), "{text}");
        assert!(text.contains("\u{2702}"), "no \u{2702} at {w}\u{d7}{h}:\n{text}");
    }
    frame(&mut app);
    app.nav.razor.tick = 2 * BAR;
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.nav.razor.tick, 2 * BAR + BEAT, "l is not a grid step at sixteen bars");
    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.nav.razor.tick, 3 * BAR);
    press(&mut app, KeyCode::Char('H'));
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.nav.razor.tick, 2 * BAR - BEAT);
    press(&mut app, KeyCode::Char('j'));
    assert_ne!(app.nav.track_cursor, first);
    press(&mut app, KeyCode::Enter);
    assert!(app.live_status().is_some_and(|s| s.starts_with("no clip under the cut on")));
    // Every other letter does nothing.
    let muted = app.nav.tracks.iter().map(|t| t.muted).collect::<Vec<_>>();
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.nav.tracks.iter().map(|t| t.muted).collect::<Vec<_>>(), muted);
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.tracks[first].clips.len(), 3, "Enter on the clip did not cut it");
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.razor.on);
    assert!(!screen(&app, 120, 40).contains("-- RAZOR --"));
}

/// The ✂ is on screen at every size and turns the mode on and off; over a
/// clip the pointer shows where a click cuts; a click away from the lanes
/// leaves the mode as Esc does, then does its job.
#[test]
fn the_scissors_button_and_the_pointer() {
    let mut app = riff();
    let first = app.nav.track_cursor;
    for (w, h) in [(60, 16), (120, 40)] {
        frame_at(&mut app, w, h);
        assert!(app.mouse.hits.find(Target::Razor).is_some(), "no \u{2702} at {w}\u{d7}{h}");
    }
    click(&mut app, Target::Razor);
    assert!(app.nav.razor.on, "the \u{2702} did not turn the razor on");

    // The pointer over a clip: a line where a click would cut, and the
    // bottom bar saying so.
    let row = spot(&app, Target::Track(first, TrackElement::Clip(1))).1;
    let cell = cell_for(&app, 5 * BAR, row);
    mouse(&mut app, MouseEventKind::Moved, cell, KeyModifiers::NONE);
    app.refresh_razor_hover();
    frame(&mut app);
    assert_eq!(app.nav.razor.hover, Some((first, 5 * BAR)));
    let tip = crate::ui::hit::tip(Target::Track(first, TrackElement::Clip(1)), &app.nav);
    assert_eq!(tip.as_deref(), Some("click cuts clip 2 at 6 \u{b7} key enter"));

    click(&mut app, Target::Razor);
    assert!(!app.nav.razor.on, "the \u{2702} again did not turn it off");

    // A click away from the lanes: out of the mode, and the click mutes.
    press(&mut app, KeyCode::Char('t'));
    frame(&mut app);
    click(&mut app, Target::Track(first, TrackElement::Mute));
    assert!(!app.nav.razor.on, "a click on a header left the mode on");
    assert!(app.nav.tracks[first].muted, "the click did not do its job");
}

/// Render `app`'s song, `bars` bars and its tail.
fn render_of(app: &App, bars: i64, rate: u32) -> Vec<f32> {
    let mut out = Vec::new();
    let span = Span { start: 0, end: bars * BAR, tail: true };
    render::render(&Song::of(&app.nav), span, rate, 1, &Progress::default(), |b| {
        out.extend_from_slice(b);
        Ok(())
    })
    .unwrap();
    out
}

/// A song cut wherever no note rings across renders sample for sample as
/// the song did whole: a synth's clip with its wheel, and a recording —
/// whose two halves play on from the very sample, with no fade at the cut.
#[test]
fn a_cut_song_renders_as_the_whole_one() {
    renders_whole_after_cuts(48_000, &[BAR + BEAT]);
}

/// The same at 44.1 kHz, cut twice on sixteenths that fall between two
/// samples — 5512.5 frames a sixteenth at 120 bpm — so every piece rounds
/// its place the same way and no frame is played twice or skipped.
#[test]
fn a_recording_cut_between_samples_renders_as_the_whole_one() {
    renders_whole_after_cuts(44_100, &[BAR + BEAT + 3 * BEAT / 4, BAR + 3 * BEAT + 3 * BEAT / 4]);
}

/// A synth clip and a recording at `rate`, rendered whole, then cut with
/// `S` at each of `cuts` and rendered again: the two renders must match.
fn renders_whole_after_cuts(rate: u32, cuts: &[i64]) {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: rate }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let synth = app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).unwrap();
    let notes = (0..8).map(|b| NoteSnapshot::new(57 + b as u8, 100, b * BEAT, BEAT / 2)).collect();
    let mut riff = Clip::of_notes(0, 2 * BAR, notes);
    riff.controls = vec![ClipEvent::new(BEAT / 4, 0xB0, 1, 70)];
    app.nav.tracks[synth].clips = vec![riff];
    app.resync_track_clips_to_audio(synth, 0);

    app.create_audio_track();
    let voice = app.nav.track_cursor;
    let wave: Vec<f32> = (0..4 * rate as usize).map(|i| (i as f32 * 0.031).sin() * 0.5).collect();
    let pcm = Arc::new(SamplePcm { data: wave, channels: 1, sample_rate: rate as f32 });
    let take = AudioTake { path: "voice.wav".into(), pcm: Some(pcm), skip: 32 };
    app.nav.tracks[voice].clips = vec![Clip::of_audio(0, 2 * BAR, AudioClip::of_take(take))];
    app.resync_track_clips_to_audio(voice, 0);
    let whole = render_of(&app, 3, rate);

    for track in [synth, voice] {
        for &at in cuts {
            app.nav.focused_pane = phosphor_app::state::Pane::Tracks;
            app.nav.track_cursor = track;
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Clip(app.nav.clip_at(track, at).unwrap());
            app.engine.transport.set_position(at);
            press(&mut app, KeyCode::Char('S'));
        }
        assert_eq!(app.nav.tracks[track].clips.len(), cuts.len() + 1, "track {track} was not cut");
    }
    let cut = render_of(&app, 3, rate);
    assert_eq!(cut.len(), whole.len());
    let first_difference = whole.iter().zip(&cut).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first_difference, None, "the cut song renders differently");
}

/// A recording that follows the tempo — by beats and smoothly — cut in two
/// renders as it did whole: its halves play on through the render that
/// follows the tempo, ends included.
#[test]
fn a_synced_recording_cut_renders_as_the_whole_one() {
    use phosphor_app::stretch::SyncMode;
    for sync in [SyncMode::Beats, SyncMode::Smooth] {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_audio_track();
        let voice = app.nav.track_cursor;
        let wave: Vec<f32> = (0..6 * 48_000).map(|i| (i as f32 * 0.031).sin() * 0.5).collect();
        let pcm = Arc::new(SamplePcm { data: wave, channels: 1, sample_rate: 48_000.0 });
        let mut audio = AudioClip::of_take(AudioTake { path: "voice.wav".into(), pcm: Some(pcm), skip: 32 });
        (audio.sync, audio.bpm) = (sync, Some(100.0));
        app.nav.tracks[voice].clips = vec![Clip::of_audio(0, 2 * BAR, audio)];
        app.resync_track_clips_to_audio(voice, 0);
        let whole = render_of(&app, 3, 48_000);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.engine.transport.set_position(BAR + BEAT);
        press(&mut app, KeyCode::Char('S'));
        assert_eq!(app.nav.tracks[voice].clips.len(), 2);
        let cut = render_of(&app, 3, 48_000);
        let first_difference = whole.iter().zip(&cut).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first_difference, None, "{sync:?}: the cut recording renders differently");
    }
}

/// The halves are saved and come back as they were cut.
#[test]
fn the_halves_come_back_from_a_save() {
    let dir = std::env::temp_dir().join(format!("phosphor-razor-{}-save", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = riff();
    select(&mut app, 1);
    app.engine.transport.set_position(4 * BAR);
    press(&mut app, KeyCode::Char('S'));
    let path = dir.join("cut.phos");
    assert!(app.do_save(&path.display().to_string()));

    let mut back = two_tracks();
    back.do_load(&path.display().to_string());
    let music = |app: &App| {
        let track = app.nav.tracks.iter().find(|t| t.clips.len() == 3).expect("no cut track");
        format!(
            "{:?}",
            track.clips.iter().map(|c| (c.number, c.start_tick, c.length_ticks, &c.notes, &c.controls)).collect::<Vec<_>>()
        )
    };
    assert_eq!(music(&back), music(&app));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A looped clip is laid out as real notes, then cut, and says so.
#[test]
fn a_looped_clip_is_unrolled_and_cut() {
    let mut app = riff();
    select(&mut app, 1);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('o'));
    assert!(app.nav.active_clip().is_some_and(|c| c.loop_ticks.is_some()));
    app.engine.transport.set_position(4 * BAR);
    press(&mut app, KeyCode::Char('S'));
    assert_eq!(app.live_status(), Some("clip 2 unrolled and cut at 5 \u{b7} right half is clip 3"));
    assert!(app.nav.element_locked, "the held clip was let go");
    assert_eq!(app.nav.track_element, TrackElement::Clip(2));
    let track = &app.nav.tracks[app.nav.track_cursor];
    assert!(track.clips[1..].iter().all(|c| c.loop_ticks.is_none()));
}
