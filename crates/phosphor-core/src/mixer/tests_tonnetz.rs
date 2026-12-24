//! A device stopped in front of an arpeggiator — cued, bypassed, taken out —
//! through the whole mixer: the arp after it must hear the end of its notes,
//! or it cycles them forever.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

use super::tests_follow::NoteLog;
use super::*;
use crate::midi_fx::tonnetz::TONNETZ_LATCH_PARAM;
use crate::midi_fx::{Arpeggiator, Chordulator, MidiEffect, MidiFxCue, Tonnetz};
use phosphor_midi::message::{MidiMessage, MidiMessageType};

const RATE: u32 = 48_000;
const BLOCK: usize = 512;

fn key(on: bool, note: u8) -> MidiMessage {
    let (status, message_type) = if on {
        (0x90, MidiMessageType::NoteOn { channel: 0, note, velocity: 100 })
    } else {
        (0x80, MidiMessageType::NoteOff { channel: 0, note, velocity: 0 })
    };
    MidiMessage { received_micros: None, message_type, raw: [status, note, if on { 100 } else { 0 }], len: 3 }
}

/// A stopped mixer with one track: `first` feeding an arp, the
/// instrument logging every note it hears.
struct Rig {
    mixer: Mixer,
    tx: crossbeam_channel::Sender<MixerCommand>,
    heard: Arc<Mutex<Vec<(u8, u8)>>>,
    transport: Arc<Transport>,
}

impl Rig {
    fn new(first: Box<dyn MidiEffect>) -> Self {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, _clips) = clip_snapshot_channel();
        let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, BLOCK, 1);
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.midi_active.store(true, Relaxed);
        handle.config.armed.store(true, Relaxed);
        let heard = Arc::new(Mutex::new(Vec::new()));
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(NoteLog(Arc::clone(&heard))) }).unwrap();
        tx.send(MixerCommand::AddMidiFx { track_id: 0, slot: 0, fx: first }).unwrap();
        tx.send(MixerCommand::AddMidiFx { track_id: 0, slot: 1, fx: Box::new(Arpeggiator::new()) }).unwrap();
        mixer.apply_pending();
        Self { mixer, tx, heard, transport: Arc::new(Transport::new(120.0)) }
    }

    fn block(&mut self, midi: &[MidiMessage]) {
        let mut out = vec![0.0f32; BLOCK * 2];
        self.mixer.apply_pending();
        self.mixer.process(&mut out, midi, &self.transport);
    }

    /// Note-ons the instrument hears over `blocks` empty blocks.
    fn ons_over(&mut self, blocks: usize) -> usize {
        self.heard.lock().unwrap().clear();
        for _ in 0..blocks {
            self.block(&[]);
        }
        self.heard.lock().unwrap().iter().filter(|&&(s, _)| s == 0x90).count()
    }

    fn send(&self, cmd: MixerCommand) {
        self.tx.send(cmd).unwrap();
    }
}

/// A latched Tonnetz chord cycling through an arp stops on `x`, on `g`, on
/// a bypass and on a removal — the arp hears the chord end every time.
#[test]
fn a_stopped_tonnetz_stops_the_arp_after_it() {
    let stops: [fn(&Rig); 4] = [
        |r| r.send(MixerCommand::CueMidiFx { track_id: 0, slot: 0, cue: MidiFxCue::Silence }),
        |r| r.send(MixerCommand::CueMidiFx { track_id: 0, slot: 0, cue: MidiFxCue::Home }),
        |r| r.send(MixerCommand::SetMidiFxBypass { track_id: 0, slot: 0, bypassed: true }),
        |r| r.send(MixerCommand::RemoveMidiFx { track_id: 0, slot: 0 }),
    ];
    for (i, stop) in stops.iter().enumerate() {
        let mut tonnetz = Tonnetz::new();
        tonnetz.set_parameter(TONNETZ_LATCH_PARAM, 1.0);
        let mut rig = Rig::new(Box::new(tonnetz));
        rig.block(&[key(true, 48)]);
        rig.block(&[key(false, 48)]);
        assert!(rig.ons_over(40) > 0, "the arp is not cycling the latched chord");
        stop(&rig);
        rig.block(&[]);
        rig.block(&[]);
        assert_eq!(rig.ons_over(40), 0, "stop {i}: the arp cycles on");
    }
}

/// The same on the grid: a latched chord in one and a stack held under
/// the keys stop on `x`, on a bypass and on a removal, and the arp after
/// it lets go — the stack's held keys coming up later close nothing new.
#[test]
fn a_stopped_grid_stops_the_arp_after_it() {
    use crate::midi_fx::tonnetz::{TONNETZ_KEYS_PARAM, TONNETZ_MODE_PARAM};
    let stops: [fn(&Rig); 3] = [
        |r| r.send(MixerCommand::CueMidiFx { track_id: 0, slot: 0, cue: MidiFxCue::Silence }),
        |r| r.send(MixerCommand::SetMidiFxBypass { track_id: 0, slot: 0, bypassed: true }),
        |r| r.send(MixerCommand::RemoveMidiFx { track_id: 0, slot: 0 }),
    ];
    for stack in [false, true] {
        for (i, stop) in stops.iter().enumerate() {
            let mut tonnetz = Tonnetz::new();
            tonnetz.set_parameter(TONNETZ_MODE_PARAM, 3.0);
            tonnetz.set_parameter(TONNETZ_KEYS_PARAM, f32::from(u8::from(stack)));
            tonnetz.set_parameter(TONNETZ_LATCH_PARAM, 1.0);
            let mut rig = Rig::new(Box::new(tonnetz));
            rig.block(&[key(true, 65), key(true, 66)]);
            if !stack {
                rig.block(&[key(false, 65), key(false, 66)]);
            }
            assert!(rig.ons_over(40) > 0, "stack {stack}: the arp is not cycling the chord");
            stop(&rig);
            rig.block(&[]);
            rig.block(&[]);
            assert_eq!(rig.ons_over(40), 0, "stack {stack}, stop {i}: the arp cycles on");
            rig.block(&[key(false, 65), key(false, 66)]);
            assert_eq!(rig.ons_over(40), 0, "stack {stack}, stop {i}: the keys' offs struck something");
        }
    }
}

/// The notes a track with a Tonnetz plays over the second of two clips —
/// played through from the top, or from the second clip's first bar.
fn second_clip_heard(from_top: bool) -> Vec<u8> {
    use crate::clip::ClipEvent;
    let bar = 4 * Transport::PPQ;
    let note = |tick: i64, key: u8| [ClipEvent::new(tick, 0x90, key, 100), ClipEvent::new(tick + bar / 2, 0x80, key, 0)];
    // The first clip strikes C in the zone, then walks it up a fifth and
    // across R; the second walks with E and D only.
    let first: Vec<ClipEvent> = [(0, 48), (bar, 67), (2 * bar, 69)].into_iter().flat_map(|(t, k)| note(t, k)).collect();
    let second: Vec<ClipEvent> = [(0, 64), (bar, 62)].into_iter().flat_map(|(t, k)| note(t, k)).collect();
    let b_start = 8 * bar;
    // The simple layout, whose split and moves the keys above are.
    let mut device = Tonnetz::new();
    device.set_parameter(crate::midi_fx::tonnetz::TONNETZ_MODE_PARAM, 0.0);
    let mut rig = Rig::new(Box::new(device));
    rig.send(MixerCommand::RemoveMidiFx { track_id: 0, slot: 1 });
    for (start, events) in [(0, first), (b_start, second)] {
        rig.send(MixerCommand::CreateClip { track_id: 0, start_tick: start, length_ticks: 4 * bar });
        let index = usize::from(start != 0);
        rig.send(MixerCommand::UpdateClip { track_id: 0, clip_index: index, events });
    }
    rig.block(&[]);
    if !from_top {
        rig.transport.set_position(b_start);
    }
    rig.transport.play();
    let mut cleared = false;
    while rig.transport.position_ticks() < b_start + 2 * bar {
        let at = rig.transport.position_ticks();
        if !cleared && at + 64 > b_start {
            rig.heard.lock().unwrap().clear();
            cleared = true;
        }
        rig.block(&[]);
        rig.transport.advance(BLOCK as u32, RATE);
    }
    let mut ons: Vec<u8> = rig.heard.lock().unwrap().iter().filter(|&&(s, _)| s == 0x90).map(|&(_, p)| p).collect();
    ons.sort_unstable();
    ons
}

/// Every clip starts the walk again from the start chord: the second clip
/// plays the same chords played through from the top as played from its
/// own first bar — and what a print of it, from a fresh rack, plays.
#[test]
fn a_clip_sounds_the_same_from_wherever_it_is_heard() {
    let through = second_clip_heard(true);
    assert!(!through.is_empty(), "the second clip played nothing");
    assert_eq!(through, second_clip_heard(false));
    let pcs = through.iter().fold(0u16, |m, p| m | 1 << (p % 12));
    // Em (L of C) then E (P of Em): E G B and G# — from C, not from the
    // first clip's Em.
    assert_eq!(pcs, 1 << 4 | 1 << 7 | 1 << 11 | 1 << 8, "{through:?}");
}

/// The same for a chordulator: bypassed or taken out under a held key, the
/// arp after it lets go of the fitted note when the key comes up.
#[test]
fn a_stopped_chordulator_stops_the_arp_after_it() {
    let stops: [MixerCommand; 2] = [
        MixerCommand::SetMidiFxBypass { track_id: 0, slot: 0, bypassed: true },
        MixerCommand::RemoveMidiFx { track_id: 0, slot: 0 },
    ];
    for (i, stop) in stops.into_iter().enumerate() {
        let mut rig = Rig::new(Box::new(Chordulator::new()));
        // A minor in the left hand, D in the right, fitted to C.
        rig.block(&[key(true, 45), key(true, 48), key(true, 52)]);
        rig.block(&[key(false, 45), key(false, 48), key(false, 52), key(true, 62)]);
        assert!(rig.ons_over(20) > 0);
        rig.send(stop);
        rig.block(&[]);
        rig.block(&[key(false, 62)]);
        assert_eq!(rig.ons_over(40), 0, "stop {i}: the arp cycles on");
    }
}
