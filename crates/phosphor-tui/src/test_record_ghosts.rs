//! Loop recording with no ghosts: every pass of a looped take lands the
//! notes played and only those — none twice, none at the loop's start that
//! were never struck there, none held past where the hand let go — and the
//! next pass plays each one once. Driven through the real `App` and the
//! real `Mixer`, takes landing the way the main loop lands them.

use std::sync::Arc;

use phosphor_app::state::{InstrumentType, Pane};
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::{clip_snapshot_channel, Mixer, Takes};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;
use phosphor_midi::message::{MidiMessage, MidiMessageType};

use crate::app::App;
use crate::test_support::press_shift;

const RATE: u32 = 44_100;
/// Not a power of two and not a divisor of a bar, so the wrap falls inside
/// a block, as on a real device.
const BLOCK: usize = 470;
/// One bar at 120 BPM.
const BAR_FRAMES: usize = 2 * RATE as usize;
const BAR: i64 = Transport::PPQ * 4;

pub(crate) struct Rig {
    pub app: App,
    pub mixer: Mixer,
    pub transport: Arc<Transport>,
    takes: Takes,
    /// Frames rendered since the take rolled.
    pub frame: usize,
    /// Every note-on the track's instrument was handed, by song frame.
    pub heard: Vec<(usize, u8)>,
    /// Land takes every this many blocks: one is a front end that never
    /// falls behind.
    pub land_every: usize,
    blocks: usize,
}

impl Rig {
    /// A synth track, a one-bar loop, recording armed and rolling.
    pub fn rolling() -> Self {
        let mut rig = Self::new();
        rig.roll();
        rig
    }

    /// R, as a player presses it.
    pub fn roll(&mut self) {
        press_shift(&mut self.app, 'R');
        assert!(self.transport.is_playing() || self.transport.is_counting_in(), "R did not roll a take");
    }

    pub fn new() -> Self {
        let mut app = App::new(EngineConfig { buffer_size: BLOCK as u32, sample_rate: RATE }, false, false);
        let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
        let (clip_tx, takes) = clip_snapshot_channel();
        let mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 4096);
        let transport = app.engine.transport.clone();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.focused_pane = Pane::Tracks;
        app.brace_span(0, BAR);
        let mut rig = Self { app, mixer, transport, takes, frame: 0, heard: Vec::new(), land_every: 1, blocks: 0 };
        rig.settle();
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

    pub fn track_id(&self) -> usize {
        self.app.nav.tracks[0].mixer_id.expect("an instrument track")
    }

    /// One block, `midi` arriving at its top, and every take that came of
    /// it landed as the main loop lands it.
    fn block(&mut self, midi: &[MidiMessage]) {
        self.settle();
        let mut out = vec![0.0f32; BLOCK * 2];
        self.mixer.process(&mut out, midi, &self.transport);
        let id = self.track_id();
        for (status, key) in self.mixer.last_block_events(id) {
            if status & 0xF0 == 0x90 {
                self.heard.push((self.frame, key));
            }
        }
        self.transport.advance(BLOCK as u32, RATE);
        self.frame += BLOCK;
        self.blocks += 1;
        if self.blocks.is_multiple_of(self.land_every) {
            self.land();
        }
    }

    pub fn land(&mut self) {
        let recording = self.transport.is_recording();
        while let Ok(snap) = self.takes.try_recv() {
            self.app.receive_take(snap, recording);
        }
    }

    /// Play `script` — (song frame since the take rolled, message) — up to
    /// `until`, each message in the block its frame falls in.
    pub fn play(&mut self, script: &[(usize, MidiMessage)], until: usize) {
        while self.frame < until {
            let end = self.frame + BLOCK;
            let midi: Vec<MidiMessage> = script.iter().filter(|(f, _)| (self.frame..end).contains(f)).map(|(_, m)| *m).collect();
            self.block(&midi);
        }
    }

    /// Stop with R, as a player does, and land the last take.
    pub fn stop(&mut self) {
        press_shift(&mut self.app, 'R');
        for _ in 0..4 {
            self.block(&[]);
        }
    }

    /// The notes on the screen: (song tick, key, length) for each.
    pub fn notes(&self) -> Vec<(i64, u8, i64)> {
        let mut out: Vec<_> = self.app.nav.tracks[0]
            .clips
            .iter()
            .flat_map(|c| c.notes.iter().map(move |n| (c.start_tick + n.start_tick, n.note, n.duration_ticks)))
            .collect();
        out.sort_unstable();
        out
    }

    /// How many times `key` was struck in the bar-long pass `pass`.
    pub fn heard_in_pass(&self, pass: usize, key: u8) -> usize {
        let span = pass * BAR_FRAMES..(pass + 1) * BAR_FRAMES;
        self.heard.iter().filter(|(f, k)| span.contains(f) && *k == key).count()
    }
}

pub(crate) fn on(note: u8) -> MidiMessage {
    MidiMessage { received_micros: None, message_type: MidiMessageType::NoteOn { channel: 0, note, velocity: 100 }, raw: [0x90, note, 100], len: 3 }
}

pub(crate) fn off(note: u8) -> MidiMessage {
    MidiMessage { received_micros: None, message_type: MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, raw: [0x80, note, 0], len: 3 }
}

/// A song frame `beats` beats into pass `pass`.
fn at(pass: usize, beats: f64) -> usize {
    pass * BAR_FRAMES + (beats * BAR_FRAMES as f64 / 4.0) as usize
}

/// A block's worth of ticks: how far a note can land from where it was
/// aimed when it arrives at a block's top.
const SLACK: i64 = 25;

/// The notes on the screen and the note-ons the engine holds are the same
/// ones, and are `want` — (beats into the clip, key) — each within a
/// block of where it was aimed.
fn assert_lands(rig: &Rig, want: &[(f64, u8)], case: &str) {
    let notes = rig.notes();
    let engine = rig.mixer.clip_note_ons(rig.track_id());
    let screen: Vec<(i64, u8)> = notes.iter().map(|&(tick, key, _)| (tick, key)).collect();
    assert_eq!(screen, engine, "{case}: the engine plays other notes than the screen shows");
    assert_eq!(notes.len(), want.len(), "{case}: landed {notes:?}, played {want:?}");
    for &(beats, key) in want {
        let aim = (beats * Transport::PPQ as f64) as i64;
        assert!(
            notes.iter().any(|&(tick, k, _)| k == key && (tick - aim).abs() <= SLACK),
            "{case}: no {key} at beat {beats}: {notes:?}"
        );
    }
}

/// Every pass of a looped take lands what was played and only that, where
/// it was played, wherever in the bar — across the wrap, in the 32nd
/// before it, just after it — and from the next pass on each note plays
/// once a pass. With a front end that lands takes at once, and one that
/// falls well behind.
#[test]
fn every_pass_lands_what_was_played_and_plays_it_once() {
    type Case = (&'static str, Vec<(usize, MidiMessage)>, Vec<(f64, u8)>);
    let cases: Vec<Case> = vec![
        ("two notes", vec![(at(0, 0.0), on(60)), (at(0, 0.5), off(60)), (at(0, 1.0), on(64)), (at(0, 1.5), off(64))], vec![(0.0, 60), (1.0, 64)]),
        ("held across the wrap", vec![(at(0, 3.5), on(67)), (at(1, 0.5), off(67))], vec![(3.5, 67)]),
        // A downbeat led a hair early belongs to the pass it was aimed at.
        ("struck in the last 32nd, held", vec![(at(0, 3.95), on(69)), (at(1, 0.5), off(69))], vec![(0.0, 69)]),
        ("struck and let go in the last 32nd", vec![(at(0, 3.93), on(71)), (at(0, 3.99), off(71))], vec![(3.92, 71)]),
        ("struck on the wrap", vec![(at(1, 0.0), on(74)), (at(1, 0.4), off(74))], vec![(0.0, 74)]),
        (
            "one note a pass",
            vec![(at(0, 0.0), on(60)), (at(0, 0.5), off(60)), (at(1, 1.0), on(62)), (at(1, 1.5), off(62)), (at(2, 2.0), on(64)), (at(2, 2.5), off(64))],
            vec![(0.0, 60), (1.0, 62), (2.0, 64)],
        ),
        (
            "near the end of every pass",
            vec![(at(0, 3.8), on(60)), (at(0, 3.9), off(60)), (at(1, 3.8), on(62)), (at(1, 3.9), off(62)), (at(2, 3.97), on(64)), (at(3, 0.1), off(64))],
            vec![(3.8, 60), (3.8, 62), (0.0, 64)],
        ),
    ];
    for every in [1, 30] {
        for (name, script, want) in &cases {
            let case = format!("{name}, landed every {every} blocks");
            let mut rig = Rig::rolling();
            rig.land_every = every;
            rig.play(script, at(5, 0.0));
            assert_lands(&rig, want, &case);
            for &(_, key) in want {
                let times = want.iter().filter(|w| w.1 == key).count();
                assert_eq!(rig.heard_in_pass(4, key), times, "{case}: {key} played {} times in a pass", rig.heard_in_pass(4, key));
            }
            rig.stop();
            assert_lands(&rig, want, &format!("{case}, stopped"));
        }
    }
}

/// A keyboard heard on two ports delivers every strike and release twice,
/// a moment apart; a track lets one release of a key through. Each note
/// still lands once, as long as it was held — never a copy hanging on to
/// the next release or the clip's end — and the next pass plays it once.
#[test]
fn a_keyboard_heard_twice_records_each_note_once() {
    let mut rig = Rig::rolling();
    let mut script = Vec::new();
    for (beats, key) in [(0.0, 60), (1.0, 62), (2.0, 60)] {
        let (down, up) = (at(0, beats), at(0, beats + 0.5));
        script.extend([(down, on(key)), (down + BLOCK, on(key)), (up, off(key)), (up + BLOCK, off(key))]);
    }
    rig.play(&script, at(2, 0.0));
    assert_lands(&rig, &[(0.0, 60), (1.0, 62), (2.0, 60)], "doubled input");
    for (tick, key, length) in rig.notes() {
        assert!((length - 480).abs() <= SLACK, "{key} at {tick} lasts {length} ticks, not a half beat");
    }
    assert_eq!(rig.heard_in_pass(1, 60), 2, "the next pass doubled a note");
    assert_eq!(rig.heard_in_pass(1, 62), 1, "the next pass doubled a note");
}

/// A key still down as the player stops the take ends where they stopped,
/// not at the bar line: a beat and a half held is a beat and a half, not
/// the rest of the bar.
#[test]
fn a_key_held_at_the_stop_ends_at_the_stop() {
    let mut rig = Rig::rolling();
    rig.play(&[(at(0, 1.0), on(60))], at(0, 2.5));
    rig.stop();
    let notes = rig.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    let (tick, _, length) = notes[0];
    assert!((tick - Transport::PPQ).abs() <= SLACK, "{notes:?}");
    assert!((length - 3 * Transport::PPQ / 2).abs() <= 2 * SLACK, "the held note lasts {length} ticks: {notes:?}");
}

