//! The count-in, the way every DAW has it: set beside the click, it runs
//! whenever recording starts from stopped — whichever door starts it — and
//! only then; the click sounds whatever the metronome says; play and record
//! start together on the bar, to the frame; Esc or any transport key calls
//! it off; a downbeat struck a hair early is kept on the downbeat. And the
//! cell is on the screen, and clickable, at every size.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use phosphor_app::state::{InstrumentType, Pane, TransportElement};
use phosphor_app::surface::layout::{ControlId, DeckInput};
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::{clip_snapshot_channel, Mixer, Takes};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;
use phosphor_midi::message::{MidiMessage, MidiMessageType};

use crate::app::App;
use crate::test_mouse::{frame_at, mouse};
use crate::test_support::{press, press_shift, screen};
use crate::ui::hit::Target;

const RATE: u32 = 44_100;
/// A block a real device hands over: not a power of two, not a divisor of
/// a bar, so the downbeat falls inside one.
const BLOCK: usize = 470;
/// One bar at 120 BPM: two seconds.
const BAR_FRAMES: usize = 2 * RATE as usize;
const BEAT_FRAMES: usize = BAR_FRAMES / 4;

/// An app and a mixer wired together without a device, as the engine runs
/// them: a block rendered, then the transport advanced by it.
struct Rig {
    app: App,
    mixer: Mixer,
    transport: Arc<Transport>,
    takes: Takes,
}

impl Rig {
    /// A synth track under the cursor, the tracks pane focused, the click
    /// off, 120 BPM.
    fn new() -> Self {
        let mut app = App::new(EngineConfig { buffer_size: BLOCK as u32, sample_rate: RATE }, false, false);
        let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
        let (clip_tx, takes) = clip_snapshot_channel();
        let mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 4096);
        let transport = app.engine.transport.clone();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.focused_pane = Pane::Tracks;
        let mut rig = Self { app, mixer, transport, takes };
        rig.settle();
        assert!(!rig.transport.is_metronome_on(), "the click starts off");
        rig
    }

    fn settle(&mut self) {
        for _ in 0..1000 {
            if self.app.mixer_rx.as_ref().is_some_and(crossbeam_channel::Receiver::is_empty) {
                return;
            }
            self.mixer.process(&mut [], &[], &self.transport);
        }
        panic!("the command queue never drained");
    }

    /// One block of `frames`, with `midi` arriving at its top.
    fn block(&mut self, frames: usize, midi: &[MidiMessage]) -> Vec<f32> {
        self.settle();
        let mut out = vec![0.0f32; frames * 2];
        self.mixer.process(&mut out, midi, &self.transport);
        self.transport.advance(frames as u32, RATE);
        out
    }

    /// Blocks until the take rolls: the frames rendered before it, and
    /// everything they sounded.
    fn count_out(&mut self) -> (usize, Vec<f32>) {
        let mut all = Vec::new();
        for _ in 0..(BAR_FRAMES * 5 / BLOCK) {
            all.extend(self.block(BLOCK, &[]));
            if self.transport.is_playing() {
                return (all.len() / 2, all);
            }
        }
        panic!("the count-in never ran out");
    }
}

fn note_on(note: u8) -> MidiMessage {
    MidiMessage { received_micros: None, message_type: MidiMessageType::NoteOn { channel: 0, note, velocity: 100 }, raw: [0x90, note, 100], len: 3 }
}

fn note_off(note: u8) -> MidiMessage {
    MidiMessage { received_micros: None, message_type: MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, raw: [0x80, note, 0], len: 3 }
}

fn space(app: &mut App, ch: char) {
    press(app, KeyCode::Char(' '));
    if ch.is_ascii_uppercase() {
        press_shift(app, ch);
    } else {
        press(app, KeyCode::Char(ch));
    }
}

/// What a player does, by name.
type Gesture = (&'static str, fn(&mut App));

fn status(app: &App) -> String {
    app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

/// Every door that starts recording from stopped counts in, through the
/// one decision — and none of them starts anything before the count ends.
#[test]
fn every_way_of_starting_a_take_from_stopped_counts_in() {
    // Each door, given an app with the count set and nothing playing.
    let doors: [Gesture; 7] = [
        ("R on the track", |app| press_shift(app, 'R')),
        ("Space+r then Space+p", |app| {
            space(app, 'r');
            space(app, 'p');
        }),
        ("Space+r then Space Space", |app| {
            space(app, 'r');
            space(app, ' ');
        }),
        ("the deck's REC then PLAY", |app| {
            app.handle_deck_input(DeckInput::Press(ControlId::Rec));
            app.handle_deck_input(DeckInput::Press(ControlId::Play));
        }),
        ("the deck's OVERDUB", |app| app.handle_deck_input(DeckInput::Press(ControlId::Overdub))),
        ("a click on rec, then on the play state", |app| {
            frame_at(app, 140, 40);
            click_on(app, Target::Transport(TransportElement::Record));
            click_on(app, Target::PlayStop);
        }),
        ("a click on play:off on a short screen", |app| {
            space(app, 'r');
            frame_at(app, 100, 20);
            click_on(app, Target::PlayStop);
        }),
    ];
    for (door, open) in doors {
        let mut rig = Rig::new();
        rig.transport.set_count_in_bars(1);
        open(&mut rig.app);
        assert!(rig.transport.is_counting_in(), "{door}: no count-in");
        assert!(!rig.transport.is_playing(), "{door}: the song played during the count");
        assert!(status(&rig.app).contains("counting in 1 bar"), "{door}: said {:?}", status(&rig.app));
        rig.app.follow_count_in();
        assert!(screen(&rig.app, 120, 40).contains("-- COUNT-IN --"), "{door}: no mode tag");
        let (frames, _) = rig.count_out();
        assert!(rig.transport.is_playing() && rig.transport.is_recording(), "{door}: the take never started");
        assert!(frames > BAR_FRAMES, "{door}: rolled after {frames} frames, before the bar was counted");
        // The words about the count go with it: "esc cancels" over a
        // rolling take would be a lie.
        rig.app.follow_count_in();
        assert!(!status(&rig.app).contains("esc cancels"), "{door}: still says {:?}", status(&rig.app));
        assert!(!screen(&rig.app, 120, 40).contains("-- COUNT-IN --"), "{door}: the mode tag outlived the count");
    }
}

/// Play alone never counts in, with the count set; record thrown while the
/// song plays punches in at once.
#[test]
fn play_alone_never_counts_and_record_while_playing_punches_in() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(4);
    space(&mut rig.app, 'p');
    assert!(rig.transport.is_playing(), "play did not play");
    assert!(!rig.transport.is_counting_in(), "play alone counted in");

    space(&mut rig.app, 'r');
    assert!(rig.transport.is_recording() && rig.transport.is_playing(), "record while playing did not punch in");
    assert!(!rig.transport.is_counting_in(), "a punch-in counted in");

    // The deck's REC and a click on rec do the same.
    space(&mut rig.app, 'r');
    rig.app.handle_deck_input(DeckInput::Press(ControlId::Rec));
    assert!(rig.transport.is_recording() && !rig.transport.is_counting_in(), "the deck's REC counted in mid-song");
}

/// Esc, play, R, stop and the record switch each call the count off, from
/// wherever the keys are — and the audio thread then starts nothing.
#[test]
fn esc_or_any_transport_key_cancels_and_nothing_starts() {
    let cancels: [Gesture; 6] = [
        ("Esc", |app| press(app, KeyCode::Esc)),
        ("Esc inside the Space menu", |app| {
            press(app, KeyCode::Char(' '));
            press(app, KeyCode::Esc);
        }),
        ("Space+p", |app| space(app, 'p')),
        ("R", |app| press_shift(app, 'R')),
        ("Space+0", |app| space(app, '0')),
        ("Space+r", |app| space(app, 'r')),
    ];
    for (key, cancel) in cancels {
        let mut rig = Rig::new();
        rig.transport.set_count_in_bars(2);
        press_shift(&mut rig.app, 'R');
        assert!(rig.transport.is_counting_in());
        for _ in 0..20 {
            rig.block(BLOCK, &[]);
        }
        cancel(&mut rig.app);
        assert!(!rig.transport.is_counting_in(), "{key} did not cancel");
        assert_eq!(rig.app.nav.counting_in, None, "{key}: the screen still counts");
        for _ in 0..(3 * BAR_FRAMES / BLOCK) {
            rig.block(BLOCK, &[]);
        }
        assert!(!rig.transport.is_playing(), "{key}: the song started after the cancel");
        assert!(!rig.transport.is_recording(), "{key}: recording started after the cancel");
        assert!(rig.takes.try_recv().is_err(), "{key}: a take landed");
    }
}

/// The take starts on the frame the bars run out: one bar at 120 is 88 200
/// frames, the block it ends in is cut there, and the rest of that block is
/// the first of the take — the playhead neither late nor skipped ahead.
#[test]
fn the_take_starts_on_the_bar_to_the_frame() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    let (frames, _) = rig.count_out();
    let blocks = BAR_FRAMES / BLOCK + 1;
    assert_eq!(frames, blocks * BLOCK, "the take rolled in the wrong block");
    // The block's last frames played: 470 − 310 = 160 frames of the song.
    let played = (blocks * BLOCK - BAR_FRAMES) as i64;
    let ticks = played * 120 * Transport::PPQ / (60 * i64::from(RATE));
    assert_eq!(rig.transport.position_ticks(), ticks, "the playhead is not where the take began");
}

/// The click counts the bars in with the metronome off: a click on every
/// beat, on the beat to the frame, beat one the louder — and none once the
/// take has started, since the metronome is off.
#[test]
fn the_count_clicks_on_every_beat_with_the_metronome_off() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    let (_, sound) = rig.count_out();
    let left: Vec<f32> = sound.iter().step_by(2).copied().collect();
    let mut peaks = Vec::new();
    for beat in 0..4 {
        let at = beat * BEAT_FRAMES;
        // Within the tick the click is placed by, as the song's metronome
        // is: a tick at 120 is 23 frames, half a millisecond.
        let onset = left[at..at + 2000].iter().position(|s| s.abs() > 1e-6).unwrap_or(usize::MAX);
        assert!(onset <= 23, "beat {}: the click came {onset} frames late", beat + 1);
        assert!(left[at.saturating_sub(200)..at].iter().all(|s| s.abs() < 1e-6) || beat == 0, "beat {}: sound before the beat", beat + 1);
        peaks.push(left[at..at + 2000].iter().fold(0.0f32, |p, s| p.max(s.abs())));
    }
    assert!(peaks.iter().all(|&p| p > 0.01), "a beat did not click: {peaks:?}");
    assert!(peaks[0] > peaks[1] * 1.1, "beat one is not accented: {peaks:?}");
    // The take rolls with the metronome off: no click on its downbeat.
    let mut after = Vec::new();
    for _ in 0..(BEAT_FRAMES / BLOCK) {
        after.extend(rig.block(BLOCK, &[]));
    }
    assert!(after.iter().all(|s| s.abs() < 1e-4), "the click went on into the take with the metronome off");
}

/// A note struck in the last moments of the count and held lands on the
/// downbeat; one struck a beat early does not land at all.
#[test]
fn a_downbeat_struck_a_hair_early_is_kept_on_the_downbeat() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    let last = BAR_FRAMES / BLOCK; // the block the downbeat falls in
    for i in 0..last {
        // A note a beat before the downbeat, let go: a stray, not the take.
        let midi: &[MidiMessage] = match i {
            _ if i == (BAR_FRAMES - BEAT_FRAMES) / BLOCK => &[note_on(55)],
            _ if i == (BAR_FRAMES - BEAT_FRAMES) / BLOCK + 2 => &[note_off(55)],
            _ => &[],
        };
        // The downbeat, struck 7 ms before the bar — in the block before.
        let midi = if i == last - 1 { &[note_on(60)][..] } else { midi };
        rig.block(BLOCK, midi);
        assert!(!rig.transport.is_playing(), "rolled early at block {i}");
    }
    rig.block(BLOCK, &[]);
    assert!(rig.transport.is_playing(), "the take did not start");
    for _ in 0..40 {
        rig.block(BLOCK, &[]);
    }
    rig.block(BLOCK, &[note_off(60)]);
    rig.block(BLOCK, &[]);
    press_shift(&mut rig.app, 'R'); // stop the take
    rig.block(BLOCK, &[]);
    let take = rig.takes.try_recv().expect("the take was lost");
    let downbeat: Vec<_> = take.notes.iter().filter(|n| n.note == 60).collect();
    assert_eq!(downbeat.len(), 1, "the early downbeat was lost: {:?}", take.notes);
    assert_eq!(downbeat[0].start_tick, 0, "the early downbeat is not on the downbeat");
    assert!(take.notes.iter().all(|n| n.note != 55), "a note a beat early got into the take");
}

/// The count-in cell is on the screen beside the click at every size the
/// app runs at, short when it has to be; and the record, loop and click
/// switches are all there from 100 columns.
#[test]
fn the_count_in_cell_is_on_the_screen_at_every_size() {
    let app = crate::test_mouse::app();
    for bars in [0u32, 1, 2, 4] {
        app.engine.transport.set_count_in_bars(bars);
        for (w, h) in [(60u16, 16u16), (80, 24), (100, 30), (120, 40), (140, 40), (200, 50)] {
            let text = screen(&app, w, h);
            let top: String = text.lines().take(2).collect::<Vec<_>>().join("\n");
            let (full, short) = match bars {
                0 => ("cnt:off".to_string(), "c-".to_string()),
                n => (format!("cnt:{n}"), format!("c{n}")),
            };
            assert!(top.contains(&full) || top.contains(&format!(" {short} ")) || top.ends_with(&short),
                "{w}x{h}, {bars} bars: no count-in cell\n{top}");
            assert!(top.contains("click") || top.contains("clk"), "{w}x{h}: no click beside it\n{top}");
            if w >= 100 {
                for switch in ["\u{25CF} rec", "loop:off", "click", &full] {
                    assert!(top.contains(switch), "{w}x{h}: {switch} missing at full length\n{top}");
                }
            }
        }
    }
}

/// A click on every cell of the count-in steps it on, as Enter does; a
/// right-click on every cell steps it back; Space+C steps it too — at each
/// size.
#[test]
fn a_click_on_any_cell_of_it_steps_the_count_in() {
    for (w, h) in [(60u16, 16u16), (100, 30), (140, 40)] {
        let mut app = crate::test_mouse::app();
        frame_at(&mut app, w, h);
        let cell = Target::Transport(TransportElement::CountIn);
        let rect = app.mouse.hits.find(cell).unwrap_or_else(|| panic!("{w}x{h}: the cell is not clickable"));
        for x in rect.x..rect.x + rect.width {
            for (button, want) in [(MouseButton::Left, 1), (MouseButton::Right, 4)] {
                app.engine.transport.set_count_in_bars(0);
                frame_at(&mut app, w, h);
                mouse(&mut app, MouseEventKind::Down(button), (x, rect.y), KeyModifiers::NONE);
                mouse(&mut app, MouseEventKind::Up(button), (x, rect.y), KeyModifiers::NONE);
                assert_eq!(app.engine.transport.count_in_bars(), want, "{w}x{h}, {button:?} at column {x}");
            }
        }
        // Four clicks in the one place go round: the cell does not move
        // out from under the pointer as its value changes width.
        app.engine.transport.set_count_in_bars(0);
        let at = (rect.x, rect.y);
        let mut seen = Vec::new();
        for _ in 0..4 {
            frame_at(&mut app, w, h);
            mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
            mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
            seen.push(app.engine.transport.count_in_bars());
        }
        assert_eq!(seen, [1, 2, 4, 0], "{w}x{h}");
        assert!(!app.engine.transport.is_metronome_on(), "{w}x{h}: a click on the count-in hit the click");
    }
    let mut app = crate::test_mouse::app();
    app.nav.focused_pane = Pane::Tracks;
    space(&mut app, 'C');
    assert_eq!(app.engine.transport.count_in_bars(), 1, "Space+C did not step it");
    assert!(status(&app).contains("1 bar before recording"), "{}", status(&app));
}

/// The setting holds still while it counts: a step mid-count would change
/// the bars already being clicked.
#[test]
fn the_setting_holds_while_it_counts() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(2);
    press_shift(&mut rig.app, 'R');
    space(&mut rig.app, 'C');
    assert_eq!(rig.transport.count_in_bars(), 2, "the setting moved mid-count");
    assert!(rig.transport.is_counting_in(), "a step called the count off");
}

/// Blocks until the one the downbeat falls in, `midi` arriving at the top
/// of block `i` as `at(i)` says.
fn count_to_the_last_block(rig: &mut Rig, at: impl Fn(usize) -> Vec<MidiMessage>) {
    for i in 0..BAR_FRAMES / BLOCK {
        rig.block(BLOCK, &at(i));
        assert!(!rig.transport.is_playing(), "rolled early at block {i}");
    }
}

fn pedal(down: bool) -> MidiMessage {
    MidiMessage::from_bytes(&[0xB0, 64, if down { 127 } else { 0 }]).expect("a pedal message")
}

/// A downbeat held when a count is called off is gone: a later take,
/// started without a count, does not begin with it.
#[test]
fn an_early_note_from_a_cancelled_count_never_reaches_a_later_take() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    let last = BAR_FRAMES / BLOCK - 1;
    count_to_the_last_block(&mut rig, |i| if i == last { vec![note_on(60)] } else { vec![] });
    press(&mut rig.app, KeyCode::Esc);
    for _ in 0..10 {
        rig.block(BLOCK, &[]);
    }
    rig.transport.set_count_in_bars(0);
    press_shift(&mut rig.app, 'R');
    assert!(rig.transport.is_playing(), "R without a count did not roll");
    rig.block(BLOCK, &[note_on(62)]);
    for _ in 0..10 {
        rig.block(BLOCK, &[]);
    }
    rig.block(BLOCK, &[note_off(62), note_off(60)]);
    press_shift(&mut rig.app, 'R');
    rig.block(BLOCK, &[]);
    let take = rig.takes.try_recv().expect("the take was lost");
    assert!(take.notes.iter().any(|n| n.note == 62), "the take's own note is missing");
    assert!(take.notes.iter().all(|n| n.note != 60), "the cancelled count's note got in: {:?}", take.notes);
}

/// The sustain pedal held down through the count is down in the take: a
/// downbeat struck early and let go under the pedal sounds on to where the
/// pedal comes up, as it was heard.
#[test]
fn a_pedal_held_through_the_count_is_down_in_the_take() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    let last = BAR_FRAMES / BLOCK - 1;
    let beat_before = (BAR_FRAMES - BEAT_FRAMES) / BLOCK;
    count_to_the_last_block(&mut rig, |i| match i {
        _ if i == beat_before => vec![pedal(true)],
        _ if i == last => vec![note_on(60)],
        _ => vec![],
    });
    rig.block(BLOCK, &[]);
    assert!(rig.transport.is_playing(), "the take did not start");
    for _ in 0..4 {
        rig.block(BLOCK, &[]);
    }
    rig.block(BLOCK, &[note_off(60)]); // the key up, the pedal still down
    for _ in 0..40 {
        rig.block(BLOCK, &[]);
    }
    rig.block(BLOCK, &[pedal(false)]);
    rig.block(BLOCK, &[]);
    press_shift(&mut rig.app, 'R');
    rig.block(BLOCK, &[]);
    let take = rig.takes.try_recv().expect("the take was lost");
    let note = take.notes.iter().find(|n| n.note == 60).expect("the early downbeat was lost");
    assert_eq!(note.start_tick, 0, "the downbeat is not on the downbeat");
    // 45 blocks of 470 frames at 120 BPM is a little under 920 ticks.
    let pedalled = (45 * BLOCK) as i64 * 2 * Transport::PPQ / i64::from(RATE);
    assert!(note.duration_ticks >= pedalled - 30, "the pedal was lost: the note lasts {} ticks, not {pedalled}", note.duration_ticks);
}

/// The live notes' anchor for the take's part of the block the count runs
/// out in is the downbeat's: its tick, at the clock the downbeat is due.
#[test]
fn the_anchor_for_the_takes_first_part_is_the_downbeat() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(1);
    press_shift(&mut rig.app, 'R');
    count_to_the_last_block(&mut rig, |_| vec![]);
    let before = phosphor_midi::clock::now_micros();
    rig.block(BLOCK, &[]);
    let lead = (BAR_FRAMES - (BAR_FRAMES / BLOCK) * BLOCK) as u64;
    let (tick, micros) = rig.transport.anchor.read().expect("an anchor");
    assert_eq!(tick, 0, "the anchor is not the downbeat's tick");
    assert!(micros >= before + lead * 1_000_000 / u64::from(RATE), "the anchor's clock is the block's top, not the downbeat");
}

/// Re-record clears the loop range for the take; calling the count off
/// puts it back, and leaves nothing to redo — a cancelled count changed
/// nothing.
#[test]
fn cancelling_a_re_record_count_puts_the_range_back() {
    let mut app = crate::test_mouse::app();
    let track = app.nav.track_cursor;
    let clips = app.nav.tracks[track].clips.len();
    app.nav.record_replace = true;
    app.engine.transport.set_count_in_bars(1);
    press_shift(&mut app, 'R');
    assert!(app.engine.transport.is_counting_in());
    assert!(app.nav.tracks[track].clips.len() < clips, "re-record cleared nothing");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.tracks[track].clips.len(), clips, "the cleared clips did not come back");
    assert!(status(&app).contains("nothing recorded or cleared"), "{}", status(&app));
    crate::test_support::press_ctrl(&mut app, 'r');
    assert_eq!(status(&app), "nothing to redo", "the cancel left a redo behind");
    assert_eq!(app.nav.tracks[track].clips.len(), clips);
}

/// A four-bar count draws the same width from its sixteenth beat to its
/// last: nothing on the bar moves as the number shrinks.
#[test]
fn a_four_bar_count_holds_the_bar_still() {
    let mut rig = Rig::new();
    rig.transport.set_count_in_bars(4);
    press_shift(&mut rig.app, 'R');
    let column = |app: &App| {
        let text = screen(app, 140, 40);
        let top = text.lines().next().unwrap_or("").to_string();
        let at = |word: &str| top.find(word).map(|b| top[..b].chars().count());
        (at("bpm:"), at("click"))
    };
    let first = column(&rig.app);
    assert!(first.0.is_some() && first.1.is_some(), "the bar is missing its fields");
    let mut shown = std::collections::BTreeSet::new();
    for _ in 0..(4 * BAR_FRAMES / BLOCK) {
        rig.block(BLOCK, &[]);
        if !rig.transport.is_counting_in() {
            break;
        }
        let top = screen(&rig.app, 140, 40);
        shown.insert(top.lines().next().unwrap_or("").contains("count \u{b7}  9"));
        assert_eq!(column(&rig.app), first, "the bar moved mid-count");
    }
    assert!(shown.contains(&true), "a single-digit beat was not drawn to the count's two digits");
}

/// A limiter working on every beat keeps its readout on the bar between
/// the beats, so the fields beside it do not come and go with the music.
#[test]
fn a_pulsing_limiter_does_not_flicker_the_bar() {
    let app = crate::test_mouse::app();
    let mut ballistics = phosphor_core::fx::GrBallistics::new();
    let mut tops = std::collections::BTreeSet::new();
    // Two seconds of a limiter biting for one block each half second.
    for block in 0..(2 * 48_000 / 512) {
        let gain = if block % 47 == 0 { 0.6 } else { 1.0 };
        ballistics.publish(&app.nav.limiter_gr, gain, 512, 48_000.0);
        if block < 47 {
            continue;
        }
        let text = screen(&app, 120, 40);
        let top = text.lines().next().unwrap_or("").to_string();
        assert!(top.contains("lim"), "the readout went between beats:\n{top}");
        // What is on the bar, numbers aside.
        tops.insert(top.split("lim").next().unwrap_or("").to_string());
    }
    assert_eq!(tops.len(), 1, "the fields changed with the limiter: {tops:#?}");
}

/// Left click on a target where the last frame drew it.
fn click_on(app: &mut App, target: Target) {
    let r = app.mouse.hits.find(target).unwrap_or_else(|| panic!("{target:?} is not on the screen"));
    let at = (r.x + r.width / 2, r.y);
    mouse(app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
}
