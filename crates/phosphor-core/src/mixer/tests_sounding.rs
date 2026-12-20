//! No clip note is left hanging: an edit made while the song plays that
//! takes a sounding note's off away — a clip shrunk or cut behind the
//! playhead, a clip removed — ends the note on the next block, and the
//! loop's wrap ends a note that rang across its end. A note whose off is
//! still coming is left to it.

use std::sync::Mutex;

use super::tests_follow::NoteLog;
use super::*;
use crate::clip::ClipEvent;

const RATE: u32 = 48_000;
const BEAT: i64 = Transport::PPQ;
const BAR: i64 = BEAT * 4;

struct Rig {
    mixer: Mixer,
    tx: Sender<MixerCommand>,
    transport: Transport,
    heard: Arc<Mutex<Vec<(u8, u8)>>>,
    _clips: Receiver<ClipSnapshot>,
}

impl Rig {
    /// One instrument track with a one-bar clip of `events`, playing.
    fn new(events: Vec<ClipEvent>) -> Self {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, clip_rx) = clip_snapshot_channel();
        let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(NoteLog(Arc::clone(&heard))) }).unwrap();
        tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BAR }).unwrap();
        tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
        mixer.apply_pending();
        let transport = Transport::new(120.0);
        transport.play();
        Self { mixer, tx, transport, heard, _clips: clip_rx }
    }

    /// Play until the playhead is past `tick`, and what the instrument
    /// heard on the way.
    fn play_to(&mut self, tick: i64) -> Vec<(u8, u8)> {
        let mut out = vec![0.0f32; 512 * 2];
        while self.transport.position_ticks() <= tick {
            self.mixer.process(&mut out, &[], &self.transport);
            self.transport.advance(512, RATE);
        }
        self.heard.lock().unwrap().drain(..).collect()
    }

    fn send(&mut self, cmd: MixerCommand) {
        self.tx.send(cmd).unwrap();
    }
}

/// A long note, struck on the downbeat and let go on the bar's last tick.
fn long_note() -> Vec<ClipEvent> {
    vec![ClipEvent::note_on(0, 60, 100, crate::chance::ALWAYS), ClipEvent::note_off(BAR - 1, 60)]
}

#[test]
fn a_clip_shrunk_behind_the_playhead_ends_its_note() {
    let mut rig = Rig::new(long_note());
    assert_eq!(rig.play_to(2 * BEAT), vec![(0x90, 60)]);
    // What a shrink to a beat sends: the note's off now one tick before the
    // beat, long behind the playhead.
    rig.send(MixerCommand::UpdateClipPosition { track_id: 0, clip_index: 0, start_tick: 0, length_ticks: BEAT });
    let cut = vec![ClipEvent::note_on(0, 60, 100, crate::chance::ALWAYS), ClipEvent::note_off(BEAT - 1, 60)];
    rig.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events: cut });
    assert_eq!(rig.play_to(2 * BEAT + 10), vec![(0x80, 60)], "the note was left hanging");
    assert!(rig.play_to(2 * BAR).is_empty());
}

/// The razor's cut behind the playhead, as the front end sends it: the
/// left half shrunk to the cut, then the right half laid after it without
/// the note's tail.
#[test]
fn a_cut_behind_the_playhead_ends_the_note_across_it() {
    let mut rig = Rig::new(long_note());
    rig.play_to(2 * BEAT);
    rig.send(MixerCommand::UpdateClipPosition { track_id: 0, clip_index: 0, start_tick: 0, length_ticks: BEAT });
    let left = vec![ClipEvent::note_on(0, 60, 100, crate::chance::ALWAYS), ClipEvent::note_off(BEAT - 1, 60)];
    rig.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events: left });
    rig.send(MixerCommand::CreateClip { track_id: 0, start_tick: BEAT, length_ticks: 3 * BEAT });
    rig.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 1, events: Vec::new() });
    assert_eq!(rig.play_to(2 * BEAT + 10), vec![(0x80, 60)], "the note across the cut was left hanging");
}

#[test]
fn a_clip_taken_away_mid_note_ends_it() {
    let mut rig = Rig::new(long_note());
    rig.play_to(BEAT);
    rig.send(MixerCommand::RemoveClip { track_id: 0, clip_index: 0 });
    assert_eq!(rig.play_to(BEAT + 10), vec![(0x80, 60)]);
}

/// An edit that leaves the note's off ahead of the playhead lets it ring
/// to it: one off, where it always was.
#[test]
fn a_note_whose_off_is_still_coming_rings_on() {
    let mut rig = Rig::new(long_note());
    rig.play_to(BEAT);
    rig.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events: long_note() });
    assert!(rig.play_to(BAR - 2 * BEAT).is_empty(), "the note was ended early");
    assert_eq!(rig.play_to(BAR + 10), vec![(0x80, 60)]);
}

/// A note ringing across the loop's end is ended at the wrap.
#[test]
fn the_loop_wrap_ends_a_note_ringing_across_it() {
    let mut rig = Rig::new(long_note());
    rig.transport.set_loop_range(0, 2 * BEAT);
    if !rig.transport.is_looping() {
        rig.transport.toggle_loop();
    }
    assert_eq!(rig.play_to(BEAT), vec![(0x90, 60)]);
    let mut out = vec![0.0f32; 512 * 2];
    let mut heard = Vec::new();
    for _ in 0..60 {
        rig.mixer.process(&mut out, &[], &rig.transport);
        rig.transport.advance(512, RATE);
        heard.extend(rig.heard.lock().unwrap().drain(..));
    }
    assert_eq!(heard.first(), Some(&(0x80, 60)), "the wrap did not end the note: {heard:?}");
}
